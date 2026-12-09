use std::io;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

use signal_hook::consts::{SIGINT, SIGTERM};
use signal_hook::flag;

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

        println!("{} started!", self.name);

        let mut ticks: u64 = 0;

        // Continue until a shutdown signal is received.
        while !shutdown.load(Ordering::Relaxed) {
            ticks += 1;

            println!("{} heartbeat #{ticks}", self.name);

            thread::sleep(Duration::from_secs(5));
        }

        // Shutdown handling happens outside the loop.
        println!("{} shutdown requested.", self.name);
        println!("{} shutdown complete.", self.name);

        Ok(())
    }
}
