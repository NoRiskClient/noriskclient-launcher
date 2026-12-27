use std::sync::{Mutex, MutexGuard, PoisonError};

type Quit = Box<dyn FnOnce() + Send>;

pub static SANDBOXED_GAMES: QuitHold = QuitHold::new();

#[derive(Default)]
struct Held {
    games: usize,
    quit: Option<Quit>,
}

pub struct QuitHold(Mutex<Held>);

pub struct RunningGame(&'static QuitHold);

impl QuitHold {
    pub const fn new() -> Self {
        Self(Mutex::new(Held { games: 0, quit: None }))
    }

    pub fn game_started(&'static self) -> RunningGame {
        self.held().games += 1;
        RunningGame(self)
    }

    pub fn quit_after_games(&self, quit: impl FnOnce() + Send + 'static) -> bool {
        let mut held = self.held();
        if held.games == 0 {
            return false;
        }
        held.quit = Some(Box::new(quit));
        true
    }

    pub fn is_quitting(&self) -> bool {
        self.held().quit.is_some()
    }

    pub fn stay_open(&self) {
        self.held().quit = None;
    }

    fn held(&self) -> MutexGuard<'_, Held> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Drop for RunningGame {
    fn drop(&mut self) {
        let quit = {
            let mut held = self.0.held();
            held.games -= 1;
            if held.games == 0 { held.quit.take() } else { None }
        };
        if let Some(quit) = quit {
            quit();
        }
    }
}
