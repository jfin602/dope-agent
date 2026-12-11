use slint::ComponentHandle;
use std::env;
use std::io::{self, Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::thread;
use std::time::Duration;

pub(super) enum Startup {
    FirstInstance,
    AlreadyRunning,
}

fn socket_path() -> io::Result<PathBuf> {
    let runtime = env::var_os("XDG_RUNTIME_DIR")
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "XDG_RUNTIME_DIR is missing"))?;

    Ok(PathBuf::from(runtime).join("dope-agent-desktop.sock"))
}

pub(super) fn start(window: slint::Weak<super::AssistantWindow>) -> io::Result<Startup> {
    let path = socket_path()?;

    // First, check whether a desktop client is already running.
    match UnixStream::connect(&path) {
        Ok(mut stream) => {
            // Tell the existing process we want to toggle the window.
            stream.write_all(b"toggle\n")?;

            return Ok(Startup::AlreadyRunning);
        }

        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            // No activation socket exists yet.
        }

        Err(error) => {
            // Don't remove an existing socket blindly.
            return Err(error);
        }
    }

    // Become the desktop activation server.
    let listener = UnixListener::bind(&path)?;

    thread::spawn(move || {
        for connection in listener.incoming() {
            match connection {
                Ok(mut stream) => {
                    // Prevent malformed clients from blocking indefinitely.
                    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));

                    // "toggle\n" is exactly 7 bytes.
                    let mut command = [0_u8; 7];

                    match stream.read_exact(&mut command) {
                        Ok(()) if &command == b"toggle\n" => {
                            if let Err(error) = window.upgrade_in_event_loop(|ui| {
                                let result = if ui.window().is_visible() {
                                    ui.window().hide()
                                } else {
                                    ui.window().show()
                                };

                                if let Err(error) = result {
                                    eprintln!("Failed to toggle desktop window: {error}");
                                }
                            }) {
                                eprintln!("Failed to schedule desktop toggle: {error}");
                            }
                        }

                        Ok(()) => {
                            eprintln!("Unknown desktop command");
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

    Ok(Startup::FirstInstance)
}
