use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use jni::objects::{JByteBuffer, JClass, JString};
use jni::sys::{jboolean, jint, jlong};
use jni::JNIEnv;
use norisk_share::{Layer, LatestFrame, SystemDecoder, Watch};

const MAX_WATCHES: usize = 4;

static WATCHES: Mutex<Option<HashMap<String, Watch>>> = Mutex::new(None);

fn replace_watch(sharer: &str, next: Option<Watch>) -> bool {
    let Ok(mut guard) = WATCHES.lock() else { return false };
    let watches = guard.get_or_insert_with(HashMap::new);
    let previous = match next {
        Some(_) if !watches.contains_key(sharer) && watches.len() >= MAX_WATCHES => return false,
        Some(watch) => watches.insert(sharer.to_owned(), watch),
        None => watches.remove(sharer),
    };
    drop(guard);
    drop(previous);
    true
}

fn with_watch<T>(sharer: &str, read: impl FnOnce(&Watch) -> T) -> Option<T> {
    WATCHES.lock().ok()?.as_ref()?.get(sharer).map(read)
}

fn watched_frames(sharer: &str) -> Option<Arc<LatestFrame>> {
    with_watch(sharer, |watch| watch.frames().clone())
}

fn text(env: &mut JNIEnv, value: &JString) -> Option<String> {
    env.get_string(value).map(String::from).ok()
}

#[no_mangle]
pub extern "system" fn Java_gg_norisk_friends_calls_NativeCalls_watchShare(mut env: JNIEnv, _: JClass, sharer: JString, http_base: JString, room: JString, token: JString) -> jboolean {
    let (Some(sharer), Some(http_base), Some(room), Some(token)) = (text(&mut env, &sharer), text(&mut env, &http_base), text(&mut env, &room), text(&mut env, &token)) else { return 0 };
    replace_watch(&sharer, None);
    match SystemDecoder::new() {
        Ok(decoder) => replace_watch(&sharer, Some(Watch::start(&http_base, &room, &token, Box::new(decoder)))).into(),
        Err(e) => {
            log::warn!("screen share decoder unavailable: {e}");
            0
        }
    }
}

#[no_mangle]
pub extern "system" fn Java_gg_norisk_friends_calls_NativeCalls_stopShare(mut env: JNIEnv, _: JClass, sharer: JString) {
    if let Some(sharer) = text(&mut env, &sharer) {
        replace_watch(&sharer, None);
    }
}

#[no_mangle]
pub extern "system" fn Java_gg_norisk_friends_calls_NativeCalls_isWatchingShare(mut env: JNIEnv, _: JClass, sharer: JString) -> jboolean {
    text(&mut env, &sharer).and_then(|sharer| with_watch(&sharer, Watch::is_running)).unwrap_or(false).into()
}

#[no_mangle]
pub extern "system" fn Java_gg_norisk_friends_calls_NativeCalls_setShareLayer(mut env: JNIEnv, _: JClass, sharer: JString, high: jboolean) {
    let layer = if high != 0 { Layer::High } else { Layer::Low };
    if let Some(sharer) = text(&mut env, &sharer) {
        with_watch(&sharer, |watch| watch.set_layer(layer));
    }
}

#[no_mangle]
pub extern "system" fn Java_gg_norisk_friends_calls_NativeCalls_shareFrame(mut env: JNIEnv, _: JClass, sharer: JString, buffer: JByteBuffer, last_sequence: jint) -> jlong {
    let Some(frames) = text(&mut env, &sharer).and_then(|sharer| watched_frames(&sharer)) else { return 0 };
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stopping_an_unknown_sharer_is_harmless() {
        assert!(replace_watch("nobody", None));
        assert!(watched_frames("nobody").is_none());
    }
}
