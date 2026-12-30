//! One optional X11 hotkey, with a passive grab and direct XI2 key timing.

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
use x11rb::protocol::xinput::{ConnectionExt as _, EventMask as XiEventMask, XIEventMask};
use x11rb::protocol::xproto::{ConnectionExt as _, GrabMode, ModMask};

use crate::voice::HotkeyBinding;
use crate::voice_capture::ReleaseLatch;

use super::AssistantWindow;

const MICROPHONE_HOLD: Duration = Duration::from_millis(300);

/// Carries the physical release across the UI queue and microphone setup.
/// A release before capture exists is applied when its latch is attached.
#[derive(Default)]
pub(super) struct HotkeyPress {
    state: Mutex<PressState>,
}

/// The token visible only while the hotkey invokes the shared voice control.
pub(super) type HotkeyOrigin = Arc<Mutex<Option<Arc<HotkeyPress>>>>;

#[derive(Default)]
struct PressState {
    released: bool,
    latch: Option<ReleaseLatch>,
}

impl HotkeyPress {
    pub(super) fn is_released(&self) -> bool {
        self.state.lock().unwrap().released
    }

    pub(super) fn attach_latch(&self, latch: ReleaseLatch) {
        let mut state = self.state.lock().unwrap();
        if state.released {
            latch.release();
        } else {
            state.latch = Some(latch);
        }
    }

    fn release(&self) {
        let mut state = self.state.lock().unwrap();
        state.released = true;
        if let Some(latch) = state.latch.take() {
            latch.release();
        }
    }
}

/// Keep a short show/hide tap separate from a deliberate push-to-talk hold.
#[derive(Default)]
struct HoldState {
    pressed_at: Option<Instant>,
    voice_started: bool,
    window_ready: Arc<AtomicBool>,
    hide_on_tap: Arc<AtomicBool>,
    press: Option<Arc<HotkeyPress>>,
}

impl HoldState {
    fn press(&mut self, now: Instant) -> Option<(Arc<AtomicBool>, Arc<AtomicBool>)> {
        if self.pressed_at.is_some() {
            return None;
        }
        self.pressed_at = Some(now);
        self.window_ready = Arc::new(AtomicBool::new(false));
        self.hide_on_tap = Arc::new(AtomicBool::new(false));
        self.press = Some(Arc::new(HotkeyPress::default()));
        Some((self.window_ready.clone(), self.hide_on_tap.clone()))
    }

    fn begin_voice(&mut self, now: Instant) -> Option<Arc<HotkeyPress>> {
        if self.voice_started
            || !self.window_ready.load(Ordering::Acquire)
            || !self
                .pressed_at
                .is_some_and(|pressed_at| now.duration_since(pressed_at) >= MICROPHONE_HOLD)
        {
            return None;
        }
        self.voice_started = true;
        self.press.clone()
    }

    fn release(&mut self) -> Option<(bool, Arc<AtomicBool>)> {
        self.pressed_at?;
        let voice_started = self.voice_started;
        self.pressed_at = None;
        self.voice_started = false;
        self.press.take()?.release();
        Some((voice_started, self.hide_on_tap.clone()))
    }
}

const MICROPHONE_HOLD: Duration = Duration::from_millis(300);

/// Keep a short show/hide tap separate from a deliberate push-to-talk hold.
#[derive(Default)]
struct HoldState {
    pressed_at: Option<Instant>,
    voice_started: bool,
    window_ready: Arc<AtomicBool>,
    hide_on_tap: Arc<AtomicBool>,
}

impl HoldState {
    fn press(&mut self, now: Instant) -> Option<(Arc<AtomicBool>, Arc<AtomicBool>)> {
        if self.pressed_at.is_some() {
            return None;
        }
        self.pressed_at = Some(now);
        self.window_ready = Arc::new(AtomicBool::new(false));
        self.hide_on_tap = Arc::new(AtomicBool::new(false));
        Some((self.window_ready.clone(), self.hide_on_tap.clone()))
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

    fn release(&mut self) -> Option<(bool, Arc<AtomicBool>)> {
        self.pressed_at?;
        let voice_started = self.voice_started;
        self.pressed_at = None;
        self.voice_started = false;
        Some((voice_started, self.hide_on_tap.clone()))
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
    origin: HotkeyOrigin,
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
    // XI2 delivers the original key-down to the root even when a passive core
    // grab only delivers later auto-repeat presses for some physical keys.
    conn.xinput_xi_query_version(2, 0)?.reply()?;
    conn.xinput_xi_select_events(
        root,
        &[XiEventMask {
            deviceid: 0, // XIAllDevices includes physical keyboards.
            mask: vec![XIEventMask::KEY_PRESS | XIEventMask::KEY_RELEASE],
        }],
    )?
    .check()?;
    conn.flush()?;
    let stop = Arc::new(AtomicBool::new(false));
    let thread_stop = stop.clone();
    let worker = thread::Builder::new()
        .name("voice-x11-hotkey".into())
        .spawn(move || {
            let mut hold = HoldState::default();
            while !thread_stop.load(Ordering::Acquire) {
                match conn.poll_for_event() {
                    Ok(Some(Event::XinputKeyPress(event)))
                        if event.detail == u32::from(binding.keycode)
                            && masks
                                .iter()
                                .any(|mask| u32::from(*mask) == event.mods.effective) =>
                    {
                        let Some((window_ready, hide_on_tap)) = hold.press(Instant::now()) else {
                            continue;
                        };
                        tracing::debug!(key_time = event.time, "Voice hotkey key press received");
                        let started = Instant::now();
                        let key_time = event.time;
                        let _ = window.upgrade_in_event_loop(move |ui| {
                            let was_visible = ui.window().is_visible();
                            let was_focused = was_visible
                                && super::x11_sticky::window_id(ui.window())
                                    .and_then(super::x11_sticky::is_active)
                                    .unwrap_or(false);
                            hide_on_tap.store(was_focused, Ordering::Release);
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
                            } else if !was_focused
                                && let Ok(id) = super::x11_sticky::window_id(ui.window())
                            {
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
                    Ok(Some(Event::XinputKeyRelease(event)))
                        if event.detail == u32::from(binding.keycode) =>
                    {
                        tracing::debug!(key_time = event.time, "Voice hotkey key release received");
                        // XI2 reports physical release separately from repeated key-downs.
                        // A live keymap query could see the next rapid tap and lose this release.
                        let Some((voice_started, hide_on_tap)) = hold.release() else {
                            continue;
                        };
                        if voice_started {
                            let _ = window.upgrade_in_event_loop(|ui| ui.invoke_voice_release());
                        } else {
                            let _ = window.upgrade_in_event_loop(move |ui| {
                                if hide_on_tap.load(Ordering::Acquire)
                                    && let Err(error) = ui.window().hide()
                                {
                                    eprintln!("Could not hide desktop window: {error}");
                                }
                            });
                        }
                    }
                    Ok(Some(_)) => {}
                    Ok(None) => thread::sleep(Duration::from_millis(10)),
                    Err(error) => {
                        eprintln!("Voice hotkey event stream failed: {error}");
                        break;
                    }
                }
                if let Some(press) = hold.begin_voice(Instant::now()) {
                    let origin = origin.clone();
                    let _ = window.upgrade_in_event_loop(move |ui| {
                        // The physical key may have been released while this callback waited.
                        if press.is_released() || !ui.window().is_visible() {
                            return;
                        }
                        *origin.lock().unwrap() = Some(press.clone());
                        ui.invoke_voice_press();
                        origin.lock().unwrap().take();
                    });
                }
            }
            // Reconfiguration or an X11 error must not leave an owned capture
            // waiting forever for a key release this worker can no longer see.
            if let Some((true, _)) = hold.release() {
                let _ = window.upgrade_in_event_loop(|ui| ui.invoke_voice_release());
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
        let (ready, hide_on_tap) = hold.press(start).unwrap();
        ready.store(true, super::Ordering::Release);
        assert!(hold.press(start + Duration::from_millis(10)).is_none());
        assert!(
            hold.begin_voice(start + MICROPHONE_HOLD - Duration::from_millis(1))
                .is_none()
        );
        let (voice_started, hide) = hold.release().unwrap();
        assert!(!voice_started);
        assert!(!hide.load(super::Ordering::Acquire));
        assert!(!hide_on_tap.load(super::Ordering::Acquire));
        assert!(hold.begin_voice(start + MICROPHONE_HOLD).is_none());
    }

    #[test]
    fn focused_quick_tap_requests_hide() {
        let mut hold = HoldState::default();
        let start = Instant::now();
        let (_, hide_on_tap) = hold.press(start).unwrap();
        hide_on_tap.store(true, super::Ordering::Release);
        let (voice_started, hide) = hold.release().unwrap();
        assert!(!voice_started);
        assert!(hide.load(super::Ordering::Acquire));
        let (ready, next_hide) = hold.press(start + Duration::from_millis(50)).unwrap();
        ready.store(true, super::Ordering::Release);
        assert!(!next_hide.load(super::Ordering::Acquire));
        assert!(!hold.release().unwrap().0);
    }

    #[test]
    fn long_press_starts_and_releases_one_voice_capture() {
        let start = Instant::now();
        let mut hold = HoldState::default();
        let (ready, hide_on_tap) = hold.press(start).unwrap();
        hide_on_tap.store(true, super::Ordering::Release);
        assert!(hold.begin_voice(start + MICROPHONE_HOLD).is_none());
        ready.store(true, super::Ordering::Release);
        assert!(hold.begin_voice(start + MICROPHONE_HOLD).is_some());
        assert!(
            hold.begin_voice(start + MICROPHONE_HOLD + Duration::from_secs(1))
                .is_none()
        );
        assert!(hold.release().unwrap().0);
        assert!(hold.release().is_none());
    }

    #[test]
    fn release_invalidates_a_queued_voice_start() {
        let start = Instant::now();
        let mut hold = HoldState::default();
        let (ready, _) = hold.press(start).unwrap();
        ready.store(true, super::Ordering::Release);
        let queued = hold.begin_voice(start + MICROPHONE_HOLD).unwrap();
        assert!(!queued.is_released());
        hold.release();
        assert!(queued.is_released());
    }
}
