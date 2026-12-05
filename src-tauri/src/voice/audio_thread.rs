use norisk_voice::audio::{AudioError, AudioIo, AudioStarted, CaptureSink, FailureHook, PlaybackSource};
use norisk_voice::desktop::DesktopAudio;
use std::sync::mpsc::{channel, Sender};
use std::sync::Mutex;
use tokio::sync::oneshot;

enum AudioCommand {
    Start(StreamRequest, oneshot::Sender<Result<AudioStarted, AudioError>>),
    Stop,
}

pub struct StreamRequest {
    pub input: Option<String>,
    pub output: Option<String>,
    pub capture: CaptureSink,
    pub playback: PlaybackSource,
    pub on_failure: FailureHook,
}

#[derive(Default)]
pub struct AudioThread(Mutex<Option<Sender<AudioCommand>>>);

impl AudioThread {
    fn send(&self, command: AudioCommand) -> bool {
        let mut sender = self.0.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if sender.is_none() {
            *sender = spawn();
        }
        sender.as_ref().is_some_and(|tx| tx.send(command).is_ok())
    }

    pub async fn start(&self, request: StreamRequest) -> Result<AudioStarted, AudioError> {
        let (done, result) = oneshot::channel();
        if !self.send(AudioCommand::Start(request, done)) {
            return Err(AudioError("audio thread unavailable".into()));
        }
        result.await.unwrap_or_else(|_| Err(AudioError("audio thread stopped".into())))
    }

    pub fn stop(&self) {
        let sender = self.0.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some(tx) = sender.as_ref() {
            let _ = tx.send(AudioCommand::Stop);
        }
    }
}

fn spawn() -> Option<Sender<AudioCommand>> {
    let (tx, rx) = channel();
    let spawned = std::thread::Builder::new().name("nrc-voice-audio".into()).spawn(move || {
        let mut audio = DesktopAudio::default();
        for command in rx {
            match command {
                AudioCommand::Start(request, done) => {
                    audio.input = request.input;
                    audio.output = request.output;
                    audio.on_failure = Some(request.on_failure);
                    let _ = done.send(audio.start(request.capture, request.playback));
                }
                AudioCommand::Stop => audio.stop(),
            }
        }
        audio.stop();
    });
    match spawned {
        Ok(_) => Some(tx),
        Err(e) => {
            log::warn!("[Voice] Could not start the audio thread: {e}");
            None
        }
    }
}
