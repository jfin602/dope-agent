//! Bounded X11 window or full-display capture. Frames never cross IPC or storage.
//!
//! X11 metadata is used to reject accidental target changes; it is not an
//! authentication mechanism or a reliable way to detect sensitive content.
use std::io;
use std::io::IoSlice;
use std::os::fd::AsRawFd;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use std::time::Instant;

use x11rb::connection::Connection;
use x11rb::protocol::xproto::{
    AtomEnum, ConnectionExt as _, ImageFormat, ImageOrder, MapState, VisualClass,
};
use x11rb::reexports::x11rb_protocol::{parse_display, xauth};
use x11rb::rust_connection::{DefaultStream, PollMode, RustConnection, Stream};
use x11rb::utils::RawFdContainer;
use x11rb::x11_utils::TryParse;

pub(crate) const MAX_WIDTH: u16 = 1024;
pub(crate) const MAX_HEIGHT: u16 = 768;
/// The virtual desktop is bounded before X11 allocates its image reply.
pub(crate) const MAX_FRAME_BYTES: usize = 4096 * 2160 * 4;
const MAX_DISPLAY_WIDTH: u16 = 4096;
const MAX_DISPLAY_HEIGHT: u16 = 2160;
const MAX_CAPTURE_TIME: Duration = Duration::from_secs(5);
const MAX_X11_SETUP_BYTES: usize = 64 * 1024;
const MAX_X11_PACKET_BYTES: usize = MAX_FRAME_BYTES + 32;
const MAX_X11_CONNECTION_BYTES: usize = 2 * MAX_X11_PACKET_BYTES;

/// x11rb allocates a packet from its untrusted length field as soon as it sees
/// the first 32 bytes. This stream holds that header until the length is
/// checked, then lets x11rb receive only the approved packet. The deadline
/// covers every receive poll on this short-lived connection.
struct BoundedStream {
    inner: DefaultStream,
    deadline: Instant,
    packets: Mutex<PacketGate>,
    active: AtomicBool,
}

#[derive(Default)]
struct PacketGate {
    header: [u8; 32],
    header_len: usize,
    body_left: usize,
    received: usize,
}

impl PacketGate {
    fn checked_packet_len(&self) -> io::Result<usize> {
        let kind = self.header[0];
        let words = if kind == 1 || kind & 0x7f == 35 {
            u32::from_ne_bytes(self.header[4..8].try_into().unwrap()) as usize
        } else {
            0
        };
        let length = words
            .checked_mul(4)
            .and_then(|extra| extra.checked_add(32))
            .ok_or_else(|| rejected("X11 reply length overflow"))?;
        if length > MAX_X11_PACKET_BYTES {
            return Err(rejected("X11 reply exceeds preallocation limit"));
        }
        Ok(length)
    }
}

impl BoundedStream {
    fn new(inner: DefaultStream) -> Self {
        Self {
            inner,
            deadline: Instant::now() + MAX_CAPTURE_TIME,
            packets: Mutex::new(PacketGate::default()),
            active: AtomicBool::new(false),
        }
    }

    fn activate(&self) {
        self.active.store(true, Ordering::Release);
    }

    fn time_left(&self) -> io::Result<Duration> {
        self.deadline
            .checked_duration_since(Instant::now())
            .filter(|left| !left.is_zero())
            .ok_or_else(|| io::Error::new(io::ErrorKind::TimedOut, "X11 receive deadline exceeded"))
    }
}

impl Stream for BoundedStream {
    fn poll(&self, mode: PollMode) -> io::Result<()> {
        let mut flags = 0;
        if mode.readable() {
            flags |= libc::POLLIN;
        }
        if mode.writable() {
            flags |= libc::POLLOUT;
        }
        loop {
            let left = self.time_left()?;
            let timeout = left.as_millis().min(i32::MAX as u128).max(1) as i32;
            let mut fd = libc::pollfd {
                fd: self.inner.as_raw_fd(),
                events: flags,
                revents: 0,
            };
            // libc::poll is used only to put a deadline on x11rb's otherwise
            // unbounded poll. It never receives or copies private pixels.
            let result = unsafe { libc::poll(&mut fd, 1, timeout) };
            if result > 0 {
                return Ok(());
            }
            if result == 0 {
                continue;
            }
            let error = io::Error::last_os_error();
            if error.kind() != io::ErrorKind::Interrupted {
                return Err(error);
            }
        }
    }

    fn read(&self, buf: &mut [u8], fds: &mut Vec<RawFdContainer>) -> io::Result<usize> {
        self.time_left()?;
        let mut gate = self
            .packets
            .lock()
            .map_err(|_| io::Error::other("X11 packet gate poisoned"))?;
        if gate.body_left > 0 {
            let limit = buf.len().min(gate.body_left);
            let count = self.inner.read(&mut buf[..limit], fds)?;
            if count == 0 {
                return Err(io::ErrorKind::UnexpectedEof.into());
            }
            gate.body_left -= count;
            gate.received += count;
            return Ok(count);
        }
        // The setup reply has an eight-byte length header. Guard it too:
        // x11rb would reserve its declared body as soon as it sees byte eight.
        let header_size = if self.active.load(Ordering::Acquire) {
            32
        } else {
            8
        };
        if buf.len() < header_size {
            return Err(rejected("X11 packet buffer is too small"));
        }
        while gate.header_len < header_size {
            let header_len = gate.header_len;
            let count = self
                .inner
                .read(&mut gate.header[header_len..header_size], fds)?;
            if count == 0 {
                return Err(io::ErrorKind::UnexpectedEof.into());
            }
            gate.header_len += count;
        }
        let length = if header_size == 32 {
            gate.checked_packet_len()?
        } else {
            let words = u16::from_ne_bytes(gate.header[6..8].try_into().unwrap()) as usize;
            let length = 8 + words * 4;
            if length > MAX_X11_SETUP_BYTES {
                return Err(rejected("X11 setup exceeds preallocation limit"));
            }
            length
        };
        if gate.received.saturating_add(length) > MAX_X11_CONNECTION_BYTES {
            return Err(rejected("X11 connection exceeds receive budget"));
        }
        buf[..header_size].copy_from_slice(&gate.header[..header_size]);
        gate.header_len = 0;
        gate.body_left = length - header_size;
        gate.received += header_size;
        Ok(header_size)
    }

    fn write(&self, buf: &[u8], fds: &mut Vec<RawFdContainer>) -> io::Result<usize> {
        self.time_left()?;
        self.inner.write(buf, fds)
    }

    fn write_vectored(
        &self,
        bufs: &[IoSlice<'_>],
        fds: &mut Vec<RawFdContainer>,
    ) -> io::Result<usize> {
        self.time_left()?;
        self.inner.write_vectored(bufs, fds)
    }
}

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

/// Confirm that the requesting process still owns the active, on-screen X11
/// window. X11 metadata is client supplied; this only gates ordinary hidden or
/// disconnected clients, not hostile code running with the owner's authority.
pub(crate) fn foreground_window_visible(id: u32, peer_pid: u32) -> io::Result<()> {
    if id == 0 || peer_pid == 0 || std::env::var("XDG_SESSION_TYPE").as_deref() != Ok("x11") {
        return Err(rejected("Foreground X11 window is unavailable"));
    }
    let (conn, root) = connect()?;
    let tree = conn
        .query_tree(id)
        .map_err(x11_error)?
        .reply()
        .map_err(x11_error)?;
    let attrs = conn
        .get_window_attributes(id)
        .map_err(x11_error)?
        .reply()
        .map_err(x11_error)?;
    if tree.root != root || tree.parent != root || attrs.map_state != MapState::VIEWABLE {
        return Err(rejected("Foreground window is hidden or changed"));
    }
    let geometry = conn
        .get_geometry(id)
        .map_err(x11_error)?
        .reply()
        .map_err(x11_error)?;
    let location = conn
        .translate_coordinates(id, root, 0, 0)
        .map_err(x11_error)?
        .reply()
        .map_err(x11_error)?;
    let screen = conn
        .setup()
        .roots
        .iter()
        .find(|screen| screen.root == root)
        .ok_or_else(|| rejected("X11 root is unavailable"))?;
    let right = i32::from(location.dst_x) + i32::from(geometry.width);
    let bottom = i32::from(location.dst_y) + i32::from(geometry.height);
    if geometry.width == 0
        || geometry.height == 0
        || right <= 0
        || bottom <= 0
        || i32::from(location.dst_x) >= i32::from(screen.width_in_pixels)
        || i32::from(location.dst_y) >= i32::from(screen.height_in_pixels)
    {
        return Err(rejected("Foreground window is off screen"));
    }
    let active = property(&conn, root, b"_NET_ACTIVE_WINDOW", AtomEnum::WINDOW)?;
    if active.len() != 4 || u32::from_ne_bytes(active.try_into().unwrap()) != id {
        return Err(rejected("Desktop window is not active"));
    }
    let pid = property(&conn, id, b"_NET_WM_PID", AtomEnum::CARDINAL)?;
    if pid.len() != 4 || u32::from_ne_bytes(pid.try_into().unwrap()) != peer_pid {
        return Err(rejected("Foreground window does not belong to IPC peer"));
    }
    Ok(())
}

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

/// Bind the current X11 virtual desktop. Its root window contains every
/// connected display, so a changed resolution invalidates an in-flight frame.
fn identify_root(conn: &impl Connection, root: u32) -> io::Result<WindowIdentity> {
    let screen = conn
        .setup()
        .roots
        .iter()
        .find(|screen| screen.root == root)
        .ok_or_else(|| rejected("X11 display is unavailable"))?;
    let width = screen.width_in_pixels;
    let height = screen.height_in_pixels;
    let format_ok = conn
        .setup()
        .pixmap_formats
        .iter()
        .any(|format| format.depth == screen.root_depth && format.bits_per_pixel == 32);
    let visual_ok = screen
        .allowed_depths
        .iter()
        .flat_map(|depth| &depth.visuals)
        .any(|visual| {
            visual.visual_id == screen.root_visual
                && visual.class == VisualClass::TRUE_COLOR
                && visual.red_mask == 0x00ff0000
                && visual.green_mask == 0x0000ff00
                && visual.blue_mask == 0x000000ff
        });
    if width == 0
        || height == 0
        || width > MAX_DISPLAY_WIDTH
        || height > MAX_DISPLAY_HEIGHT
        || screen.root_depth != 24
        || !format_ok
        || !visual_ok
    {
        return Err(rejected("Full screen exceeds supported capture limits"));
    }
    Ok(WindowIdentity {
        id: root,
        root,
        parent: 0,
        instance: "screen".to_owned(),
        class: "screen".to_owned(),
        pid: 0,
        x: 0,
        y: 0,
        width,
        height,
        depth: screen.root_depth,
        visual: screen.root_visual,
    })
}

fn connect() -> io::Result<(RustConnection<BoundedStream>, u32)> {
    if std::env::var("XDG_SESSION_TYPE").as_deref() != Ok("x11") {
        return Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "Screen capture requires X11",
        ));
    }
    let display = parse_display::parse_display(None).map_err(x11_error)?;
    // A remote X server is outside the local Mint/X11 capture contract.
    let address = display
        .connect_instruction()
        .find(|address| matches!(address, parse_display::ConnectAddress::Socket(_)))
        .ok_or_else(|| rejected("A local X11 socket is required"))?;
    let (stream, (family, peer)) = DefaultStream::connect(&address).map_err(x11_error)?;
    let (auth_name, auth_data) = xauth::get_auth(family, &peer, display.display)
        .map_err(x11_error)?
        .unwrap_or_else(|| (Vec::new(), Vec::new()));
    let conn = RustConnection::connect_to_stream_with_auth_info(
        BoundedStream::new(stream),
        usize::from(display.screen),
        auth_name,
        auth_data,
    )
    .map_err(x11_error)?;
    conn.stream().activate();
    let screen = usize::from(display.screen);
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
        if id == 0 || id == root {
            return identify_root(&conn, root);
        }
        identify_on(&conn, root, id, excluded)
    }

    fn capture(&self, baseline: &WindowIdentity, excluded: &[String]) -> io::Result<Frame> {
        let started = Instant::now();
        let (conn, root) = connect()?;
        let identify = || {
            if baseline.id == root {
                identify_root(&conn, root)
            } else {
                identify_on(&conn, root, baseline.id, excluded)
            }
        };
        if identify()? != *baseline {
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
        if identify()? != *baseline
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

#[cfg(test)]
mod bounded_transport_tests {
    use super::*;
    use std::io::Write;
    use std::os::unix::net::UnixStream;

    #[test]
    #[ignore = "requires a local X11 desktop; reads display metadata only"]
    fn full_display_identity_is_bounded_without_reading_pixels() {
        let identity = X11Source.identify(0, &[]).unwrap();
        assert_eq!(identity.id, identity.root);
        assert!(identity.width > 0 && identity.height > 0);
        assert!(identity.width <= MAX_DISPLAY_WIDTH && identity.height <= MAX_DISPLAY_HEIGHT);
    }

    #[test]
    #[ignore = "requires an isolated synthetic X11 display"]
    fn synthetic_full_display_capture_has_complete_pixels() {
        assert_eq!(
            std::env::var("DOPE_TEST_SYNTHETIC_DISPLAY").as_deref(),
            Ok("1")
        );
        let identity = X11Source.identify(0, &[]).unwrap();
        let frame = X11Source.capture(&identity, &[]).unwrap();
        assert_eq!(frame.identity, identity);
        assert_eq!(
            frame.bytes.len(),
            usize::from(identity.width) * usize::from(identity.height) * 4
        );
    }

    fn pair() -> (BoundedStream, UnixStream) {
        let (client, server) = UnixStream::pair().unwrap();
        let (stream, _) = DefaultStream::from_unix_stream(client).unwrap();
        let bounded = BoundedStream::new(stream);
        bounded.activate();
        (bounded, server)
    }

    #[test]
    fn reply_length_is_checked_before_x11rb_can_allocate() {
        let (bounded, mut server) = pair();
        let mut header = [0; 32];
        header[0] = 1;
        header[4..8].copy_from_slice(&u32::MAX.to_ne_bytes());
        server.write_all(&header).unwrap();
        let error = bounded.read(&mut [0; 4096], &mut Vec::new()).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::PermissionDenied);
    }

    #[test]
    fn setup_length_is_checked_before_x11rb_can_allocate() {
        let (bounded, mut server) = pair();
        bounded.active.store(false, Ordering::Release);
        let mut header = [0; 8];
        header[6..8].copy_from_slice(&u16::MAX.to_ne_bytes());
        server.write_all(&header).unwrap();
        let error = bounded.read(&mut [0; 8], &mut Vec::new()).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::PermissionDenied);
    }

    #[test]
    fn truncated_reply_fails_after_bounded_header() {
        let (bounded, mut server) = pair();
        let mut header = [0; 32];
        header[0] = 1;
        header[4..8].copy_from_slice(&1u32.to_ne_bytes());
        server.write_all(&header).unwrap();
        drop(server);
        assert_eq!(bounded.read(&mut [0; 4096], &mut Vec::new()).unwrap(), 32);
        let error = bounded.read(&mut [0; 4096], &mut Vec::new()).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::UnexpectedEof);
    }

    #[test]
    fn stalled_reply_has_a_receive_deadline() {
        let (mut bounded, _server) = pair();
        bounded.deadline = Instant::now() + Duration::from_millis(25);
        let error = bounded.poll(PollMode::Readable).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::TimedOut);
    }

    #[test]
    fn malformed_image_reply_is_rejected_by_parser() {
        let (bounded, mut server) = pair();
        server.write_all(&[0; 32]).unwrap();
        let mut raw = [0; 32];
        assert_eq!(bounded.read(&mut raw, &mut Vec::new()).unwrap(), 32);
        assert!(x11rb::protocol::xproto::GetImageReply::try_parse(&raw).is_err());
    }
}
