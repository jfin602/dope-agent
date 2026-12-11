use std::error::Error;

use slint::PhysicalPosition;
use x11rb::connection::Connection;
use x11rb::protocol::randr::ConnectionExt as _;
use x11rb::protocol::xproto::{AtomEnum, ConnectionExt as _};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

#[derive(Clone, Copy)]
struct Area {
    x: i32,
    y: i32,
    width: i32,
    height: i32,
}

impl Area {
    fn contains(self, x: i32, y: i32) -> bool {
        x >= self.x && x < self.x + self.width && y >= self.y && y < self.y + self.height
    }

    fn intersection(self, other: Self) -> Option<Self> {
        let x = self.x.max(other.x);
        let y = self.y.max(other.y);
        let right = (self.x + self.width).min(other.x + other.width);
        let bottom = (self.y + self.height).min(other.y + other.height);
        (right > x && bottom > y).then_some(Self {
            x,
            y,
            width: right - x,
            height: bottom - y,
        })
    }

    fn position(self, width: i32, height: i32) -> Option<PhysicalPosition> {
        (width > 0 && height > 0 && width <= self.width && height <= self.height)
            .then(|| PhysicalPosition::new(self.x, self.y + self.height - height))
    }
}

pub(super) fn initial_position(width: u32, height: u32) -> Result<PhysicalPosition> {
    let (conn, screen_number) = x11rb::connect(None)?;
    let root = conn.setup().roots[screen_number].root;
    let monitors = conn.randr_get_monitors(root, true)?.reply()?.monitors;
    let pointer = conn
        .query_pointer(root)
        .ok()
        .and_then(|reply| reply.reply().ok());

    let selected = monitors
        .iter()
        .find(|monitor| {
            pointer.as_ref().is_some_and(|pointer| {
                Area {
                    x: monitor.x.into(),
                    y: monitor.y.into(),
                    width: monitor.width.into(),
                    height: monitor.height.into(),
                }
                .contains(pointer.root_x.into(), pointer.root_y.into())
            })
        })
        .or_else(|| monitors.iter().find(|monitor| monitor.primary))
        .or_else(|| monitors.first())
        .ok_or("X11 reported no active monitors")?;

    let monitor = Area {
        x: selected.x.into(),
        y: selected.y.into(),
        width: selected.width.into(),
        height: selected.height.into(),
    };

    // EWMH work areas are per desktop, not per monitor; intersect with the selected monitor.
    let work_area = (|| -> Result<Area> {
        let desktop_atom = conn
            .intern_atom(false, b"_NET_CURRENT_DESKTOP")?
            .reply()?
            .atom;
        let workarea_atom = conn.intern_atom(false, b"_NET_WORKAREA")?.reply()?.atom;
        let desktop = conn
            .get_property(false, root, desktop_atom, AtomEnum::CARDINAL, 0, 1)?
            .reply()?
            .value32()
            .and_then(|mut values| values.next())
            .ok_or("Missing current desktop")? as usize;
        let values: Vec<u32> = conn
            .get_property(false, root, workarea_atom, AtomEnum::CARDINAL, 0, 1024)?
            .reply()?
            .value32()
            .ok_or("Missing X11 work area")?
            .collect();
        let slice = values
            .get(desktop.saturating_mul(4)..desktop.saturating_mul(4).saturating_add(4))
            .ok_or("Missing work area for current desktop")?;
        Ok(Area {
            x: slice[0] as i32,
            y: slice[1] as i32,
            width: slice[2] as i32,
            height: slice[3] as i32,
        })
    })()
    .ok()
    .and_then(|area| monitor.intersection(area))
    .filter(|area| area.width >= width as i32 && area.height >= height as i32)
    .unwrap_or(monitor);

    work_area
        .position(width as i32, height as i32)
        .ok_or_else(|| "Assistant window does not fit on the selected monitor".into())
}

#[cfg(test)]
mod tests {
    use super::Area;

    #[test]
    fn positions_with_negative_coordinates() {
        let area = Area {
            x: -1920,
            y: -100,
            width: 1920,
            height: 1080,
        };
        let position = area.position(460, 340).unwrap();
        assert_eq!((position.x, position.y), (-1920, 640));
        let position = area.position(1920, 1080).unwrap();
        assert_eq!((position.x, position.y), (-1920, -100));
    }

    #[test]
    fn rejects_window_larger_than_area() {
        let area = Area {
            x: 0,
            y: 0,
            width: 400,
            height: 300,
        };
        assert!(area.position(460, 340).is_none());
    }
}
