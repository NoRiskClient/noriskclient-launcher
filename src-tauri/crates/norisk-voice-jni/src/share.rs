use std::sync::{Arc, Mutex};

use jni::objects::{JByteBuffer, JClass, JString};
use jni::sys::{jboolean, jint, jlong};
use jni::JNIEnv;
use norisk_share::{LatestFrame, SystemDecoder, Watch};

static WATCH: Mutex<Option<Watch>> = Mutex::new(None);

fn replace_watch(next: Option<Watch>) {
    let previous = WATCH.lock().ok().and_then(|mut watch| std::mem::replace(&mut *watch, next));
    drop(previous);
}

fn watched_frames() -> Option<Arc<LatestFrame>> {
    WATCH.lock().ok()?.as_ref().map(|watch| watch.frames().clone())
}

#[no_mangle]
pub extern "system" fn Java_gg_norisk_friends_calls_NativeCalls_watchShare(mut env: JNIEnv, _: JClass, http_base: JString, room: JString, token: JString) -> jboolean {
    let mut text = |value: &JString| env.get_string(value).map(String::from);
    let (Ok(http_base), Ok(room), Ok(token)) = (text(&http_base), text(&room), text(&token)) else { return 0 };
    replace_watch(None);
    match SystemDecoder::new() {
        Ok(decoder) => {
            replace_watch(Some(Watch::start(&http_base, &room, &token, Box::new(decoder))));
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
}

#[no_mangle]
pub extern "system" fn Java_gg_norisk_friends_calls_NativeCalls_isWatchingShare(_: JNIEnv, _: JClass) -> jboolean {
    WATCH.lock().is_ok_and(|watch| watch.as_ref().is_some_and(Watch::is_running)).into()
}

#[no_mangle]
pub extern "system" fn Java_gg_norisk_friends_calls_NativeCalls_shareFrame(env: JNIEnv, _: JClass, buffer: JByteBuffer, last_sequence: jint) -> jlong {
    let Some(frames) = watched_frames() else { return 0 };
    let (Ok(address), Ok(capacity)) = (env.get_direct_buffer_address(&buffer), env.get_direct_buffer_capacity(&buffer)) else { return 0 };
    frames
        .read(last_sequence as u32, |frame| {
            if frame.rgba.len() <= capacity {
                unsafe { std::ptr::copy_nonoverlapping(frame.rgba.as_ptr(), address, frame.rgba.len()) };
            }
            ((frame.width as jlong) << 48) | ((frame.height as jlong) << 32) | frame.sequence as jlong
        })
        .unwrap_or(0)
}
