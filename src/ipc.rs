use crate::protocol::{Request, Response};

use std::env;
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::os::unix::fs::{FileTypeExt, MetadataExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use tracing::{info, warn};

const MAX_FRAME_BYTES: usize = 4096;
const MAX_WORKERS: usize = 8;

// Shared socket location for the client and server
pub fn socket_path() -> io::Result<PathBuf> {
    let dir = env::var_os("XDG_RUNTIME_DIR")
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "XDG_RUNTIME_DIR is missing"))?;

    Ok(PathBuf::from(dir).join("dope-agent.sock"))
}

#[derive(Default)]
struct SharedStats {
    requests_handled: AtomicU64,
    active_workers: AtomicUsize,
}

struct ActiveWorker(Arc<SharedStats>);

impl ActiveWorker {
    fn new(stats: Arc<SharedStats>) -> Self {
        stats.active_workers.fetch_add(1, Ordering::Relaxed);
        Self(stats)
    }
}

impl Drop for ActiveWorker {
    fn drop(&mut self) {
        self.0.active_workers.fetch_sub(1, Ordering::Relaxed);
    }
}

pub struct IpcServer {
    listener: UnixListener,
    _lock: File,
    path: PathBuf,
    socket_id: (u64, u64),
    workers: Vec<JoinHandle<()>>,
    stats: Arc<SharedStats>,
}

impl IpcServer {
    pub fn bind() -> io::Result<Self> {
        Self::bind_at(socket_path()?)
    }

    fn bind_at(path: PathBuf) -> io::Result<Self> {
        // Keep the lock file in place so a second process cannot lock a new inode.
        let lock = OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(path.with_extension("lock"))?;
        lock.try_lock()?;

        // Check whether the socket already exists.
        match fs::symlink_metadata(&path) {
            Ok(metadata) => {
                if !metadata.file_type().is_socket() {
                    return Err(io::Error::new(
                        io::ErrorKind::AlreadyExists,
                        "Socket path contains another file",
                    ));
                }

                match UnixStream::connect(&path) {
                    Ok(_) => {
                        return Err(io::Error::new(
                            io::ErrorKind::AddrInUse,
                            "Agent socket is already active",
                        ));
                    }

                    Err(error) if error.kind() == io::ErrorKind::ConnectionRefused => {
                        // Socket exists, but nobody is listening.
                        fs::remove_file(&path)?;
                    }

                    Err(error) => return Err(error),
                }
            }

            Err(error) if error.kind() == io::ErrorKind::NotFound => {}

            Err(error) => return Err(error),
        }

        let listener = UnixListener::bind(&path)?;
        let metadata = fs::metadata(&path)?;

        if let Err(error) = listener.set_nonblocking(true) {
            if let Err(cleanup_error) = fs::remove_file(&path) {
                warn!(%cleanup_error, "Failed to remove IPC socket after bind error");
            }
            return Err(error);
        }

        info!(path = %path.display(), "IPC server listening");

        Ok(Self {
            listener,
            _lock: lock,
            path,
            socket_id: (metadata.dev(), metadata.ino()),
            workers: Vec::new(),
            stats: Arc::new(SharedStats::default()),
        })
    }

    pub fn poll(&mut self, started: Instant) -> io::Result<()> {
        self.reap_workers();

        match self.listener.accept() {
            Ok((mut stream, _)) => {
                if self.workers.len() >= MAX_WORKERS {
                    // A disconnected busy client must not stop the server.
                    if let Err(error) = stream
                        .set_write_timeout(Some(Duration::from_secs(1)))
                        .and_then(|_| {
                            write_response(
                                &mut stream,
                                &Response::Error {
                                    message: String::from("Agent busy"),
                                },
                            )
                        })
                    {
                        warn!(%error, "Failed to reject busy IPC client");
                    }

                    return Ok(());
                }

                let stats = Arc::clone(&self.stats);
                let active = ActiveWorker::new(Arc::clone(&stats));

                let worker = thread::Builder::new()
                    .name(String::from("dope-ipc"))
                    .spawn(move || {
                        let _active = active;

                        if let Err(error) = handle_client(stream, started, &stats) {
                            warn!(%error, "IPC client request failed");
                        }
                    })?;

                self.workers.push(worker);

                Ok(())
            }

            Err(error) if error.kind() == io::ErrorKind::WouldBlock => Ok(()),

            Err(error) => Err(error),
        }
    }

    fn reap_workers(&mut self) {
        let mut index = 0;

        while index < self.workers.len() {
            if self.workers[index].is_finished() {
                let worker = self.workers.swap_remove(index);

                if worker.join().is_err() {
                    warn!("IPC worker panicked");
                }
            } else {
                index += 1;
            }
        }
    }
}

impl Drop for IpcServer {
    fn drop(&mut self) {
        // Wait for active client workers to finish.
        for worker in self.workers.drain(..) {
            if worker.join().is_err() {
                warn!("IPC worker panicked during shutdown");
            }
        }

        // Only remove the socket this server created.
        match fs::symlink_metadata(&self.path) {
            Ok(metadata) if (metadata.dev(), metadata.ino()) == self.socket_id => {
                if let Err(error) = fs::remove_file(&self.path) {
                    warn!(%error, "Failed to remove IPC socket");
                }
            }
            Ok(_) => {
                warn!(path = %self.path.display(), "IPC socket path changed; leaving it in place")
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => warn!(%error, "Failed to inspect IPC socket during cleanup"),
        }
    }
}

fn handle_client(mut stream: UnixStream, started: Instant, stats: &SharedStats) -> io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(1)))?;
    stream.set_write_timeout(Some(Duration::from_secs(1)))?;

    let line = match read_frame(&stream) {
        Ok(line) => line,
        Err(error)
            if matches!(
                error.kind(),
                io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock
            ) =>
        {
            Vec::new()
        }
        Err(error) => return Err(error),
    };
    let count = stats.requests_handled.fetch_add(1, Ordering::Relaxed) + 1;

    let response = if !line.ends_with(b"\n") || line.len() > MAX_FRAME_BYTES {
        Response::Error {
            message: String::from("Invalid or oversized request"),
        }
    } else {
        match serde_json::from_slice::<Request>(&line) {
            Ok(Request::Ping) => Response::Pong,

            Ok(Request::Uptime) => {
                let seconds = started.elapsed().as_secs();

                Response::Uptime {
                    seconds,
                    formatted: format_uptime(seconds),
                }
            }

            Ok(Request::Hello) => Response::Message {
                text: String::from("Hello from Dope Agent!"),
            },

            Ok(Request::Echo { text }) => Response::Message { text },

            Ok(Request::Stats) => Response::Stats {
                requests_handled: count,
                active_workers: stats.active_workers.load(Ordering::Relaxed),
            },

            Ok(Request::Memory) => match crate::system_info::read_memory() {
                Ok(info) => Response::Memory {
                    total_kib: info.total_kib,
                    available_kib: info.available_kib,
                },

                Err(error) => Response::Error {
                    message: format!("Memory read failed: {error}"),
                },
            },

            Ok(Request::Ask { prompt, model }) => match crate::llm::ask(&model, &prompt) {
                Ok(text) => Response::Message { text },

                Err(error) => Response::Error {
                    message: format!("LLM request failed: {error}"),
                },
            },

            Err(error) => Response::Error {
                message: format!("Invalid request: {error}"),
            },
        }
    };

    write_response(&mut stream, &response)
}

// Client-side function, called by our CLI
pub fn request(command: &Request) -> io::Result<Response> {
    request_at(command, &socket_path()?)
}

fn request_at(command: &Request, path: &Path) -> io::Result<Response> {
    let mut stream = UnixStream::connect(path)?;

    let timeout = match command {
        Request::Ask { .. } => Duration::from_secs(150),
        _ => Duration::from_secs(5),
    };

    stream.set_read_timeout(Some(timeout))?;

    stream.set_read_timeout(Some(timeout))?;
    stream.set_write_timeout(Some(Duration::from_secs(5)))?;

    // Serialize our Rust enum into JSON.
    let encoded = serde_json::to_vec(command).map_err(io::Error::other)?;
    if encoded.len() + 1 > MAX_FRAME_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Request is too large",
        ));
    }

    // Send JSON followed by a newline.
    stream.write_all(&encoded)?;
    stream.write_all(b"\n")?;

    // Read the server's JSON response.
    let line = read_frame(&stream)?;

    if !line.ends_with(b"\n") || line.len() > MAX_FRAME_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Agent returned an incomplete or oversized response",
        ));
    }

    // Deserialize JSON into our Response enum.
    serde_json::from_slice(&line).map_err(io::Error::other)
}

fn read_frame(stream: &UnixStream) -> io::Result<Vec<u8>> {
    let mut line = Vec::new();
    BufReader::new(stream)
        .take((MAX_FRAME_BYTES + 1) as u64)
        .read_until(b'\n', &mut line)?;
    Ok(line)
}

fn write_response(stream: &mut UnixStream, response: &Response) -> io::Result<()> {
    let encoded = serde_json::to_vec(response).map_err(io::Error::other)?;
    if encoded.len() + 1 > MAX_FRAME_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Response is too large",
        ));
    }
    stream.write_all(&encoded)?;
    stream.write_all(b"\n")
}

fn format_uptime(total_seconds: u64) -> String {
    let hours = total_seconds / 3600;
    let minutes = (total_seconds % 3600) / 60;
    let seconds = total_seconds % 60;

    let mut parts = Vec::new();

    if hours > 0 {
        parts.push(format!("{hours} hour{}", if hours == 1 { "" } else { "s" }));
    }

    if minutes > 0 {
        parts.push(format!(
            "{minutes} minute{}",
            if minutes == 1 { "" } else { "s" }
        ));
    }

    if seconds > 0 || parts.is_empty() {
        parts.push(format!(
            "{seconds} second{}",
            if seconds == 1 { "" } else { "s" }
        ));
    }

    parts.join(", ")
}

#[cfg(test)]
mod tests {
    use super::{IpcServer, MAX_FRAME_BYTES, MAX_WORKERS, format_uptime, request_at};
    use crate::protocol::{Request, Response};
    use std::fs;
    use std::io::{BufRead, BufReader, Write};
    use std::os::unix::net::{UnixListener, UnixStream};
    use std::path::PathBuf;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::thread::{self, JoinHandle};
    use std::time::{Duration, Instant};

    static NEXT_DIR: AtomicUsize = AtomicUsize::new(0);

    struct TestSocket {
        dir: PathBuf,
        path: PathBuf,
    }

    impl TestSocket {
        fn new() -> Self {
            let dir = std::env::temp_dir().join(format!(
                "dope-agent-test-{}-{}",
                std::process::id(),
                NEXT_DIR.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir(&dir).unwrap();
            let path = dir.join("agent.sock");
            Self { dir, path }
        }
    }

    impl Drop for TestSocket {
        fn drop(&mut self) {
            if self.path.exists() {
                fs::remove_file(&self.path).unwrap();
            }
            fs::remove_file(self.path.with_extension("lock")).unwrap();
            fs::remove_dir(&self.dir).unwrap();
        }
    }

    struct RunningServer {
        socket: TestSocket,
        stop: Arc<AtomicBool>,
        thread: Option<JoinHandle<()>>,
    }

    impl RunningServer {
        fn new() -> Self {
            let socket = TestSocket::new();
            let mut server = IpcServer::bind_at(socket.path.clone()).unwrap();
            let stop = Arc::new(AtomicBool::new(false));
            let flag = Arc::clone(&stop);
            let thread = thread::spawn(move || {
                while !flag.load(Ordering::Relaxed) {
                    server.poll(Instant::now()).unwrap();
                    thread::sleep(Duration::from_millis(2));
                }
            });
            Self {
                socket,
                stop,
                thread: Some(thread),
            }
        }

        fn request(&self, request: &Request) -> Response {
            request_at(request, &self.socket.path).unwrap()
        }
    }

    impl Drop for RunningServer {
        fn drop(&mut self) {
            self.stop.store(true, Ordering::Relaxed);
            self.thread.take().unwrap().join().unwrap();
        }
    }

    fn raw_request(path: &PathBuf, bytes: &[u8]) -> Response {
        let mut stream = UnixStream::connect(path).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        stream.write_all(bytes).unwrap();
        let mut line = Vec::new();
        BufReader::new(stream).read_until(b'\n', &mut line).unwrap();
        serde_json::from_slice(&line).unwrap()
    }

    #[test]
    fn formats_seconds() {
        assert_eq!(format_uptime(45), "45 seconds");
    }

    #[test]
    fn formats_minutes() {
        assert_eq!(format_uptime(431), "7 minutes, 11 seconds");
    }

    #[test]
    fn formats_hours() {
        assert_eq!(format_uptime(3661), "1 hour, 1 minute, 1 second");
    }

    #[test]
    fn formats_zero() {
        assert_eq!(format_uptime(0), "0 seconds");
    }

    #[test]
    fn ping_uptime_echo_and_shared_counters() {
        let server = RunningServer::new();
        assert_eq!(server.request(&Request::Ping), Response::Pong);
        assert!(
            matches!(server.request(&Request::Uptime), Response::Uptime { formatted, .. } if formatted.ends_with("seconds"))
        );
        assert_eq!(
            server.request(&Request::Hello),
            Response::Message {
                text: "Hello from Dope Agent!".into()
            }
        );
        let text = "quotes \" and newline\n and 🌿";
        assert_eq!(
            server.request(&Request::Echo { text: text.into() }),
            Response::Message { text: text.into() }
        );
        assert_eq!(
            server.request(&Request::Stats),
            Response::Stats {
                requests_handled: 5,
                active_workers: 1
            }
        );
    }

    #[test]
    fn malformed_and_oversized_requests_get_errors() {
        let server = RunningServer::new();
        for bytes in [b"{bad json}\n".as_slice(), b"\xff\n", b"partial"] {
            assert!(matches!(
                raw_request(&server.socket.path, bytes),
                Response::Error { .. }
            ));
        }
        let oversized = vec![b'x'; MAX_FRAME_BYTES + 1];
        assert!(matches!(
            raw_request(&server.socket.path, &oversized),
            Response::Error { .. }
        ));
        assert!(
            request_at(
                &Request::Echo {
                    text: "x".repeat(MAX_FRAME_BYTES)
                },
                &server.socket.path
            )
            .is_err()
        );
    }

    #[test]
    fn concurrent_clients_share_stats_and_worker_slots_are_released() {
        let server = RunningServer::new();
        thread::scope(|scope| {
            for _ in 0..MAX_WORKERS {
                scope.spawn(|| assert_eq!(server.request(&Request::Ping), Response::Pong));
            }
        });
        assert_eq!(
            server.request(&Request::Stats),
            Response::Stats {
                requests_handled: (MAX_WORKERS + 1) as u64,
                active_workers: 1
            }
        );

        let idle: Vec<_> = (0..MAX_WORKERS)
            .map(|_| UnixStream::connect(&server.socket.path).unwrap())
            .collect();
        let deadline = Instant::now() + Duration::from_secs(2);
        while server.request(&Request::Stats)
            != (Response::Error {
                message: "Agent busy".into(),
            })
        {
            assert!(Instant::now() < deadline, "workers did not reach limit");
            thread::sleep(Duration::from_millis(2));
        }
        drop(idle);
        let deadline = Instant::now() + Duration::from_secs(2);
        loop {
            if let Response::Stats {
                active_workers: 1, ..
            } = server.request(&Request::Stats)
            {
                break;
            }
            assert!(Instant::now() < deadline, "workers were not released");
            thread::sleep(Duration::from_millis(2));
        }
    }

    #[test]
    fn stale_socket_recovery_and_active_socket_protection() {
        let socket = TestSocket::new();
        drop(UnixListener::bind(&socket.path).unwrap());
        let server = IpcServer::bind_at(socket.path.clone()).unwrap();
        assert!(IpcServer::bind_at(socket.path.clone()).is_err());
        drop(server);
        assert!(!socket.path.exists());
    }

    #[test]
    fn shutdown_waits_for_worker_and_preserves_replaced_socket() {
        let socket = TestSocket::new();
        let mut server = IpcServer::bind_at(socket.path.clone()).unwrap();
        let idle = UnixStream::connect(&socket.path).unwrap();
        server.poll(Instant::now()).unwrap();
        fs::remove_file(&socket.path).unwrap();
        let replacement = UnixListener::bind(&socket.path).unwrap();
        drop(idle);
        drop(server);
        assert!(socket.path.exists());
        drop(replacement);
    }
}
