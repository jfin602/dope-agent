//! Narrow, on-demand X11 window capture. Frames never cross the IPC or storage boundary.
//!
//! X11 metadata is used to reject accidental target changes; it is not an
//! authentication mechanism or a reliable way to detect sensitive content.
use std::io;
use std::time::Instant;

use x11rb::connection::Connection;
use x11rb::protocol::xproto::{
    AtomEnum, ConnectionExt as _, ImageFormat, ImageOrder, MapState, VisualClass,
};
use x11rb::x11_utils::TryParse;

pub(crate) const MAX_WIDTH: u16 = 1024;
pub(crate) const MAX_HEIGHT: u16 = 768;
pub(crate) const MAX_FRAME_BYTES: usize = 4 * 1024 * 1024;
const MAX_CAPTURE_TIME: std::time::Duration = std::time::Duration::from_secs(5);

/// Metadata bound at grant time and compared on both sides of image retrieval.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct WindowIdentity {
    pub(crate) id: u32,
    pub(crate) root: u32,
    pub(crate) parent: u32,
    pub(crate) instance: String,
    pub(crate) class: String,
    pub(crate) pid: u32,
    pub(crate) x: i16,
    pub(crate) y: i16,
    pub(crate) width: u16,
    pub(crate) height: u16,
    pub(crate) depth: u8,
    pub(crate) visual: u32,
}

/// Raw X11 pixels are held only in one bounded daemon-owned frame slot.
#[derive(Debug)]
pub(crate) struct Frame {
    pub(crate) identity: WindowIdentity,
    pub(crate) bytes: Vec<u8>,
    pub(crate) captured_at: Instant,
    pub(crate) epoch: u64,
}

/// A fake source can exercise the permission and stale-result boundary without a display.
pub(crate) trait ScreenSource: Send + Sync {
    fn identify(&self, id: u32, excluded: &[String]) -> io::Result<WindowIdentity>;
    fn capture(&self, baseline: &WindowIdentity, excluded: &[String]) -> io::Result<Frame>;
}

pub(crate) struct X11Source;

fn rejected(reason: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::PermissionDenied, reason)
}

fn x11_error(error: impl std::fmt::Display) -> io::Error {
    io::Error::other(format!("X11 capture unavailable: {error}"))
}

fn atom(conn: &impl Connection, name: &[u8]) -> io::Result<u32> {
    Ok(conn
        .intern_atom(false, name)
        .map_err(x11_error)?
        .reply()
        .map_err(x11_error)?
        .atom)
}

fn property(conn: &impl Connection, id: u32, name: &[u8], kind: AtomEnum) -> io::Result<Vec<u8>> {
    let reply = conn
        .get_property(false, id, atom(conn, name)?, kind, 0, 64)
        .map_err(x11_error)?
        .reply()
        .map_err(x11_error)?;
    if reply.bytes_after != 0 || reply.value.is_empty() {
        return Err(rejected(
            "Window identity property is unavailable or ambiguous",
        ));
    }
    Ok(reply.value)
}

fn identify_on(
    conn: &impl Connection,
    root: u32,
    id: u32,
    excluded: &[String],
) -> io::Result<WindowIdentity> {
    if id == 0 || id == root {
        return Err(rejected("A single non-root window must be selected"));
    }
    let tree = conn
        .query_tree(id)
        .map_err(x11_error)?
        .reply()
        .map_err(x11_error)?;
    // A child could be another application's pixels. Reject it when its identity
    // cannot be proven under this deliberately narrow adapter.
    if tree.root != root || tree.parent != root || !tree.children.is_empty() {
        return Err(rejected(
            "Window hierarchy is not an unambiguous top-level target",
        ));
    }
    let attrs = conn
        .get_window_attributes(id)
        .map_err(x11_error)?
        .reply()
        .map_err(x11_error)?;
    let geometry = conn
        .get_geometry(id)
        .map_err(x11_error)?
        .reply()
        .map_err(x11_error)?;
    // The PNG encoder understands only the canonical 32-bpp little-endian
    // TrueColor layout. Never interpret another visual as BGR pixels.
    let setup = conn.setup();
    let format_ok = setup
        .pixmap_formats
        .iter()
        .any(|format| format.depth == geometry.depth && format.bits_per_pixel == 32);
    let visual_ok = setup
        .roots
        .iter()
        .flat_map(|screen| &screen.allowed_depths)
        .flat_map(|depth| &depth.visuals)
        .any(|visual| {
            visual.visual_id == attrs.visual
                && visual.class == VisualClass::TRUE_COLOR
                && visual.red_mask == 0x00ff0000
                && visual.green_mask == 0x0000ff00
                && visual.blue_mask == 0x000000ff
        });
    if attrs.map_state != MapState::VIEWABLE
        || geometry.root != root
        || geometry.width == 0
        || geometry.height == 0
        || geometry.width > MAX_WIDTH
        || geometry.height > MAX_HEIGHT
        || geometry.depth != 24
        || !format_ok
        || !visual_ok
    {
        return Err(rejected(
            "Window is hidden, unsupported, or exceeds capture limits",
        ));
    }
    let class_bytes = property(conn, id, b"WM_CLASS", AtomEnum::STRING)?;
    let mut fields = class_bytes
        .split(|byte| *byte == 0)
        .filter(|part| !part.is_empty());
    let instance = fields
        .next()
        .ok_or_else(|| rejected("Window class is missing"))?;
    let class = fields
        .next()
        .ok_or_else(|| rejected("Window class is missing"))?;
    if fields.next().is_some() {
        return Err(rejected("Window class is ambiguous"));
    }
    let instance =
        std::str::from_utf8(instance).map_err(|_| rejected("Window class is invalid"))?;
    let class = std::str::from_utf8(class).map_err(|_| rejected("Window class is invalid"))?;
    if excluded
        .iter()
        .any(|name| name.eq_ignore_ascii_case(instance) || name.eq_ignore_ascii_case(class))
    {
        return Err(rejected("Selected window is excluded"));
    }
    let pid_bytes = property(conn, id, b"_NET_WM_PID", AtomEnum::CARDINAL)?;
    let pid = u32::from_ne_bytes(
        pid_bytes
            .as_slice()
            .try_into()
            .map_err(|_| rejected("Window PID is ambiguous"))?,
    );
    if pid == 0 {
        return Err(rejected("Window PID is unavailable"));
    }
    Ok(WindowIdentity {
        id,
        root,
        parent: tree.parent,
        instance: instance.to_owned(),
        class: class.to_owned(),
        pid,
        x: geometry.x,
        y: geometry.y,
        width: geometry.width,
        height: geometry.height,
        depth: geometry.depth,
        visual: attrs.visual,
    })
}

fn connect() -> io::Result<(x11rb::rust_connection::RustConnection, u32)> {
    if std::env::var("XDG_SESSION_TYPE").as_deref() != Ok("x11") {
        return Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "Screen capture requires X11",
        ));
    }
    let (conn, screen) = x11rb::connect(None).map_err(x11_error)?;
    if conn.setup().image_byte_order != ImageOrder::LSB_FIRST {
        return Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "X11 pixel order is unsupported",
        ));
    }
    let root = conn.setup().roots[screen].root;
    Ok((conn, root))
}

impl ScreenSource for X11Source {
    fn identify(&self, id: u32, excluded: &[String]) -> io::Result<WindowIdentity> {
        let (conn, root) = connect()?;
        identify_on(&conn, root, id, excluded)
    }

    fn capture(&self, baseline: &WindowIdentity, excluded: &[String]) -> io::Result<Frame> {
        let started = Instant::now();
        let (conn, root) = connect()?;
        if identify_on(&conn, root, baseline.id, excluded)? != *baseline {
            return Err(rejected("Selected window changed before capture"));
        }
        let raw = conn
            .get_image(
                ImageFormat::Z_PIXMAP,
                baseline.id,
                0,
                0,
                baseline.width,
                baseline.height,
                u32::MAX,
            )
            .map_err(x11_error)?
            .raw_reply()
            .map_err(x11_error)?;
        // Check the raw protocol reply before parsing copies image data. The
        // transport itself can allocate a larger malformed reply, so this is a
        // retained-frame limit rather than a bound against a hostile X server.
        if raw.len() > MAX_FRAME_BYTES + 32 {
            return Err(rejected("X11 image exceeds the capture byte limit"));
        }
        let reply = x11rb::protocol::xproto::GetImageReply::try_parse(&raw)
            .map_err(x11_error)?
            .0;
        if identify_on(&conn, root, baseline.id, excluded)? != *baseline
            || reply.depth != baseline.depth
            || reply.visual != baseline.visual
            || started.elapsed() > MAX_CAPTURE_TIME
        {
            return Err(rejected("Selected window changed during capture"));
        }
        let expected = usize::from(baseline.width) * usize::from(baseline.height) * 4;
        if expected > MAX_FRAME_BYTES || reply.data.len() != expected {
            return Err(rejected("X11 image is oversized or damaged"));
        }
        Ok(Frame {
            identity: baseline.clone(),
            bytes: reply.data,
            captured_at: started,
            epoch: 0,
        })
    }
}

#[cfg(test)]
pub(crate) struct FixtureSource;

#[cfg(test)]
impl FixtureSource {
    pub(crate) fn identity(id: u32) -> WindowIdentity {
        WindowIdentity {
            id,
            root: 1,
            parent: 1,
            instance: "fixture".into(),
            class: "fixture.app".into(),
            pid: 123,
            x: 0,
            y: 0,
            width: 2,
            height: 2,
            depth: 24,
            visual: 7,
        }
    }
}

#[cfg(test)]
impl ScreenSource for FixtureSource {
    fn identify(&self, id: u32, excluded: &[String]) -> io::Result<WindowIdentity> {
        if excluded.iter().any(|app| app == "fixture.app") {
            return Err(rejected("Selected window is excluded"));
        }
        Ok(Self::identity(id))
    }
    fn capture(&self, baseline: &WindowIdentity, excluded: &[String]) -> io::Result<Frame> {
        let identity = self.identify(baseline.id, excluded)?;
        Ok(Frame {
            identity,
            bytes: vec![0; 16],
            captured_at: Instant::now(),
            epoch: 0,
        })
    }
}
