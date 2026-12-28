use tauri::plugin::{Builder, TauriPlugin};
use tauri::{Runtime, Window};

pub fn plugin<R: Runtime>() -> TauriPlugin<R> {
    Builder::new("window-borders")
        .on_window_ready(|window| {
            if let Err(e) = attach_resize_borders(&window) {
                log::warn!("Window {} cannot be resized with the mouse: {e}", window.label());
            }
        })
        .build()
}

fn attach_resize_borders<R: Runtime>(window: &Window<R>) -> tauri::Result<()> {
    if window.is_resizable()? && !window.is_decorated()? {
        window.set_resizable(true)?;
    }
    Ok(())
}
