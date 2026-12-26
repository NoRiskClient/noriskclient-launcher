use std::collections::HashMap;
use std::ffi::{c_char, c_void, CStr};
use std::ptr::null;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

use ash::vk;
use norisk_frameshm::monotonic_ns;

use crate::link::{self, Job, Link, SLOTS};
use crate::sym;

const MIN_INTERVAL: Duration = Duration::from_millis(4);
const FENCE_TIMEOUT_NS: u64 = 250_000_000;
const RETIRED_FOR: u64 = 600;
const COLOR: vk::ImageSubresourceRange =
    vk::ImageSubresourceRange { aspect_mask: vk::ImageAspectFlags::COLOR, base_mip_level: 0, level_count: 1, base_array_layer: 0, layer_count: 1 };
const LAYER: vk::ImageSubresourceLayers =
    vk::ImageSubresourceLayers { aspect_mask: vk::ImageAspectFlags::COLOR, mip_level: 0, base_array_layer: 0, layer_count: 1 };

struct Loader {
    base: usize,
    instance_proc: vk::PFN_vkGetInstanceProcAddr,
    device_proc: vk::PFN_vkGetDeviceProcAddr,
    create_device: vk::PFN_vkCreateDevice,
    destroy_device: vk::PFN_vkDestroyDevice,
    create_swapchain: vk::PFN_vkCreateSwapchainKHR,
    destroy_swapchain: vk::PFN_vkDestroySwapchainKHR,
    present: vk::PFN_vkQueuePresentKHR,
    memory_properties: vk::PFN_vkGetPhysicalDeviceMemoryProperties,
    queue_families: vk::PFN_vkGetPhysicalDeviceQueueFamilyProperties,
    format_properties: vk::PFN_vkGetPhysicalDeviceFormatProperties,
    surface_capabilities: vk::PFN_vkGetPhysicalDeviceSurfaceCapabilitiesKHR,
}

static LOADER: OnceLock<Option<Loader>> = OnceLock::new();
static DEVICES: Mutex<Vec<Device>> = Mutex::new(Vec::new());

fn loader() -> Option<&'static Loader> {
    LOADER.get().and_then(Option::as_ref)
}

fn devices() -> MutexGuard<'static, Vec<Device>> {
    DEVICES.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

unsafe fn library_of(address: *mut c_void) -> Option<(usize, *const c_char)> {
    let mut info: libc::Dl_info = std::mem::zeroed();
    if libc::dladdr(address, &mut info) == 0 || info.dli_fname.is_null() {
        return None;
    }
    let path = CStr::from_ptr(info.dli_fname).to_bytes();
    let file = path.rsplit(|&byte| byte == b'/').next().unwrap_or(path);
    file.starts_with(b"libvulkan.so").then_some((info.dli_fbase as usize, info.dli_fname))
}

impl Loader {
    unsafe fn load(base: usize, path: *const c_char) -> Option<Self> {
        let handle = libc::dlopen(path, libc::RTLD_NOW | libc::RTLD_NOLOAD);
        if handle.is_null() {
            return None;
        }
        macro_rules! export {
            ($name:literal, $kind:ty) => {{
                let address = sym::real_dlsym()(handle, $name.as_ptr());
                if address.is_null() {
                    return None;
                }
                std::mem::transmute::<*mut c_void, $kind>(address)
            }};
        }
        Some(Self {
            base,
            instance_proc: export!(c"vkGetInstanceProcAddr", vk::PFN_vkGetInstanceProcAddr),
            device_proc: export!(c"vkGetDeviceProcAddr", vk::PFN_vkGetDeviceProcAddr),
            create_device: export!(c"vkCreateDevice", vk::PFN_vkCreateDevice),
            destroy_device: export!(c"vkDestroyDevice", vk::PFN_vkDestroyDevice),
            create_swapchain: export!(c"vkCreateSwapchainKHR", vk::PFN_vkCreateSwapchainKHR),
            destroy_swapchain: export!(c"vkDestroySwapchainKHR", vk::PFN_vkDestroySwapchainKHR),
            present: export!(c"vkQueuePresentKHR", vk::PFN_vkQueuePresentKHR),
            memory_properties: export!(c"vkGetPhysicalDeviceMemoryProperties", vk::PFN_vkGetPhysicalDeviceMemoryProperties),
            queue_families: export!(c"vkGetPhysicalDeviceQueueFamilyProperties", vk::PFN_vkGetPhysicalDeviceQueueFamilyProperties),
            format_properties: export!(c"vkGetPhysicalDeviceFormatProperties", vk::PFN_vkGetPhysicalDeviceFormatProperties),
            surface_capabilities: export!(c"vkGetPhysicalDeviceSurfaceCapabilitiesKHR", vk::PFN_vkGetPhysicalDeviceSurfaceCapabilitiesKHR),
        })
    }
}

fn replacement(name: &CStr) -> Option<*mut c_void> {
    let address = match name.to_bytes() {
        b"vkGetInstanceProcAddr" => get_instance_proc_addr as *const (),
        b"vkGetDeviceProcAddr" => get_device_proc_addr as *const (),
        b"vkCreateDevice" => create_device as *const (),
        b"vkDestroyDevice" => destroy_device as *const (),
        b"vkCreateSwapchainKHR" => create_swapchain as *const (),
        b"vkDestroySwapchainKHR" => destroy_swapchain as *const (),
        b"vkQueuePresentKHR" => queue_present as *const (),
        _ => return None,
    };
    Some(address as *mut c_void)
}

pub unsafe fn wrap(name: &CStr, real: *mut c_void) -> *mut c_void {
    let Some(ours) = replacement(name) else { return real };
    if real.is_null() || link::disabled() {
        return real;
    }
    let Some((base, path)) = library_of(real) else { return real };
    match LOADER.get_or_init(|| Loader::load(base, path)) {
        Some(loader) if loader.base == base => ours,
        _ => real,
    }
}

unsafe extern "system" fn get_instance_proc_addr(instance: vk::Instance, name: *const c_char) -> vk::PFN_vkVoidFunction {
    let real = (loader()?.instance_proc)(instance, name)?;
    Some(replacement(CStr::from_ptr(name)).map_or(real, |ours| std::mem::transmute::<*mut c_void, unsafe extern "system" fn()>(ours)))
}

unsafe extern "system" fn get_device_proc_addr(device: vk::Device, name: *const c_char) -> vk::PFN_vkVoidFunction {
    let real = (loader()?.device_proc)(device, name)?;
    Some(replacement(CStr::from_ptr(name)).map_or(real, |ours| std::mem::transmute::<*mut c_void, unsafe extern "system" fn()>(ours)))
}

fn guarded<T>(fallback: T, work: impl FnOnce() -> T) -> T {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(work)).unwrap_or(fallback)
}

unsafe extern "system" fn create_device(
    physical: vk::PhysicalDevice,
    info: *const vk::DeviceCreateInfo<'_>,
    allocator: *const vk::AllocationCallbacks<'_>,
    out: *mut vk::Device,
) -> vk::Result {
    let Some(loader) = loader() else { return vk::Result::ERROR_INITIALIZATION_FAILED };
    let result = (loader.create_device)(physical, info, allocator, out);
    if result == vk::Result::SUCCESS {
        guarded((), || {
            if let Some(device) = Device::new(loader, physical, *out, &*info) {
                devices().push(device);
            }
        });
    }
    result
}

unsafe extern "system" fn destroy_device(handle: vk::Device, allocator: *const vk::AllocationCallbacks<'_>) {
    guarded((), || {
        let mut devices = devices();
        if let Some(index) = devices.iter().position(|device| device.raw.handle() == handle) {
            devices.swap_remove(index).destroy();
        }
    });
    if let Some(loader) = loader() {
        (loader.destroy_device)(handle, allocator);
    }
}

unsafe extern "system" fn create_swapchain(
    handle: vk::Device,
    info: *const vk::SwapchainCreateInfoKHR<'_>,
    allocator: *const vk::AllocationCallbacks<'_>,
    out: *mut vk::SwapchainKHR,
) -> vk::Result {
    let Some(loader) = loader() else { return vk::Result::ERROR_INITIALIZATION_FAILED };
    let physical = devices().iter().find(|device| device.raw.handle() == handle).map(|device| device.physical);
    let readable = physical.is_some_and(|physical| readable(loader, physical, &*info));
    if !readable {
        return (loader.create_swapchain)(handle, info, allocator, out);
    }
    let mut asked = *info;
    asked.image_usage |= vk::ImageUsageFlags::TRANSFER_SRC;
    let result = (loader.create_swapchain)(handle, &asked, allocator, out);
    if result != vk::Result::SUCCESS {
        return result;
    }
    guarded((), || {
        if let Some(device) = devices().iter_mut().find(|device| device.raw.handle() == handle) {
            device.add_swapchain(*out, &asked);
        }
    });
    result
}

unsafe fn readable(loader: &Loader, physical: vk::PhysicalDevice, info: &vk::SwapchainCreateInfoKHR<'_>) -> bool {
    if info.flags.contains(vk::SwapchainCreateFlagsKHR::PROTECTED) {
        return false;
    }
    if info.image_usage.contains(vk::ImageUsageFlags::TRANSFER_SRC) {
        return true;
    }
    let mut capabilities = vk::SurfaceCapabilitiesKHR::default();
    (loader.surface_capabilities)(physical, info.surface, &mut capabilities) == vk::Result::SUCCESS
        && capabilities.supported_usage_flags.contains(vk::ImageUsageFlags::TRANSFER_SRC)
}

unsafe extern "system" fn destroy_swapchain(handle: vk::Device, swapchain: vk::SwapchainKHR, allocator: *const vk::AllocationCallbacks<'_>) {
    guarded((), || {
        if let Some(device) = devices().iter_mut().find(|device| device.raw.handle() == handle) {
            device.drop_swapchain(swapchain);
        }
    });
    if let Some(loader) = loader() {
        (loader.destroy_swapchain)(handle, swapchain, allocator);
    }
}

unsafe extern "system" fn queue_present(queue: vk::Queue, info: *const vk::PresentInfoKHR<'_>) -> vk::Result {
    let Some(loader) = loader() else { return vk::Result::ERROR_DEVICE_LOST };
    let captured = guarded(None, || {
        let mut devices = devices();
        let device = devices.iter_mut().find(|device| device.queues.contains_key(&queue))?;
        device.present(queue, &*info)
    });
    let Some(semaphore) = captured else { return (loader.present)(queue, info) };
    let mut chained = *info;
    chained.wait_semaphore_count = 1;
    chained.p_wait_semaphores = &semaphore;
    (loader.present)(queue, &chained)
}

struct Swapchain {
    images: Vec<vk::Image>,
    done: Vec<vk::Semaphore>,
    extent: vk::Extent2D,
    format: vk::Format,
}

struct Slot {
    commands: vk::CommandBuffer,
    fence: vk::Fence,
    image: vk::Image,
    image_memory: vk::DeviceMemory,
    buffer: vk::Buffer,
    buffer_memory: vk::DeviceMemory,
    mapped: usize,
    pending: bool,
    busy: Arc<AtomicBool>,
    frame: u64,
    pts_ns: u64,
}

#[derive(Clone, Copy, PartialEq)]
struct Shape {
    width: u32,
    height: u32,
    format: vk::Format,
    family: u32,
}

struct Device {
    raw: ash::Device,
    swapchain_images: vk::PFN_vkGetSwapchainImagesKHR,
    physical: vk::PhysicalDevice,
    memory: vk::PhysicalDeviceMemoryProperties,
    queues: HashMap<vk::Queue, u32>,
    swapchains: HashMap<vk::SwapchainKHR, Swapchain>,
    retired: Vec<(u64, Vec<vk::Semaphore>)>,
    pool: vk::CommandPool,
    slots: Vec<Slot>,
    order: Vec<usize>,
    shape: Option<Shape>,
    frame: u64,
    last: Option<Instant>,
    broken: bool,
    link: Link,
}

unsafe impl Send for Device {}

impl Device {
    unsafe fn new(loader: &Loader, physical: vk::PhysicalDevice, handle: vk::Device, info: &vk::DeviceCreateInfo<'_>) -> Option<Self> {
        let swapchain_images = (loader.device_proc)(handle, c"vkGetSwapchainImagesKHR".as_ptr())?;
        let raw = ash::Device::load_with(
            |name| (loader.device_proc)(handle, name.as_ptr()).map_or(null(), |found| found as *const c_void),
            handle,
        );

        let mut count = 0;
        (loader.queue_families)(physical, &mut count, std::ptr::null_mut());
        let mut families = vec![vk::QueueFamilyProperties::default(); count as usize];
        (loader.queue_families)(physical, &mut count, families.as_mut_ptr());

        let mut queues = HashMap::new();
        for index in 0..info.queue_create_info_count as usize {
            let asked = &*info.p_queue_create_infos.add(index);
            let family = asked.queue_family_index;
            let draws = families.get(family as usize).is_some_and(|family| family.queue_flags.contains(vk::QueueFlags::GRAPHICS));
            if draws && asked.flags.is_empty() {
                for number in 0..asked.queue_count {
                    queues.insert(raw.get_device_queue(family, number), family);
                }
            }
        }

        let mut memory = vk::PhysicalDeviceMemoryProperties::default();
        (loader.memory_properties)(physical, &mut memory);
        let link = Link::new(link::log_path())?;
        link.log(&format!("attached api=Vulkan pid={} queues={}", std::process::id(), queues.len()));
        Some(Self {
            raw,
            swapchain_images: std::mem::transmute::<unsafe extern "system" fn(), vk::PFN_vkGetSwapchainImagesKHR>(swapchain_images),
            physical,
            memory,
            queues,
            swapchains: HashMap::new(),
            retired: Vec::new(),
            pool: vk::CommandPool::null(),
            slots: Vec::new(),
            order: Vec::new(),
            shape: None,
            frame: 0,
            last: None,
            broken: false,
            link,
        })
    }

    unsafe fn add_swapchain(&mut self, handle: vk::SwapchainKHR, info: &vk::SwapchainCreateInfoKHR<'_>) {
        let Some(loader) = loader() else { return };
        let mut properties = vk::FormatProperties::default();
        (loader.format_properties)(self.physical, info.image_format, &mut properties);
        if !properties.optimal_tiling_features.contains(vk::FormatFeatureFlags::BLIT_SRC) {
            self.link.log(&format!("cannot read images in format {}", info.image_format.as_raw()));
            return;
        }
        let device = self.raw.handle();
        let mut count = 0;
        if (self.swapchain_images)(device, handle, &mut count, std::ptr::null_mut()) != vk::Result::SUCCESS {
            return;
        }
        let mut images = vec![vk::Image::null(); count as usize];
        if (self.swapchain_images)(device, handle, &mut count, images.as_mut_ptr()) != vk::Result::SUCCESS {
            return;
        }
        let mut done = Vec::with_capacity(images.len());
        for _ in &images {
            match self.raw.create_semaphore(&vk::SemaphoreCreateInfo::default(), None) {
                Ok(semaphore) => done.push(semaphore),
                Err(_) => {
                    done.iter().for_each(|&semaphore| self.raw.destroy_semaphore(semaphore, None));
                    return;
                }
            }
        }
        let extent = info.image_extent;
        self.link.log(&format!("surface {}x{} format={} images={count}", extent.width, extent.height, info.image_format.as_raw()));
        self.swapchains.insert(handle, Swapchain { images, done, extent, format: info.image_format });
    }

    unsafe fn drop_swapchain(&mut self, handle: vk::SwapchainKHR) {
        if let Some(swapchain) = self.swapchains.remove(&handle) {
            self.finish_pending();
            self.retired.push((self.frame + RETIRED_FOR, swapchain.done));
        }
    }

    unsafe fn finish_pending(&self) {
        let fences: Vec<_> = self.slots.iter().filter(|slot| slot.pending).map(|slot| slot.fence).collect();
        if !fences.is_empty() {
            let _ = self.raw.wait_for_fences(&fences, true, FENCE_TIMEOUT_NS);
        }
    }

    unsafe fn free_retired(&mut self) {
        while self.retired.first().is_some_and(|(due, _)| *due <= self.frame) {
            for semaphore in self.retired.remove(0).1 {
                self.raw.destroy_semaphore(semaphore, None);
            }
        }
    }

    unsafe fn present(&mut self, queue: vk::Queue, info: &vk::PresentInfoKHR<'_>) -> Option<vk::Semaphore> {
        if self.broken || info.swapchain_count == 0 {
            return None;
        }
        let started = Instant::now();
        self.frame += 1;
        self.link.refresh(self.frame);
        self.free_retired();
        if !self.link.wants_frames() {
            return None;
        }
        let semaphore = self.capture(queue, info, started);
        let (width, height) = self.shape.map_or((0, 0), |shape| (shape.width as i32, shape.height as i32));
        self.link.finish_frame(started.elapsed(), "Vulkan", width, height);
        semaphore
    }

    unsafe fn capture(&mut self, queue: vk::Queue, info: &vk::PresentInfoKHR<'_>, now: Instant) -> Option<vk::Semaphore> {
        self.harvest();
        if self.last.is_some_and(|last| now.duration_since(last) < MIN_INTERVAL) {
            return None;
        }
        let shown = std::slice::from_raw_parts(info.p_swapchains, info.swapchain_count as usize);
        let (position, swapchain) = shown.iter().enumerate().find_map(|(at, handle)| Some((at, self.swapchains.get(handle)?)))?;
        let index = *info.p_image_indices.add(position) as usize;
        let (source, done) = (*swapchain.images.get(index)?, *swapchain.done.get(index)?);
        let extent = swapchain.extent;
        let format = if is_srgb(swapchain.format) { vk::Format::B8G8R8A8_SRGB } else { vk::Format::B8G8R8A8_UNORM };
        let (width, height) = match self.link.target() {
            (width, height) if width > 0 => (width as u32, height as u32),
            _ => (extent.width, extent.height),
        };
        let shape = Shape { width, height, format, family: *self.queues.get(&queue)? };
        if self.shape != Some(shape) {
            self.release();
            if let Err(error) = self.build(shape) {
                self.link.log(&format!("disabled: {error}"));
                self.release();
                self.broken = true;
                return None;
            }
        }
        let Some(free) = self.slots.iter().position(|slot| !slot.pending && !slot.busy.load(Ordering::Acquire)) else {
            self.link.dropped();
            return None;
        };
        let waits = match info.wait_semaphore_count {
            0 => &[],
            count => std::slice::from_raw_parts(info.p_wait_semaphores, count as usize),
        };
        if let Err(error) = self.submit(queue, free, source, extent, shape, waits, done) {
            self.link.log(&format!("disabled: {error}"));
            self.broken = true;
            return None;
        }
        let slot = &mut self.slots[free];
        slot.pending = true;
        slot.frame = self.frame;
        slot.pts_ns = monotonic_ns();
        self.order.push(free);
        self.last = Some(now);
        self.link.issued();
        Some(done)
    }

    #[allow(clippy::too_many_arguments)]
    unsafe fn submit(
        &self,
        queue: vk::Queue,
        index: usize,
        source: vk::Image,
        extent: vk::Extent2D,
        shape: Shape,
        waits: &[vk::Semaphore],
        done: vk::Semaphore,
    ) -> Result<(), vk::Result> {
        let (raw, slot) = (&self.raw, &self.slots[index]);
        let commands = slot.commands;
        raw.reset_fences(&[slot.fence])?;
        raw.begin_command_buffer(commands, &vk::CommandBufferBeginInfo::default().flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT))?;

        let barrier = |image, from: (vk::ImageLayout, vk::AccessFlags), to: (vk::ImageLayout, vk::AccessFlags)| {
            vk::ImageMemoryBarrier::default()
                .image(image)
                .old_layout(from.0)
                .src_access_mask(from.1)
                .new_layout(to.0)
                .dst_access_mask(to.1)
                .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                .subresource_range(COLOR)
        };
        let shown = (vk::ImageLayout::PRESENT_SRC_KHR, vk::AccessFlags::empty());
        let read = (vk::ImageLayout::TRANSFER_SRC_OPTIMAL, vk::AccessFlags::TRANSFER_READ);
        let written = (vk::ImageLayout::TRANSFER_DST_OPTIMAL, vk::AccessFlags::TRANSFER_WRITE);
        let blank = (vk::ImageLayout::UNDEFINED, vk::AccessFlags::empty());
        let (transfer, none) = (vk::PipelineStageFlags::TRANSFER, vk::DependencyFlags::empty());

        raw.cmd_pipeline_barrier(commands, vk::PipelineStageFlags::ALL_COMMANDS, transfer, none, &[], &[], &[barrier(source, shown, read), barrier(slot.image, blank, written)]);

        let area = fit((extent.width, extent.height), (shape.width, shape.height));
        if (area.2, area.3) != (shape.width as i32, shape.height as i32) {
            let black = vk::ClearColorValue { float32: [0.0, 0.0, 0.0, 1.0] };
            raw.cmd_clear_color_image(commands, slot.image, written.0, &black, &[COLOR]);
            raw.cmd_pipeline_barrier(commands, transfer, transfer, none, &[], &[], &[barrier(slot.image, written, written)]);
        }
        let blit = vk::ImageBlit::default()
            .src_subresource(LAYER)
            .src_offsets([vk::Offset3D::default(), vk::Offset3D { x: extent.width as i32, y: extent.height as i32, z: 1 }])
            .dst_subresource(LAYER)
            .dst_offsets([vk::Offset3D { x: area.0, y: area.1, z: 0 }, vk::Offset3D { x: area.0 + area.2, y: area.1 + area.3, z: 1 }]);
        raw.cmd_blit_image(commands, source, read.0, slot.image, written.0, &[blit], vk::Filter::LINEAR);

        raw.cmd_pipeline_barrier(commands, transfer, transfer, none, &[], &[], &[barrier(slot.image, written, read)]);
        raw.cmd_pipeline_barrier(commands, transfer, vk::PipelineStageFlags::BOTTOM_OF_PIPE, none, &[], &[], &[barrier(source, read, shown)]);

        let copy = vk::BufferImageCopy::default()
            .image_subresource(LAYER)
            .image_extent(vk::Extent3D { width: shape.width, height: shape.height, depth: 1 });
        raw.cmd_copy_image_to_buffer(commands, slot.image, read.0, slot.buffer, &[copy]);
        let ready = vk::BufferMemoryBarrier::default()
            .buffer(slot.buffer)
            .size(vk::WHOLE_SIZE)
            .src_access_mask(vk::AccessFlags::TRANSFER_WRITE)
            .dst_access_mask(vk::AccessFlags::HOST_READ)
            .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED);
        raw.cmd_pipeline_barrier(commands, transfer, vk::PipelineStageFlags::HOST, none, &[], &[ready], &[]);
        raw.end_command_buffer(commands)?;

        let stages = vec![transfer; waits.len()];
        let (commands, signals) = ([commands], [done]);
        let submit = vk::SubmitInfo::default()
            .wait_semaphores(waits)
            .wait_dst_stage_mask(&stages)
            .command_buffers(&commands)
            .signal_semaphores(&signals);
        raw.queue_submit(queue, &[submit], slot.fence)
    }

    unsafe fn harvest(&mut self) {
        while let Some(&index) = self.order.first() {
            let slot = &mut self.slots[index];
            if !matches!(self.raw.get_fence_status(slot.fence), Ok(true)) {
                return;
            }
            self.order.remove(0);
            slot.pending = false;
            if let Some(shape) = self.shape {
                self.link.dispatch(Job {
                    ptr: slot.mapped,
                    width: shape.width,
                    height: shape.height,
                    frame: slot.frame,
                    pts_ns: slot.pts_ns,
                    flipped: false,
                    busy: slot.busy.clone(),
                });
            }
        }
    }

    fn memory_type(&self, allowed: u32, wanted: vk::MemoryPropertyFlags) -> Option<u32> {
        (0..self.memory.memory_type_count)
            .find(|&index| allowed & (1 << index) != 0 && self.memory.memory_types[index as usize].property_flags.contains(wanted))
    }

    unsafe fn allocate(&self, needs: vk::MemoryRequirements, wanted: &[vk::MemoryPropertyFlags]) -> Result<vk::DeviceMemory, vk::Result> {
        let kind = wanted
            .iter()
            .find_map(|&flags| self.memory_type(needs.memory_type_bits, flags))
            .ok_or(vk::Result::ERROR_FEATURE_NOT_PRESENT)?;
        self.raw.allocate_memory(&vk::MemoryAllocateInfo::default().allocation_size(needs.size).memory_type_index(kind), None)
    }

    unsafe fn build(&mut self, shape: Shape) -> Result<(), vk::Result> {
        let pool = vk::CommandPoolCreateInfo::default()
            .queue_family_index(shape.family)
            .flags(vk::CommandPoolCreateFlags::RESET_COMMAND_BUFFER);
        self.pool = self.raw.create_command_pool(&pool, None)?;
        let commands = self
            .raw
            .allocate_command_buffers(&vk::CommandBufferAllocateInfo::default().command_pool(self.pool).command_buffer_count(SLOTS as u32))?;
        for commands in commands {
            self.slots.push(Slot {
                commands,
                fence: vk::Fence::null(),
                image: vk::Image::null(),
                image_memory: vk::DeviceMemory::null(),
                buffer: vk::Buffer::null(),
                buffer_memory: vk::DeviceMemory::null(),
                mapped: 0,
                pending: false,
                busy: Arc::new(AtomicBool::new(false)),
                frame: 0,
                pts_ns: 0,
            });
        }
        for index in 0..self.slots.len() {
            self.fill_slot(index, shape)?;
        }
        self.shape = Some(shape);
        Ok(())
    }

    unsafe fn fill_slot(&mut self, index: usize, shape: Shape) -> Result<(), vk::Result> {
        let raw = self.raw.clone();
        let image = vk::ImageCreateInfo::default()
            .image_type(vk::ImageType::TYPE_2D)
            .format(shape.format)
            .extent(vk::Extent3D { width: shape.width, height: shape.height, depth: 1 })
            .mip_levels(1)
            .array_layers(1)
            .samples(vk::SampleCountFlags::TYPE_1)
            .tiling(vk::ImageTiling::OPTIMAL)
            .usage(vk::ImageUsageFlags::TRANSFER_SRC | vk::ImageUsageFlags::TRANSFER_DST);
        self.slots[index].fence = raw.create_fence(&vk::FenceCreateInfo::default(), None)?;
        let image = raw.create_image(&image, None)?;
        self.slots[index].image = image;
        let memory = self.allocate(raw.get_image_memory_requirements(image), &[vk::MemoryPropertyFlags::DEVICE_LOCAL, vk::MemoryPropertyFlags::empty()])?;
        self.slots[index].image_memory = memory;
        raw.bind_image_memory(image, memory, 0)?;

        let size = shape.width as u64 * shape.height as u64 * 4;
        let buffer = raw.create_buffer(&vk::BufferCreateInfo::default().size(size).usage(vk::BufferUsageFlags::TRANSFER_DST), None)?;
        self.slots[index].buffer = buffer;
        let shared = vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT;
        let memory = self.allocate(raw.get_buffer_memory_requirements(buffer), &[shared | vk::MemoryPropertyFlags::HOST_CACHED, shared])?;
        self.slots[index].buffer_memory = memory;
        raw.bind_buffer_memory(buffer, memory, 0)?;
        self.slots[index].mapped = raw.map_memory(memory, 0, vk::WHOLE_SIZE, vk::MemoryMapFlags::empty())? as usize;
        Ok(())
    }

    unsafe fn release(&mut self) {
        self.finish_pending();
        let deadline = Instant::now() + Duration::from_nanos(FENCE_TIMEOUT_NS);
        while self.slots.iter().any(|slot| slot.busy.load(Ordering::Acquire)) && Instant::now() < deadline {
            std::thread::sleep(Duration::from_micros(200));
        }
        for slot in self.slots.drain(..) {
            self.raw.destroy_fence(slot.fence, None);
            self.raw.destroy_image(slot.image, None);
            self.raw.free_memory(slot.image_memory, None);
            if slot.busy.load(Ordering::Acquire) {
                self.link.log("kept a buffer mapped because the copy thread still reads it");
                continue;
            }
            self.raw.destroy_buffer(slot.buffer, None);
            self.raw.free_memory(slot.buffer_memory, None);
        }
        self.raw.destroy_command_pool(self.pool, None);
        self.pool = vk::CommandPool::null();
        self.order.clear();
        self.shape = None;
    }

    unsafe fn destroy(mut self) {
        self.release();
        let left = self.swapchains.drain().map(|(_, swapchain)| swapchain.done);
        for semaphore in left.chain(self.retired.drain(..).map(|(_, done)| done)).flatten() {
            self.raw.destroy_semaphore(semaphore, None);
        }
    }
}

fn is_srgb(format: vk::Format) -> bool {
    matches!(format, vk::Format::B8G8R8A8_SRGB | vk::Format::R8G8B8A8_SRGB | vk::Format::A8B8G8R8_SRGB_PACK32)
}

fn fit(source: (u32, u32), out: (u32, u32)) -> (i32, i32, i32, i32) {
    let scale = (out.0 as f64 / source.0 as f64).min(out.1 as f64 / source.1 as f64);
    let width = ((source.0 as f64 * scale).round() as i32).clamp(1, out.0 as i32);
    let height = ((source.1 as f64 * scale).round() as i32).clamp(1, out.1 as i32);
    ((out.0 as i32 - width) / 2, (out.1 as i32 - height) / 2, width, height)
}
