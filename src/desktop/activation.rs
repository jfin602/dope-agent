use slint::ComponentHandle;

use std::env;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::unix::fs::{FileTypeExt, MetadataExt, OpenOptionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;

// The activation command sent by subsequent desktop invocations.
const TOGGLE: &[u8; 7] = b"toggle\n";

pub(super) enum Startup {
    FirstInstance(ActivationGuard),
    AlreadyRunning,
}

// Owns the desktop lock and removes our socket on normal shutdown.
pub(super) struct ActivationGuard {
    _lock: File,
    socket_path: PathBuf,
    socket_id: (u64, u64),
}

impl Drop for ActivationGuard {
    fn drop(&mut self) {
        match fs::symlink_metadata(&self.socket_path) {
            Ok(metadata)
                if metadata.file_type().is_socket()
                    && (metadata.dev(), metadata.ino()) == self.socket_id =>
            {
                if let Err(error) = fs::remove_file(&self.socket_path) {
                    eprintln!("Could not remove desktop socket: {error}");
                }
            }

            Ok(_) => {
                // Another file replaced our socket. Do not remove it.
            }

            Err(error) if error.kind() == io::ErrorKind::NotFound => {}

            Err(error) => {
                eprintln!("Could not inspect desktop socket: {error}");
            }
        }
    }
}

fn socket_path() -> io::Result<PathBuf> {
    let runtime = env::var_os("XDG_RUNTIME_DIR")
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "XDG_RUNTIME_DIR is missing"))?;

    Ok(PathBuf::from(runtime).join("dope-agent-desktop.sock"))
}

// Send a toggle request to an already-running desktop process.
fn send_toggle(path: &Path) -> io::Result<()> {
    let mut stream = UnixStream::connect(path)?;

    stream.set_write_timeout(Some(Duration::from_secs(1)))?;
    stream.write_all(TOGGLE)
}

pub(super) fn start(window: slint::Weak<super::AssistantWindow>) -> io::Result<Startup> {
    let path = socket_path()?;
    let lock_path = path.with_extension("lock");

    // Open the lockfile without truncating or removing it.
    let lock = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .open(lock_path)?;

    // Only one process can own this lock at a time.
    match lock.try_lock().map_err(io::Error::from) {
        Ok(()) => {
            // We own the lock and may become the desktop server.
        }

        Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
            // Another desktop process owns the lock.
            // It might still be initializing its socket.
            for attempt in 0..20 {
                match send_toggle(&path) {
                    Ok(()) => return Ok(Startup::AlreadyRunning),

                    Err(error)
                        if attempt < 19
                            && matches!(
                                error.kind(),
                                io::ErrorKind::NotFound | io::ErrorKind::ConnectionRefused
                            ) =>
                    {
                        thread::sleep(Duration::from_millis(25));
                    }

                    Err(error) => return Err(error),
                }
            }

            unreachable!("Toggle retry loop always returns");
        }

        Err(error) => return Err(error),
    }

    // We hold the lock. Check whether a socket was left behind.
    match fs::symlink_metadata(&path) {
        Ok(metadata) if metadata.file_type().is_socket() => {
            // Also accommodate an older running desktop
            // that does not use our lockfile.
            match send_toggle(&path) {
                Ok(()) => return Ok(Startup::AlreadyRunning),

                Err(error) if error.kind() == io::ErrorKind::ConnectionRefused => {
                    // Only remove the same stale socket we inspected above.
                    let current = fs::symlink_metadata(&path)?;
                    if !current.file_type().is_socket()
                        || (current.dev(), current.ino()) != (metadata.dev(), metadata.ino())
                    {
                        return Err(io::Error::new(
                            io::ErrorKind::AlreadyExists,
                            "Desktop socket changed during recovery",
                        ));
                    }
                    fs::remove_file(&path)?;
                }

                Err(error) => return Err(error),
            }
        }

        Ok(_) => {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                "Desktop socket path contains another file",
            ));
        }

        Err(error) if error.kind() == io::ErrorKind::NotFound => {}

        Err(error) => return Err(error),
    }

    // Start listening for future desktop activations.
    let listener = UnixListener::bind(&path)?;
    let metadata = fs::metadata(&path)?;

    let guard = ActivationGuard {
        _lock: lock,
        socket_path: path,
        socket_id: (metadata.dev(), metadata.ino()),
    };

    thread::spawn(move || {
        for connection in listener.incoming() {
            match connection {
                Ok(mut stream) => {
                    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));

                    let mut command = [0_u8; 7];

                    match stream.read_exact(&mut command) {
                        Ok(()) if &command == TOGGLE => {
                            if let Err(error) = window.upgrade_in_event_loop(|ui| {
                                let result = if ui.window().is_visible() {
                                    if ui.get_voice_state() == "listening"
                                        || ui.get_voice_state() == "transcribing"
                                    {
                                        ui.invoke_voice_cancel();
                                    }
                                    ui.window().hide()
                                } else {
                                    let shown = ui.window().show();
                                    if shown.is_ok() {
                                        ui.invoke_focus_input();
                                        slint::Timer::single_shot(
                                            Duration::from_millis(100),
                                            move || {
                                                if let Ok(window_id) =
                                                    super::x11_sticky::window_id(ui.window())
                                                    && let Err(error) =
                                                        super::x11_sticky::activate(window_id)
                                                {
                                                    eprintln!(
                                                        "Could not focus desktop window: {error}"
                                                    );
                                                }
                                                if ui.get_pinned() {
                                                    ui.set_pinned(false);
                                                    let restore_pin = ui.as_weak();
                                                    slint::Timer::single_shot(
                                                        Duration::from_millis(50),
                                                        move || {
                                                            if let Some(ui) = restore_pin.upgrade()
                                                            {
                                                                ui.set_pinned(true);
                                                            }
                                                        },
                                                    );
                                                }
                                                if ui.get_sticky() {
                                                    ui.set_sticky(false);
                                                    ui.invoke_toggle_sticky();
                                                }
                                            },
                                        );
                                    }
                                    shown
                                };

                                if let Err(error) = result {
                                    eprintln!("Failed to toggle desktop: {error}");
                                }
                            }) {
                                eprintln!("Could not schedule desktop toggle: {error}");
                            }
                        }

                        Ok(()) => {
                            eprintln!("Unknown desktop activation command");
                        }

                        Err(error) => {
                            eprintln!("Activation read failed: {error}");
                        }
                    }
                }

                Err(error) => {
                    eprintln!("Activation connection failed: {error}");
                }
            }
        }
    });

    Ok(Startup::FirstInstance(guard))
}
