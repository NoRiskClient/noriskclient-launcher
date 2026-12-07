#![cfg(target_os = "linux")]

use std::ffi::CString;
use std::io;
use std::ptr::NonNull;
use std::sync::atomic::{fence, AtomicU32, AtomicU64, Ordering};

pub const MAGIC: u32 = 0x4E52_4346;
pub const VERSION: u32 = 2;
pub const SLOTS: usize = 3;
pub const FORMAT_BGRA: u32 = 1;
const PAGE: usize = 4096;

#[repr(C, align(64))]
struct Header {
    magic: u32,
    version: u32,
    slot_count: u32,
    _reserved: u32,
    slot_capacity: u64,
    producer_pid: AtomicU32,
    consumer_pid: AtomicU32,
    latest: AtomicU64,
    written: AtomicU64,
    target_width: AtomicU32,
    target_height: AtomicU32,
}

#[repr(C, align(64))]
struct SlotHeader {
    seq: AtomicU64,
    width: AtomicU32,
    height: AtomicU32,
    stride: AtomicU32,
    format: AtomicU32,
    flipped: AtomicU32,
    _reserved: u32,
    pts_ns: AtomicU64,
    frame: AtomicU64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FrameInfo {
    pub sequence: u64,
    pub frame: u64,
    pub width: u32,
    pub height: u32,
    pub stride: u32,
    pub format: u32,
    pub flipped: bool,
    pub pts_ns: u64,
}

pub struct FrameShm {
    base: NonNull<u8>,
    len: usize,
    name: CString,
    owner: bool,
    capacity: usize,
}

unsafe impl Send for FrameShm {}
unsafe impl Sync for FrameShm {}

fn align_up(value: usize, align: usize) -> usize {
    value.div_ceil(align) * align
}

fn data_offset() -> usize {
    align_up(std::mem::size_of::<Header>() + SLOTS * std::mem::size_of::<SlotHeader>(), PAGE)
}

pub fn monotonic_ns() -> u64 {
    let mut ts = libc::timespec { tv_sec: 0, tv_nsec: 0 };
    unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut ts) };
    ts.tv_sec as u64 * 1_000_000_000 + ts.tv_nsec as u64
}

impl FrameShm {
    pub fn create(name: &str, slot_capacity: usize) -> io::Result<Self> {
        let cname = CString::new(name).map_err(io::Error::other)?;
        let slot_capacity = align_up(slot_capacity, PAGE);
        let len = data_offset() + SLOTS * slot_capacity;
        unsafe {
            libc::shm_unlink(cname.as_ptr());
            let fd = libc::shm_open(cname.as_ptr(), libc::O_CREAT | libc::O_EXCL | libc::O_RDWR, 0o600);
            if fd < 0 {
                return Err(io::Error::last_os_error());
            }
            if libc::ftruncate(fd, len as libc::off_t) != 0 {
                let err = io::Error::last_os_error();
                libc::close(fd);
                libc::shm_unlink(cname.as_ptr());
                return Err(err);
            }
            let mut shm = Self::map(fd, len, cname, true)?;
            shm.capacity = slot_capacity;
            let header = shm.header_mut_ptr();
            header.write(Header {
                magic: 0,
                version: VERSION,
                slot_count: SLOTS as u32,
                _reserved: 0,
                slot_capacity: slot_capacity as u64,
                producer_pid: AtomicU32::new(0),
                consumer_pid: AtomicU32::new(std::process::id()),
                latest: AtomicU64::new(0),
                written: AtomicU64::new(0),
                target_width: AtomicU32::new(0),
                target_height: AtomicU32::new(0),
            });
            fence(Ordering::Release);
            (*header).magic = MAGIC;
            Ok(shm)
        }
    }

    pub fn open(name: &str) -> io::Result<Self> {
        let cname = CString::new(name).map_err(io::Error::other)?;
        unsafe {
            let fd = libc::shm_open(cname.as_ptr(), libc::O_RDWR, 0);
            if fd < 0 {
                return Err(io::Error::last_os_error());
            }
            let mut stat: libc::stat = std::mem::zeroed();
            if libc::fstat(fd, &mut stat) != 0 {
                let err = io::Error::last_os_error();
                libc::close(fd);
                return Err(err);
            }
            let len = stat.st_size as usize;
            if len < data_offset() {
                libc::close(fd);
                return Err(io::Error::new(io::ErrorKind::InvalidData, "shm too small"));
            }
            let mut shm = Self::map(fd, len, cname, false)?;
            let header = &*shm.header_mut_ptr();
            fence(Ordering::Acquire);
            if header.magic != MAGIC || header.version != VERSION || header.slot_count as usize != SLOTS {
                return Err(io::Error::new(io::ErrorKind::InvalidData, "shm header mismatch"));
            }
            let capacity = header.slot_capacity as usize;
            if data_offset() + SLOTS * capacity > len {
                return Err(io::Error::new(io::ErrorKind::InvalidData, "shm size mismatch"));
            }
            header.producer_pid.store(std::process::id(), Ordering::Relaxed);
            shm.capacity = capacity;
            Ok(shm)
        }
    }

    unsafe fn map(fd: libc::c_int, len: usize, name: CString, owner: bool) -> io::Result<Self> {
        let ptr = libc::mmap(std::ptr::null_mut(), len, libc::PROT_READ | libc::PROT_WRITE, libc::MAP_SHARED, fd, 0);
        libc::close(fd);
        if ptr == libc::MAP_FAILED {
            return Err(io::Error::last_os_error());
        }
        Ok(Self { base: NonNull::new_unchecked(ptr as *mut u8), len, name, owner, capacity: 0 })
    }

    fn header_mut_ptr(&self) -> *mut Header {
        self.base.as_ptr() as *mut Header
    }

    fn header(&self) -> &Header {
        unsafe { &*self.header_mut_ptr() }
    }

    fn slot(&self, index: usize) -> &SlotHeader {
        unsafe { &*(self.base.as_ptr().add(std::mem::size_of::<Header>()) as *const SlotHeader).add(index) }
    }

    fn slot_data(&self, index: usize) -> *mut u8 {
        unsafe { self.base.as_ptr().add(data_offset() + index * self.capacity) }
    }

    pub fn slot_capacity(&self) -> usize {
        self.capacity
    }

    pub fn producer_pid(&self) -> u32 {
        self.header().producer_pid.load(Ordering::Relaxed)
    }

    pub fn consumer_alive(&self) -> bool {
        let pid = self.header().consumer_pid.load(Ordering::Acquire);
        pid != 0 && unsafe { libc::kill(pid as libc::pid_t, 0) } == 0
    }

    pub fn set_target_size(&self, width: u32, height: u32) {
        let header = self.header();
        header.target_width.store(width, Ordering::Relaxed);
        header.target_height.store(height, Ordering::Release);
    }

    pub fn target_size(&self) -> (u32, u32) {
        let header = self.header();
        let height = header.target_height.load(Ordering::Acquire);
        (header.target_width.load(Ordering::Relaxed), height)
    }

    pub fn written(&self) -> u64 {
        self.header().written.load(Ordering::Relaxed)
    }

    pub fn begin_write(&self, width: u32, height: u32, stride: u32) -> Option<FrameWriter<'_>> {
        let bytes = stride as usize * height as usize;
        if bytes == 0 || bytes > self.slot_capacity() {
            return None;
        }
        let sequence = self.header().written.fetch_add(1, Ordering::Relaxed) + 1;
        let index = (sequence % SLOTS as u64) as usize;
        let slot = self.slot(index);
        slot.seq.store(sequence * 2 - 1, Ordering::Relaxed);
        fence(Ordering::Release);
        Some(FrameWriter { shm: self, index, sequence, width, height, stride })
    }

    pub fn read_latest(&self, after: u64, out: &mut Vec<u8>) -> Option<FrameInfo> {
        let header = self.header();
        let sequence = header.latest.load(Ordering::Acquire);
        if sequence == 0 || sequence <= after {
            return None;
        }
        let index = (sequence % SLOTS as u64) as usize;
        let slot = self.slot(index);
        let before = slot.seq.load(Ordering::Acquire);
        if before != sequence * 2 {
            return None;
        }
        let info = FrameInfo {
            sequence,
            frame: slot.frame.load(Ordering::Relaxed),
            width: slot.width.load(Ordering::Relaxed),
            height: slot.height.load(Ordering::Relaxed),
            stride: slot.stride.load(Ordering::Relaxed),
            format: slot.format.load(Ordering::Relaxed),
            flipped: slot.flipped.load(Ordering::Relaxed) != 0,
            pts_ns: slot.pts_ns.load(Ordering::Relaxed),
        };
        let bytes = info.stride as usize * info.height as usize;
        if bytes > self.slot_capacity() {
            return None;
        }
        out.resize(bytes, 0);
        unsafe { std::ptr::copy_nonoverlapping(self.slot_data(index), out.as_mut_ptr(), bytes) };
        fence(Ordering::Acquire);
        if slot.seq.load(Ordering::Relaxed) != before {
            return None;
        }
        Some(info)
    }
}

pub fn remove_orphans(name_of: impl Fn(u32) -> String) -> usize {
    let Ok(entries) = std::fs::read_dir("/dev/shm") else { return 0 };
    let mut removed = 0;
    for entry in entries.flatten() {
        let file = entry.file_name();
        let Some(file) = file.to_str() else { continue };
        let digits = file.len() - file.trim_end_matches(|c: char| c.is_ascii_digit()).len();
        let Ok(pid) = file[file.len() - digits..].parse::<u32>() else { continue };
        let name = format!("/{file}");
        if name != name_of(pid) || process_alive(pid) {
            continue;
        }
        let Ok(cname) = CString::new(name) else { continue };
        if unsafe { libc::shm_unlink(cname.as_ptr()) } == 0 {
            removed += 1;
        }
    }
    removed
}

fn process_alive(pid: u32) -> bool {
    pid != 0 && (unsafe { libc::kill(pid as libc::pid_t, 0) } == 0 || io::Error::last_os_error().raw_os_error() == Some(libc::EPERM))
}

impl Drop for FrameShm {
    fn drop(&mut self) {
        unsafe {
            if self.owner {
                self.header().consumer_pid.store(0, Ordering::Release);
            }
            libc::munmap(self.base.as_ptr() as *mut libc::c_void, self.len);
            if self.owner {
                libc::shm_unlink(self.name.as_ptr());
            }
        }
    }
}

pub struct FrameWriter<'a> {
    shm: &'a FrameShm,
    index: usize,
    sequence: u64,
    width: u32,
    height: u32,
    stride: u32,
}

impl FrameWriter<'_> {
    pub fn data(&mut self) -> &mut [u8] {
        let bytes = self.stride as usize * self.height as usize;
        unsafe { std::slice::from_raw_parts_mut(self.shm.slot_data(self.index), bytes) }
    }

    pub fn commit(self, frame: u64, pts_ns: u64, flipped: bool) {
        let slot = self.shm.slot(self.index);
        slot.width.store(self.width, Ordering::Relaxed);
        slot.height.store(self.height, Ordering::Relaxed);
        slot.stride.store(self.stride, Ordering::Relaxed);
        slot.format.store(FORMAT_BGRA, Ordering::Relaxed);
        slot.flipped.store(flipped as u32, Ordering::Relaxed);
        slot.pts_ns.store(pts_ns, Ordering::Relaxed);
        slot.frame.store(frame, Ordering::Relaxed);
        slot.seq.store(self.sequence * 2, Ordering::Release);
        self.shm.header().latest.store(self.sequence, Ordering::Release);
    }
}
