use std::cell::RefCell;
use std::ffi::{c_char, c_int, c_void, CString};
use std::path::{Path, PathBuf};

use gtk::gdk;
use gtk::glib;
use gtk::prelude::*;

const WIDTH: i32 = 340;
const HEIGHT: i32 = 96;
const MARGIN: i32 = 24;
const TOP_MARGIN: i32 = 110;
const HOLD_MS: u64 = 2600;
const FADE_MS: u64 = 400;
const FADE_STEPS: u32 = 16;
const WARNING: &str = "#facc15";

const FONTS: [&str; 2] = ["fonts/smallcaps.ttf", "fonts/minecraft.woff2"];

const SAVED_ICON: &str = "M2 12.5v-1c0-3.287 0-4.931.908-6.038a4 4 0 0 1 .554-.554C4.57 4 6.212 4 9.5 4c3.287 0 4.931 0 6.038.908a4 4 0 0 1 .554.554c.702.855.861 2.031.897 4.038l.67-.33c1.945-.972 2.918-1.459 3.63-1.019S22 9.68 22 11.854v.292c0 2.175 0 3.263-.711 3.703c-.712.44-1.685-.047-3.63-1.02l-.67-.329c-.036 2.007-.195 3.183-.897 4.038a4 4 0 0 1-.554.554C14.43 20 12.788 20 9.5 20c-3.287 0-4.931 0-6.038-.908a4 4 0 0 1-.554-.554C2 17.43 2 15.788 2 12.5m11.56-2.94a1.5 1.5 0 1 0-2.121-2.12a1.5 1.5 0 0 0 2.122 2.12";
const WARNING_ICON: &str = "M5.312 10.762C8.23 5.587 9.689 3 12 3s3.77 2.587 6.688 7.762l.364.644c2.425 4.3 3.638 6.45 2.542 8.022S17.786 21 12.364 21h-.728c-5.422 0-8.134 0-9.23-1.572s.117-3.722 2.542-8.022zM12 7.25a.75.75 0 0 1 .75.75v5a.75.75 0 0 1-1.5 0V8a.75.75 0 0 1 .75-.75M12 17a1 1 0 1 0 0-2a1 1 0 0 0 0 2";

struct Toast {
    window: gtk::Window,
    panel: gtk::Box,
    icon: gtk::Image,
    title: gtk::Label,
    detail: gtk::Label,
    css: gtk::CssProvider,
    generation: u64,
}

thread_local! {
    static DISPLAY: RefCell<Option<gdk::Display>> = const { RefCell::new(None) };
    static TOAST: RefCell<Option<Toast>> = const { RefCell::new(None) };
}

pub fn available() -> bool {
    if std::env::var_os("DISPLAY").is_none() {
        return false;
    }
    DISPLAY.with(|slot| {
        if slot.borrow().is_some() {
            return true;
        }
        let name = std::env::var("DISPLAY").unwrap_or_default();
        let opened = gdk::Display::open(&name).filter(|display| display.type_().name() == "GdkX11Display");
        let found = opened.is_some();
        *slot.borrow_mut() = opened;
        found
    })
}

pub fn install_fonts(app: &tauri::AppHandle) {
    use tauri::Manager;
    let Ok(dir) = app.path().app_cache_dir().map(|dir| dir.join("overlay-fonts")) else {
        return;
    };
    if std::fs::create_dir_all(&dir).is_err() {
        return;
    }
    let resolver = app.asset_resolver();
    let files: Vec<PathBuf> = FONTS
        .iter()
        .filter_map(|asset| {
            let bytes = resolver.get((*asset).to_string())?.bytes;
            let path = dir.join(Path::new(asset).file_name()?);
            let current = std::fs::read(&path).ok();
            if current.as_deref() != Some(bytes.as_slice()) {
                std::fs::write(&path, &bytes).ok()?;
            }
            Some(path)
        })
        .collect();
    unsafe { register_fonts(&files) };
}

unsafe fn register_fonts(files: &[PathBuf]) {
    let add = libc::dlsym(libc::RTLD_DEFAULT, c"FcConfigAppFontAddFile".as_ptr());
    if add.is_null() {
        return;
    }
    let add: unsafe extern "C" fn(*mut c_void, *const c_char) -> c_int = std::mem::transmute(add);
    for file in files {
        if let Ok(path) = CString::new(file.to_string_lossy().as_bytes()) {
            add(std::ptr::null_mut(), path.as_ptr());
        }
    }
    let default_map = libc::dlsym(libc::RTLD_DEFAULT, c"pango_cairo_font_map_get_default".as_ptr());
    let changed = libc::dlsym(libc::RTLD_DEFAULT, c"pango_fc_font_map_config_changed".as_ptr());
    if !default_map.is_null() && !changed.is_null() {
        let default_map: unsafe extern "C" fn() -> *mut c_void = std::mem::transmute(default_map);
        let changed: unsafe extern "C" fn(*mut c_void) = std::mem::transmute(changed);
        changed(default_map());
    }
}

fn build(display: &gdk::Display) -> Toast {
    let window = gtk::Window::new(gtk::WindowType::Popup);
    window.set_screen(&display.default_screen());
    if let Some(visual) = display.default_screen().rgba_visual() {
        window.set_visual(Some(&visual));
    }
    window.set_app_paintable(true);
    window.set_default_size(WIDTH, HEIGHT);
    window.set_size_request(WIDTH, HEIGHT);
    window.set_accept_focus(false);
    window.set_widget_name("norisk-clip-toast");

    let panel = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    panel.set_widget_name("panel");
    let icon = gtk::Image::new();
    icon.set_valign(gtk::Align::Center);
    let text = gtk::Box::new(gtk::Orientation::Vertical, 2);
    text.set_valign(gtk::Align::Center);
    text.set_hexpand(true);
    let title = gtk::Label::new(None);
    title.set_widget_name("title");
    let detail = gtk::Label::new(None);
    detail.set_widget_name("detail");
    for label in [&title, &detail] {
        label.set_xalign(0.0);
        label.set_ellipsize(gtk::pango::EllipsizeMode::End);
        text.pack_start(label, false, false, 0);
    }
    panel.pack_start(&icon, false, false, 0);
    panel.pack_start(&text, true, true, 0);
    window.add(&panel);

    let css = gtk::CssProvider::new();
    gtk::StyleContext::add_provider_for_screen(
        &display.default_screen(),
        &css,
        gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
    );

    window.connect_realize(|window| {
        if let Some(gdk_window) = window.window() {
            gdk_window.input_shape_combine_region(&gtk::cairo::Region::create(), 0, 0);
        }
    });

    Toast { window, panel, icon, title, detail, css, generation: 0 }
}

fn style(edge: &str) -> String {
    format!(
        "#norisk-clip-toast {{ background: transparent; }}
         #panel {{
           padding: 0 16px;
           border-radius: 8px;
           border: 1px solid alpha({edge}, 0.5);
           border-bottom: 2px solid {edge};
           background-color: rgba(0, 0, 0, 0.85);
           background-image: linear-gradient(alpha({edge}, 0.125), alpha({edge}, 0.125));
         }}
         #title {{
           font-family: 'Minecraft NRC SmallCaps', 'SmallCaps', monospace;
           font-size: 16px;
           letter-spacing: 1px;
           color: #ffffff;
           text-shadow: 0 1px 2px rgba(0, 0, 0, 0.6);
         }}
         #detail {{
           font-family: 'Minecraft', 'MinecraftTen', sans-serif;
           font-size: 12px;
           color: rgba(255, 255, 255, 0.6);
         }}"
    )
}

fn icon(path: &str, color: &str) -> Option<gtk::gdk_pixbuf::Pixbuf> {
    let svg = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"24\" height=\"24\" viewBox=\"0 0 24 24\"><path fill=\"{color}\" fill-rule=\"evenodd\" clip-rule=\"evenodd\" d=\"{path}\"/></svg>"
    );
    let loader = gtk::gdk_pixbuf::PixbufLoader::with_type("svg").ok()?;
    loader.set_size(24, 24);
    loader.write(svg.as_bytes()).ok()?;
    loader.close().ok()?;
    loader.pixbuf()
}

fn sanitize(color: &str) -> Option<String> {
    let hex = color.strip_prefix('#')?;
    (matches!(hex.len(), 3 | 6) && hex.chars().all(|c| c.is_ascii_hexdigit())).then(|| format!("#{hex}"))
}

pub fn show(summary: &str, body: &str, failed: bool, accent: &str) {
    let Some(display) = DISPLAY.with(|slot| slot.borrow().clone()) else {
        return;
    };
    let edge = if failed { WARNING.to_string() } else { sanitize(accent).unwrap_or_else(|| "#3b82f6".into()) };
    TOAST.with(|slot| {
        let mut slot = slot.borrow_mut();
        let toast = slot.get_or_insert_with(|| build(&display));
        toast.generation += 1;
        let generation = toast.generation;

        let _ = toast.css.load_from_data(style(&edge).as_bytes());
        toast.icon.set_from_pixbuf(icon(if failed { WARNING_ICON } else { SAVED_ICON }, &edge).as_ref());
        toast.title.set_text(summary);
        toast.detail.set_text(body);
        toast.detail.set_visible(!body.is_empty());
        toast.panel.set_opacity(1.0);

        let monitor = display.primary_monitor().or_else(|| display.monitor(0));
        let origin = monitor.map(|monitor| monitor.geometry()).map(|area| (area.x(), area.y())).unwrap_or((0, 0));
        toast.window.move_(origin.0 + MARGIN, origin.1 + TOP_MARGIN);
        toast.window.show_all();
        toast.detail.set_visible(!body.is_empty());

        glib::timeout_add_local_once(std::time::Duration::from_millis(HOLD_MS), move || fade(generation, 1));
    });
}

fn fade(generation: u64, step: u32) {
    TOAST.with(|slot| {
        let slot = slot.borrow();
        let Some(toast) = slot.as_ref().filter(|toast| toast.generation == generation) else {
            return;
        };
        if step >= FADE_STEPS {
            toast.window.hide();
            return;
        }
        toast.panel.set_opacity(1.0 - f64::from(step) / f64::from(FADE_STEPS));
        glib::timeout_add_local_once(std::time::Duration::from_millis(FADE_MS / u64::from(FADE_STEPS)), move || {
            fade(generation, step + 1)
        });
    });
}
