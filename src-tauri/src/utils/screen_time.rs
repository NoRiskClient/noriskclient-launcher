use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use serde_json::json;
use tauri::AppHandle;

use crate::commands::analytics_command::track_with_frontend_identity;

const LOOK_EVERY: Duration = Duration::from_secs(1);
const REPORT_EVERY: Duration = Duration::from_secs(300);
pub const LONGEST_STEP: Duration = Duration::from_secs(5);
pub const MOST_KEPT: Duration = Duration::from_secs(900);
const EXIT_PATIENCE: Duration = Duration::from_millis(1500);
pub const LOADING_TAB: &str = "loading";
pub const UNKNOWN_TAB: &str = "unknown";
pub const LONGEST_TAB_NAME: usize = 40;
pub const MOST_TABS: usize = 32;

static RUNNING: AtomicBool = AtomicBool::new(false);
static WATCH: LazyLock<Mutex<Watch>> = LazyLock::new(Mutex::default);

fn watch() -> MutexGuard<'static, Watch> {
    WATCH.lock().unwrap_or_else(PoisonError::into_inner)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Presence {
    pub visible: bool,
    pub focused: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tally {
    pub visible: Duration,
    pub focused: Duration,
}

impl Tally {
    pub fn add(&mut self, step: Duration, presence: Presence) {
        if !presence.visible {
            return;
        }
        let step = step.min(LONGEST_STEP);
        self.visible += step;
        if presence.focused {
            self.focused += step;
        }
    }

    pub fn take_whole_seconds(&mut self) -> Tally {
        let whole = Tally {
            visible: Duration::from_secs(self.visible.as_secs()),
            focused: Duration::from_secs(self.focused.as_secs()),
        };
        self.visible -= whole.visible;
        self.focused -= whole.focused;
        whole
    }

    pub fn put_back(&mut self, unsent: Tally) {
        self.visible = (self.visible + unsent.visible).min(MOST_KEPT);
        self.focused = (self.focused + unsent.focused).min(self.visible);
    }
}

#[derive(Debug, Default)]
pub struct Watch {
    pub tab: Option<String>,
    pub tabs: HashMap<String, Tally>,
}

impl Watch {
    pub fn add(&mut self, step: Duration, presence: Presence) {
        let tab = self.tab.as_deref().unwrap_or(LOADING_TAB).to_string();
        if let Some(tally) = self.tally_of(tab) {
            tally.add(step, presence);
        }
    }

    pub fn take_whole_seconds(&mut self) -> Vec<(String, Tally)> {
        self.tabs
            .iter_mut()
            .map(|(tab, tally)| (tab.clone(), tally.take_whole_seconds()))
            .filter(|(_, time)| !time.visible.is_zero())
            .collect()
    }

    pub fn put_back(&mut self, tab: String, unsent: Tally) {
        if let Some(tally) = self.tally_of(tab) {
            tally.put_back(unsent);
        }
    }

    fn tally_of(&mut self, tab: String) -> Option<&mut Tally> {
        if !self.tabs.contains_key(&tab) && self.tabs.len() >= MOST_TABS {
            return None;
        }
        Some(self.tabs.entry(tab).or_default())
    }
}

pub fn tab_name(raw: &str) -> String {
    let name: String = raw
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
        .take(LONGEST_TAB_NAME)
        .collect::<String>()
        .to_ascii_lowercase();
    if name.is_empty() {
        UNKNOWN_TAB.to_string()
    } else {
        name
    }
}

pub fn set_tab(tab: &str) {
    watch().tab = Some(tab_name(tab));
}

pub fn spawn(app: AppHandle) {
    if RUNNING.swap(true, Ordering::SeqCst) {
        return;
    }

    tauri::async_runtime::spawn(async move {
        let mut last_look = Instant::now();
        let mut last_report = Instant::now();
        let mut was_visible = false;

        loop {
            tokio::time::sleep(LOOK_EVERY).await;

            let now = Instant::now();
            let here = presence(&app);
            watch().add(now - last_look, here);
            last_look = now;

            let put_away = was_visible && !here.visible;
            was_visible = here.visible;
            if put_away || now - last_report >= REPORT_EVERY {
                last_report = now;
                report().await;
            }
        }
    });
}

pub fn report_before_exit() {
    let (done, finished) = std::sync::mpsc::channel();
    let spawned = std::thread::Builder::new()
        .name("nrc-screen-time-exit".into())
        .spawn(move || {
            let Ok(runtime) = tokio::runtime::Builder::new_current_thread().enable_all().build() else {
                return;
            };
            runtime.block_on(async {
                let _ = tokio::time::timeout(EXIT_PATIENCE, report()).await;
                let _ = done.send(());
            });
        });
    if spawned.is_ok() && finished.recv_timeout(EXIT_PATIENCE * 2).is_err() {
        log::warn!("[Analytics] Screen time report did not finish before exit");
    }
}

async fn report() {
    let tabs = watch().take_whole_seconds();

    for (tab, time) in tabs {
        let (visible, focused) = (time.visible.as_secs(), time.focused.as_secs());
        let sent = track_with_frontend_identity(
            "launcher_screen_time",
            json!({ "tab": tab, "visible_seconds": visible, "focused_seconds": focused }),
        )
        .await;

        match sent {
            Ok(true) => log::debug!(
                "[Analytics] Screen time: tab={tab} visible={visible}s focused={focused}s"
            ),
            Ok(false) => log::debug!(
                "[Analytics] Screen time dropped, analytics are off: tab={tab} visible={visible}s"
            ),
            Err(e) => {
                log::debug!("[Analytics] Screen time kept for the next try: tab={tab}: {e}");
                watch().put_back(tab, time);
            }
        }
    }
}

fn presence(app: &AppHandle) -> Presence {
    #[cfg(desktop)]
    let window = crate::utils::main_window::window(app);
    #[cfg(mobile)]
    let window = tauri::Manager::get_window(app, "main");
    let Some(window) = window else {
        return Presence {
            visible: false,
            focused: false,
        };
    };
    let visible =
        window.is_visible().unwrap_or(false) && !window.is_minimized().unwrap_or(false);
    Presence {
        visible,
        focused: visible && window.is_focused().unwrap_or(false),
    }
}
