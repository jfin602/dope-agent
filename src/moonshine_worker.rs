//! Private, daemon-owned Moonshine process. A stalled native call can be reaped.

use crate::voice::MAX_WAV_BYTES;
use std::io::{self, Read, Write};
use std::os::fd::AsRawFd;
use std::os::unix::net::UnixStream;
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

pub(crate) struct MoonshineWorker {
    child: Child,
    stream: UnixStream,
}

impl MoonshineWorker {
    pub(crate) fn start(root: &Path) -> io::Result<Self> {
        crate::moonshine::verify_assets(root)?;
        let (stream, child_stream) = UnixStream::pair()?;
        let fd = child_stream.as_raw_fd();
        let mut command = Command::new(std::env::current_exe()?);
        command
            .arg("moonshine-worker")
            .arg(fd.to_string())
            .arg(root)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        unsafe {
            command.pre_exec(move || {
                if libc::fcntl(fd, libc::F_SETFD, 0) < 0 {
                    return Err(io::Error::last_os_error());
                }
                Ok(())
            });
        }
        let child = command.spawn()?;
        drop(child_stream);
        let mut worker = Self { child, stream };
        worker
            .stream
            .set_read_timeout(Some(Duration::from_secs(30)))?;
        let mut ready = [0];
        worker
            .stream
            .read_exact(&mut ready)
            .map_err(|_| io::Error::other("Pinned Moonshine worker failed to load or exited"))?;
        if ready != [1] {
            return Err(io::Error::other("Moonshine worker did not report ready"));
        }
        worker
            .stream
            .set_read_timeout(Some(Duration::from_millis(100)))?;
        worker
            .stream
            .set_write_timeout(Some(Duration::from_secs(5)))?;
        Ok(worker)
    }

    pub(crate) fn pid(&self) -> u32 {
        self.child.id()
    }

    pub(crate) fn exited(&mut self) -> io::Result<bool> {
        Ok(self.child.try_wait()?.is_some())
    }

    pub(crate) fn transcribe(
        &mut self,
        id: u64,
        wav: &[u8],
        cancelled: &AtomicBool,
    ) -> io::Result<String> {
        if id == 0 || !(44..=MAX_WAV_BYTES).contains(&wav.len()) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Invalid Moonshine request",
            ));
        }
        self.stream.write_all(&id.to_le_bytes())?;
        self.stream.write_all(&(wav.len() as u32).to_le_bytes())?;
        self.stream.write_all(wav)?;
        // Leave time for the outer 35-second speech IPC client to receive a keyed error.
        let deadline = Instant::now() + Duration::from_secs(30);
        let mut header = [0_u8; 13];
        read_cancellable(&mut self.stream, &mut header, cancelled, deadline)?;
        if header[..8] != id.to_le_bytes() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "Moonshine worker returned wrong utterance ID",
            ));
        }
        let len = u32::from_le_bytes(header[9..13].try_into().unwrap()) as usize;
        if header[8] == 2 && len == 0 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Moonshine rejected invalid, silent, or empty input",
            ));
        }
        if header[8] != 1 || len == 0 || len > 4096 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "Moonshine returned no valid final transcript",
            ));
        }
        let mut bytes = vec![0_u8; len];
        read_cancellable(&mut self.stream, &mut bytes, cancelled, deadline)?;
        let text = String::from_utf8(bytes).map_err(|_| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                "Moonshine transcript is not UTF-8",
            )
        })?;
        if text.trim().is_empty() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "Moonshine returned empty final transcript",
            ));
        }
        Ok(text)
    }
}

impl Drop for MoonshineWorker {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn read_cancellable(
    stream: &mut UnixStream,
    output: &mut [u8],
    cancelled: &AtomicBool,
    deadline: Instant,
) -> io::Result<()> {
    let mut offset = 0;
    while offset < output.len() {
        if cancelled.load(Ordering::Acquire) {
            return Err(io::Error::new(
                io::ErrorKind::Interrupted,
                "Moonshine request cancelled",
            ));
        }
        if Instant::now() >= deadline {
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "Moonshine transcription timed out",
            ));
        }
        match stream.read(&mut output[offset..]) {
            Ok(0) => {
                return Err(io::Error::new(
                    io::ErrorKind::UnexpectedEof,
                    "Moonshine worker exited",
                ));
            }
            Ok(n) => offset += n,
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock
                ) => {}
            Err(error) => return Err(error),
        }
    }
    Ok(())
}
