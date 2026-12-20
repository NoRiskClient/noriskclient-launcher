pub mod runtime;
mod sending;
#[cfg(not(feature = "test-api"))]
mod share;
#[cfg(feature = "test-api")]
pub mod share;

use std::sync::{mpsc, Mutex, OnceLock};

use jni::objects::{JByteArray, JClass, JString};
use jni::sys::{jboolean, jbyteArray};
use jni::JNIEnv;
use tokio::sync::mpsc::UnboundedSender;

use runtime::{Command, Event, Input, Output};

const FRAME: u8 = 0;
const EVENT: u8 = 1;

struct Host {
    inputs: UnboundedSender<Input>,
    outputs: Mutex<mpsc::Receiver<Output>>,
}

struct GameLog(Mutex<mpsc::Sender<Output>>);

impl log::Log for GameLog {
    fn enabled(&self, metadata: &log::Metadata) -> bool {
        let target = metadata.target();
        let ours = ["norisk_voice", "nrc_voice", "norisk_share"].iter().any(|prefix| target.starts_with(prefix));
        ours && (metadata.level() <= log::Level::Warn || target.starts_with("norisk_share"))
    }

    fn log(&self, record: &log::Record) {
        if let (true, Ok(sender)) = (self.enabled(record.metadata()), self.0.lock()) {
            let _ = sender.send(Output::Event(Event::Log { message: record.args().to_string() }));
        }
    }

    fn flush(&self) {}
}

fn text(env: &mut JNIEnv, value: &JString) -> Option<String> {
    env.get_string(value).map(String::from).ok()
}

static HOST: OnceLock<Option<Host>> = OnceLock::new();

fn host() -> Option<&'static Host> {
    HOST.get_or_init(|| {
        let (sender, outputs) = mpsc::channel();
        if log::set_boxed_logger(Box::new(GameLog(Mutex::new(sender.clone())))).is_ok() {
            log::set_max_level(log::LevelFilter::Info);
        }
        let inputs = runtime::start(move |output| {
            let _ = sender.send(output);
        });
        inputs.ok().map(|inputs| Host { inputs, outputs: Mutex::new(outputs) })
    })
    .as_ref()
}

fn deliver(input: Input) -> bool {
    host().is_some_and(|host| host.inputs.send(input).is_ok())
}

fn tagged(output: Output) -> Vec<u8> {
    let (tag, body) = match output {
        Output::Frame(body) => (FRAME, body),
        Output::Event(event) => (EVENT, serde_json::to_vec(&event).unwrap_or_default()),
    };
    let mut out = Vec::with_capacity(body.len() + 1);
    out.push(tag);
    out.extend(body);
    out
}

#[no_mangle]
pub extern "system" fn Java_gg_norisk_friends_calls_NativeCalls_command(mut env: JNIEnv, _: JClass, json: JString) -> jboolean {
    let Some(json) = text(&mut env, &json) else { return 0 };
    let Ok(command) = serde_json::from_str::<Command>(&json) else { return 0 };
    deliver(Input::Command(command)).into()
}

#[no_mangle]
pub extern "system" fn Java_gg_norisk_friends_calls_NativeCalls_frame(env: JNIEnv, _: JClass, body: JByteArray) -> jboolean {
    env.convert_byte_array(body).is_ok_and(|body| deliver(Input::Frame(body))).into()
}

#[no_mangle]
pub extern "system" fn Java_gg_norisk_friends_calls_NativeCalls_next(env: JNIEnv, _: JClass) -> jbyteArray {
    let next = host().and_then(|host| host.outputs.lock().ok()?.recv().ok());
    next.and_then(|output| env.byte_array_from_slice(&tagged(output)).ok()).map_or(std::ptr::null_mut(), |array| array.into_raw())
}
