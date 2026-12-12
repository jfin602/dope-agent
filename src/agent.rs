use crate::config::{AgentConfig, AgentPaths};
use std::io;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use signal_hook::consts::{SIGINT, SIGTERM};
use signal_hook::flag;
use tracing::{debug, info};

use crate::ipc::IpcServer;
use crate::memory::MemoryStore;

pub struct Agent {
    name: String,
}

impl Agent {
    pub fn new() -> Self {
        Self {
            name: String::from("Dope Agent"),
        }
    }

    pub fn run(&self) -> io::Result<()> {
        // Create our shared shutdown flag
        let shutdown = Arc::new(AtomicBool::new(false));

        // List for Linux shutdown signals.
        flag::register(SIGTERM, Arc::clone(&shutdown))?;
        flag::register(SIGINT, Arc::clone(&shutdown))?;

        // Start the IPC server
        // Load configuration once at daemon startup
        let paths = AgentPaths::new().map_err(io::Error::other)?;
        let mut settings = AgentConfig::load(&paths)?;
        if settings.memory_enabled {
            settings.memory = Some(Arc::new(Mutex::new(MemoryStore::open_for_paths(&paths)?)));
        }
        let config = Arc::new(settings);

        // Start the IPC server with shared configuration
        let mut ipc = IpcServer::bind(config)?;

        let started = Instant::now();
        let mut last_heartbeat = Instant::now();
        let mut ticks: u64 = 0;

        info!(agent = %self.name, "Agent started");

        // Continue until a shutdown signal is received.
        while !shutdown.load(Ordering::Relaxed) {
            // Check for incoming IPC requests
            ipc.poll(started)?;

            // Send a heartbeat every five seconds.
            if last_heartbeat.elapsed() >= Duration::from_secs(5) {
                ticks += 1;

                debug!(agent = %self.name, ticks, "Heartbeat");

                last_heartbeat = Instant::now();
            }

            // Temporary bounded polling interval.
            thread::sleep(Duration::from_millis(100));
        }

        // Shutdown handling happens outside the loop.
        info!(agent = %self.name, "Shutdown requested");

        // Explicitly release the socket before reporting completion.
        drop(ipc);

        info!(agent = %self.name, "Shutdown complete");

        Ok(())
    }
}
