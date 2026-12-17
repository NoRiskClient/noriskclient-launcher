use std::sync::Mutex;

use jni::objects::{JByteBuffer, JClass, JString};
use jni::sys::{jboolean, jint, jlong, jstring};
use jni::JNIEnv;
use norisk_share::{Quality, Share, SourceId};

static SHARE: Mutex<Option<Share>> = Mutex::new(None);

fn text(env: &mut JNIEnv, value: &JString) -> Option<String> {
    env.get_string(value).map(String::from).ok()
}

fn java_string(env: &JNIEnv, value: Option<String>) -> jstring {
    value.and_then(|value| env.new_string(value).ok()).map_or(std::ptr::null_mut(), |s| s.into_raw())
}

fn quality(index: jint) -> Option<Quality> {
    u8::try_from(index).ok().and_then(Quality::from_index)
}

fn replace_share(next: Option<Share>) {
    let previous = SHARE.lock().ok().and_then(|mut share| std::mem::replace(&mut *share, next));
    drop(previous);
}

fn with_share<R>(read: impl FnOnce(&Share) -> R) -> Option<R> {
    SHARE.lock().ok()?.as_ref().map(read)
}

fn sources_json(game: Option<SourceId>) -> String {
    let sources: Vec<_> = norisk_share::list_sources(game)
        .into_iter()
        .map(|source| {
            serde_json::json!({
                "id": source.id.key(),
                "screen": matches!(source.id, SourceId::Screen(_)),
                "title": source.title,
                "width": source.width,
                "height": source.height,
                "own": source.own,
                "primary": source.primary,
            })
        })
        .collect();
    serde_json::Value::Array(sources).to_string()
}

#[no_mangle]
pub extern "system" fn Java_gg_norisk_friends_calls_NativeCalls_listShareSources(mut env: JNIEnv, _: JClass, game: JString) -> jstring {
    let game = text(&mut env, &game).as_deref().and_then(SourceId::parse);
    java_string(&env, Some(sources_json(game)))
}

#[no_mangle]
pub extern "system" fn Java_gg_norisk_friends_calls_NativeCalls_gameShareWindow(env: JNIEnv, _: JClass) -> jstring {
    java_string(&env, norisk_share::game_window().map(SourceId::key))
}

#[no_mangle]
pub extern "system" fn Java_gg_norisk_friends_calls_NativeCalls_shareAvailability(env: JNIEnv, _: JClass) -> jstring {
    java_string(&env, Some(norisk_share::availability().key().to_owned()))
}

#[no_mangle]
pub extern "system" fn Java_gg_norisk_friends_calls_NativeCalls_shareThumbnail(mut env: JNIEnv, _: JClass, source: JString, buffer: JByteBuffer, max_width: jint, max_height: jint) -> jlong {
    let Some(id) = text(&mut env, &source).as_deref().and_then(SourceId::parse) else { return 0 };
    let (Ok(address), Ok(capacity)) = (env.get_direct_buffer_address(&buffer), env.get_direct_buffer_capacity(&buffer)) else { return 0 };
    let Some(thumb) = norisk_share::thumbnail(id, (max_width.max(1) as u32, max_height.max(1) as u32)) else { return 0 };
    if thumb.rgba.len() > capacity {
        return 0;
    }
    unsafe { std::ptr::copy_nonoverlapping(thumb.rgba.as_ptr(), address, thumb.rgba.len()) };
    ((thumb.width as jlong) << 32) | thumb.height as jlong
}

#[no_mangle]
pub extern "system" fn Java_gg_norisk_friends_calls_NativeCalls_startShare(mut env: JNIEnv, _: JClass, http_base: JString, room: JString, token: JString, source: JString, quality_index: jint) -> jboolean {
    let (Some(http_base), Some(room), Some(token), Some(source)) = (text(&mut env, &http_base), text(&mut env, &room), text(&mut env, &token), text(&mut env, &source)) else { return 0 };
    let (Some(source), Some(quality)) = (SourceId::parse(&source), quality(quality_index)) else { return 0 };
    replace_share(None);
    replace_share(Some(Share::start(&http_base, &room, &token, source, quality)));
    1
}

#[no_mangle]
pub extern "system" fn Java_gg_norisk_friends_calls_NativeCalls_setShareQuality(_: JNIEnv, _: JClass, quality_index: jint) {
    if let Some(quality) = quality(quality_index) {
        with_share(|share| share.set_quality(quality));
    }
}

#[no_mangle]
pub extern "system" fn Java_gg_norisk_friends_calls_NativeCalls_stopSending(_: JNIEnv, _: JClass) {
    replace_share(None);
}

#[no_mangle]
pub extern "system" fn Java_gg_norisk_friends_calls_NativeCalls_isSharing(_: JNIEnv, _: JClass) -> jboolean {
    with_share(Share::is_running).unwrap_or(false).into()
}

#[no_mangle]
pub extern "system" fn Java_gg_norisk_friends_calls_NativeCalls_shareFailure(env: JNIEnv, _: JClass) -> jstring {
    java_string(&env, with_share(Share::failure).flatten())
}
