use std::error::Error;
use std::thread;
use std::time::Duration;

use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use slint::Window;
use x11rb::connection::Connection;
use x11rb::protocol::xproto::{AtomEnum, ClientMessageEvent, ConnectionExt as _, EventMask};

type Result<T> = std::result::Result<T, Box<dyn Error + Send + Sync>>;

pub(super) fn window_id(window: &Window) -> Result<u32> {
    if std::env::var("XDG_SESSION_TYPE").as_deref() != Ok("x11") {
        return Err("Sticky requires an X11 session".into());
    }
    let handle = window.window_handle();
    match handle.window_handle()?.as_raw() {
        RawWindowHandle::Xlib(xlib) => Ok(u32::try_from(xlib.window)?),
        RawWindowHandle::Xcb(xcb) => Ok(xcb.window.get()),
        _ => Err("Sticky requires a native X11 window".into()),
    }
}

fn atom(conn: &impl Connection, name: &[u8]) -> Result<u32> {
    Ok(conn.intern_atom(false, name)?.reply()?.atom)
}

fn state(conn: &impl Connection, window: u32, property: u32, sticky: u32) -> Result<bool> {
    let reply = conn
        .get_property(false, window, property, AtomEnum::ATOM, 0, 1024)?
        .reply()?;
    Ok(reply
        .value32()
        .ok_or("Invalid X11 window state")?
        .any(|value| value == sticky))
}

pub(super) fn set(window: u32, enabled: bool) -> Result<()> {
    let (conn, screen) = x11rb::connect(None)?;
    let root = conn.setup().roots[screen].root;
    let state_atom = atom(&conn, b"_NET_WM_STATE")?;
    let sticky_atom = atom(&conn, b"_NET_WM_STATE_STICKY")?;
    let desktop_atom = atom(&conn, b"_NET_WM_DESKTOP")?;
    let current_atom = atom(&conn, b"_NET_CURRENT_DESKTOP")?;
    let desktop = if enabled {
        u32::MAX
    } else {
        conn.get_property(false, root, current_atom, AtomEnum::CARDINAL, 0, 1)?
            .reply()?
            .value32()
            .and_then(|mut values| values.next())
            .ok_or("Cannot determine current X11 workspace")?
    };
    let mask = EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY;
    conn.send_event(
        false,
        root,
        mask,
        ClientMessageEvent::new(
            32,
            window,
            state_atom,
            [u32::from(enabled), sticky_atom, 0, 1, 0],
        ),
    )?
    .check()?;
    conn.send_event(
        false,
        root,
        mask,
        ClientMessageEvent::new(32, window, desktop_atom, [desktop, 1, 0, 0, 0]),
    )?
    .check()?;
    conn.flush()?;

    for _ in 0..20 {
        let actual_state = state(&conn, window, state_atom, sticky_atom)?;
        if actual_state == enabled {
            return Ok(());
        }
        thread::sleep(Duration::from_millis(25));
    }
    Err("Window manager did not confirm the Sticky change".into())
}

pub(super) fn activate(window: u32) -> Result<()> {
    activate_at(window, 0)
}

/// Read focus before a hotkey raises the window, so a focused tap can hide it.
pub(super) fn is_active(window: u32) -> Result<bool> {
    let (conn, screen) = x11rb::connect(None)?;
    let root = conn.setup().roots[screen].root;
    let active = atom(&conn, b"_NET_ACTIVE_WINDOW")?;
    let focused = conn
        .get_property(false, root, active, AtomEnum::WINDOW, 0, 1)?
        .reply()?
        .value32()
        .and_then(|mut windows| windows.next());
    Ok(focused == Some(window))
}

/// A hotkey supplies its key-down time so the window manager recognizes the
/// raise request as a direct user action, even when another app has focus.
pub(super) fn activate_at(window: u32, key_time: u32) -> Result<()> {
    let (conn, screen) = x11rb::connect(None)?;
    let root = conn.setup().roots[screen].root;
    let active = atom(&conn, b"_NET_ACTIVE_WINDOW")?;
    conn.send_event(
        false,
        root,
        EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY,
        ClientMessageEvent::new(32, window, active, [1_u32, key_time, 0, 0, 0]),
    )?
    .check()?;
    conn.flush()?;
    Ok(())
}
