//! Music goes on when the window is closed. The window is then only hidden: starting
//! Marquee again shows it, and Marquee ends by itself some time after the music stopped.
use crate::AppState;
use marquee_core::model::SessionState;
use marquee_core::Core;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;
use tauri::{AppHandle, Manager};

/// Long enough to pause for a call and go on with the headset's button.
const LINGER: Duration = Duration::from_secs(10 * 60);

/// Counts the starts and stops; an odd number means music is playing.
#[derive(Default)]
pub struct Background(AtomicU64);

impl Background {
    pub fn playing(&self) -> bool {
        self.0.load(Ordering::SeqCst) % 2 == 1
    }

    /// The count after this change, or nothing if it was so already.
    fn change(&self, playing: bool) -> Option<u64> {
        self.0
            .fetch_update(Ordering::SeqCst, Ordering::SeqCst, |count| {
                ((count % 2 == 1) != playing).then_some(count + 1)
            })
            .ok()
            .map(|before| before + 1)
    }

    pub fn set(&self, playing: bool, app: &AppHandle) {
        let Some(stopped) = self.change(playing).filter(|_| !playing) else {
            return;
        };
        let app = app.clone();
        std::thread::spawn(move || {
            std::thread::sleep(linger());
            let Some(state) = app.try_state::<AppState>() else {
                return;
            };
            let hidden = app
                .get_webview_window("main")
                .is_some_and(|window| !window.is_visible().unwrap_or(true));
            let unchanged = state.background.0.load(Ordering::SeqCst) == stopped;
            if hidden && unchanged && !game_running(&state.core) {
                app.exit(0);
            }
        });
    }
}

fn linger() -> Duration {
    std::env::var("MARQUEE_LINGER_SECONDS")
        .ok()
        .and_then(|seconds| seconds.parse().ok())
        .map_or(LINGER, Duration::from_secs)
}

pub fn game_running(core: &Core) -> bool {
    core.snapshot().is_ok_and(|snapshot| {
        snapshot
            .sessions
            .iter()
            .any(|session| session.state == SessionState::Running)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_real_changes_count() {
        let music = Background::default();
        assert_eq!(music.change(false), None);
        assert_eq!(music.change(true), Some(1));
        assert!(music.playing());
        assert_eq!(music.change(true), None);
        assert_eq!(music.change(false), Some(2));
        assert!(!music.playing());
    }
}
