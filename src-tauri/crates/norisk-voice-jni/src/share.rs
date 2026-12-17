use std::sync::{Arc, Mutex, OnceLock};

use jni::objects::{JByteBuffer, JClass, JString};
use jni::sys::{jboolean, jint, jlong};
use jni::JNIEnv;
use norisk_share::{LatestFrame, OpenH264, Watch};

static FRAMES: OnceLock<Arc<LatestFrame>> = OnceLock::new();
static WATCH: Mutex<Option<Watch>> = Mutex::new(None);

fn frames() -> &'static Arc<LatestFrame> {
    FRAMES.get_or_init(Default::default)
}

fn replace_watch(next: Option<Watch>) {
    let previous = WATCH.lock().ok().and_then(|mut watch| std::mem::replace(&mut *watch, next));
    drop(previous);
}

#[no_mangle]
pub extern "system" fn Java_gg_norisk_friends_calls_NativeCalls_watchShare(mut env: JNIEnv, _: JClass, http_base: JString, room: JString, token: JString) -> jboolean {
    let mut text = |value: &JString| env.get_string(value).map(String::from);
    let (Ok(http_base), Ok(room), Ok(token)) = (text(&http_base), text(&room), text(&token)) else { return 0 };
    replace_watch(None);
    match OpenH264::new() {
        Ok(decoder) => {
            replace_watch(Some(Watch::start(&http_base, &room, &token, frames().clone(), Box::new(decoder))));
            1
        }
        Err(e) => {
            log::warn!("screen share decoder unavailable: {e}");
            0
        }
    }
}

#[no_mangle]
pub extern "system" fn Java_gg_norisk_friends_calls_NativeCalls_stopShare(_: JNIEnv, _: JClass) {
    replace_watch(None);
    frames().clear();
}

#[no_mangle]
pub extern "system" fn Java_gg_norisk_friends_calls_NativeCalls_isWatchingShare(_: JNIEnv, _: JClass) -> jboolean {
    WATCH.lock().is_ok_and(|watch| watch.as_ref().is_some_and(Watch::is_running)).into()
}

#[no_mangle]
pub extern "system" fn Java_gg_norisk_friends_calls_NativeCalls_shareFrame(env: JNIEnv, _: JClass, buffer: JByteBuffer, last_sequence: jint) -> jlong {
    let (Ok(address), Ok(capacity)) = (env.get_direct_buffer_address(&buffer), env.get_direct_buffer_capacity(&buffer)) else { return 0 };
    frames()
        .read(|frame| {
            if frame.sequence == last_sequence as u32 || frame.rgba.is_empty() {
                return 0;
            }
            if frame.rgba.len() <= capacity {
                unsafe { std::ptr::copy_nonoverlapping(frame.rgba.as_ptr(), address, frame.rgba.len()) };
            }
            ((frame.width as jlong) << 48) | ((frame.height as jlong) << 32) | frame.sequence as jlong
        })
        .unwrap_or(0)
}
