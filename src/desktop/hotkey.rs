//! One optional X11 passive grab, with physical key release and owner-scoped cleanup.

use std::error::Error;
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use slint::ComponentHandle;
use x11rb::connection::Connection;
use x11rb::protocol::Event;
use x11rb::protocol::xproto::{ConnectionExt as _, GrabMode, ModMask};

use crate::voice::HotkeyBinding;

use super::AssistantWindow;
use crate::voice_capture::ReleaseLatch;

const MICROPHONE_HOLD: Duration = Duration::from_millis(300);

/// Keep a short summon tap separate from a deliberate push-to-talk hold.
#[derive(Default)]
struct HoldState {
    pressed_at: Option<Instant>,
    voice_started: bool,
    window_ready: Arc<AtomicBool>,
}

impl HoldState {
    fn press(&mut self, now: Instant) -> Option<Arc<AtomicBool>> {
        if self.pressed_at.is_some() {
            return None;
        }
        self.pressed_at = Some(now);
        self.window_ready = Arc::new(AtomicBool::new(false));
        Some(self.window_ready.clone())
    }

    fn begin_voice(&mut self, now: Instant) -> bool {
        if self.voice_started
            || !self.window_ready.load(Ordering::Acquire)
            || !self
                .pressed_at
                .is_some_and(|pressed_at| now.duration_since(pressed_at) >= MICROPHONE_HOLD)
        {
            return false;
        }
        self.voice_started = true;
        true
    }

    fn release(&mut self) -> bool {
        let voice_started = self.voice_started;
        self.pressed_at = None;
        self.voice_started = false;
        voice_started
    }
}

pub(super) struct HotkeyGuard {
    stop: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
}

impl Drop for HotkeyGuard {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

pub(super) fn start(
    binding: HotkeyBinding,
    window: slint::Weak<AssistantWindow>,
    origin: Arc<AtomicBool>,
    release_latch: Arc<Mutex<Option<ReleaseLatch>>>,
) -> Result<HotkeyGuard, Box<dyn Error + Send + Sync>> {
    if std::env::var("XDG_SESSION_TYPE").as_deref() != Ok("x11") {
        return Err("Voice hotkey requires an X11 session".into());
    }
    let (conn, screen) = x11rb::connect(None)?;
    let root = conn.setup().roots[screen].root;
    let masks = [
        binding.modifiers,
        binding.modifiers | u16::from(ModMask::LOCK),
        binding.modifiers | u16::from(ModMask::M2),
        binding.modifiers | u16::from(ModMask::LOCK) | u16::from(ModMask::M2),
    ];
    for mask in masks {
        conn.grab_key(
            false,
            root,
            ModMask::from(mask),
            binding.keycode,
            GrabMode::ASYNC,
            GrabMode::ASYNC,
        )?
        .check()?;
    }
    conn.flush()?;
    let stop = Arc::new(AtomicBool::new(false));
    let thread_stop = stop.clone();
    let worker = thread::Builder::new()
        .name("voice-x11-hotkey".into())
        .spawn(move || {
            let mut hold = HoldState::default();
            while !thread_stop.load(Ordering::Acquire) {
                match conn.poll_for_event() {
                    Ok(Some(Event::KeyPress(event))) if event.detail == binding.keycode => {
                        let Some(window_ready) = hold.press(Instant::now()) else {
                            continue;
                        };
                        let started = Instant::now();
                        let key_time = event.time;
                        let _ = window.upgrade_in_event_loop(move |ui| {
                            let was_visible = ui.window().is_visible();
                            if !was_visible {
                                if let Err(error) = ui.window().show() {
                                    eprintln!("Could not show voice window: {error}");
                                    return;
                                }
                                // X11 cannot reliably activate an unmapped window.
                                let shown_window = ui.as_weak();
                                slint::Timer::single_shot(Duration::from_millis(100), move || {
                                    if let Some(ui) = shown_window.upgrade()
                                        && let Ok(id) = super::x11_sticky::window_id(ui.window())
                                    {
                                        let _ = super::x11_sticky::activate_at(id, key_time);
                                    }
                                });
                            } else if let Ok(id) = super::x11_sticky::window_id(ui.window()) {
                                let _ = super::x11_sticky::activate_at(id, key_time);
                            }
                            ui.invoke_focus_input();
                            window_ready.store(true, Ordering::Release);
                            if matches!(
                                ui.get_voice_state().as_str(),
                                "transcribing"
                                    | "thinking"
                                    | "approval"
                                    | "synthesizing"
                                    | "speaking"
                                    | "settling"
                            ) {
                                ui.invoke_voice_cancel();
                            }
                            tracing::debug!(
                                elapsed_ms = started.elapsed().as_millis(),
                                "Voice hotkey press handled"
                            );
                        });
                    }
                    Ok(Some(Event::KeyRelease(event))) if event.detail == binding.keycode => {
                        let held = conn
                            .query_keymap()
                            .ok()
                            .and_then(|cookie| cookie.reply().ok())
                            .map(|reply| {
                                reply.keys[usize::from(binding.keycode / 8)]
                                    & (1 << (binding.keycode % 8))
                                    != 0
                            })
                            .unwrap_or(false);
                        if held || hold.pressed_at.is_none() {
                            continue;
                        }
                        if hold.release() {
                            let _ = window.upgrade_in_event_loop(|ui| ui.invoke_voice_release());
                        }
                    }
                    Ok(Some(_)) => {}
                    Ok(None) => thread::sleep(Duration::from_millis(10)),
                    Err(error) => {
                        eprintln!("Voice hotkey event stream failed: {error}");
                        break;
                    }
                }
                if hold.begin_voice(Instant::now()) {
                    let _ = window.upgrade_in_event_loop(|ui| ui.invoke_voice_press());
                }
            }
            for mask in masks {
                let _ = conn.ungrab_key(binding.keycode, root, ModMask::from(mask));
            }
            let _ = conn.flush();
        })?;
    Ok(HotkeyGuard {
        stop,
        worker: Some(worker),
    })
}

#[cfg(test)]
mod tests {
    use super::{HoldState, MICROPHONE_HOLD};
    use std::time::{Duration, Instant};

    #[test]
    fn quick_tap_summons_without_starting_microphone() {
        let start = Instant::now();
        let mut hold = HoldState::default();
        let ready = hold.press(start).unwrap();
        ready.store(true, super::Ordering::Release);
        assert!(hold.press(start + Duration::from_millis(10)).is_none());
        assert!(!hold.begin_voice(start + MICROPHONE_HOLD - Duration::from_millis(1)));
        assert!(!hold.release());
        assert!(!hold.begin_voice(start + MICROPHONE_HOLD));
    }

    #[test]
    fn long_press_starts_and_releases_one_voice_capture() {
        let start = Instant::now();
        let mut hold = HoldState::default();
        let ready = hold.press(start).unwrap();
        assert!(!hold.begin_voice(start + MICROPHONE_HOLD));
        ready.store(true, super::Ordering::Release);
        assert!(hold.begin_voice(start + MICROPHONE_HOLD));
        assert!(!hold.begin_voice(start + MICROPHONE_HOLD + Duration::from_secs(1)));
        assert!(hold.release());
        assert!(!hold.release());
    }
}
