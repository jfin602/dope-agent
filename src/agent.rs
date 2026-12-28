use crate::config::{AgentConfig, AgentPaths};
use std::io;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use signal_hook::consts::{SIGINT, SIGTERM};
use signal_hook::flag;
use tracing::{debug, info, warn};

use crate::inference::consolidation::ConsolidationWorker;
use crate::inference::coordinator::background_retry_delay;
use crate::ipc::IpcServer;

const MAINTENANCE_CADENCE: Duration = Duration::from_secs(1);

/// The daemon owns one text-only maintenance worker. Its pending source lives
/// only in this thread and disappears on shutdown; no native event source is
/// attached while selected-window qualification remains open.
struct MaintenanceScheduler {
    stop: Arc<AtomicBool>,
    worker: Option<thread::JoinHandle<()>>,
}

impl MaintenanceScheduler {
    fn start(config: Arc<AgentConfig>, allow_background: bool) -> io::Result<Self> {
        let stop = Arc::new(AtomicBool::new(false));
        let worker = if config.memory_enabled && allow_background {
            let worker_stop = Arc::clone(&stop);
            Some(
                thread::Builder::new()
                    .name(String::from("dope-maintenance"))
                    .spawn(move || run_maintenance(config, worker_stop))?,
            )
        } else {
            None
        };
        Ok(Self { stop, worker })
    }

    fn shutdown(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(worker) = self.worker.take()
            && worker.join().is_err()
        {
            warn!("Maintenance worker panicked during shutdown");
        }
    }
}

impl Drop for MaintenanceScheduler {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn run_maintenance(config: Arc<AgentConfig>, stop: Arc<AtomicBool>) {
    let mut worker = ConsolidationWorker::new();
    let mut last_authority = None;
    let mut last_observation = None;
    let mut last_foreground = None;
    let mut selection_failures: u32 = 0;
    let mut next_scan = Instant::now() + MAINTENANCE_CADENCE;

    while !stop.load(Ordering::Acquire) {
        if Instant::now() < next_scan {
            thread::sleep(Duration::from_millis(100));
            continue;
        }
        next_scan = Instant::now() + MAINTENANCE_CADENCE;

        // Every owner mutation, consent change and foreground arrival drops a
        // queued snapshot. The worker independently revalidates just before a
        // provider call and again before its short transaction.
        let current = (|| {
            let authority = config
                .engine
                .lock()
                .map_err(|_| io::Error::other("Context engine lock poisoned"))?
                .authority_epoch();
            let observation = config
                .observation
                .lock()
                .map_err(|_| io::Error::other("Observation state unavailable"))?
                .status()?
                .epoch;
            let foreground = config.reasoning.foreground_generation()?;
            Ok::<_, io::Error>((authority, observation, foreground))
        })();
        let (authority, observation, foreground) = match current {
            Ok(current) => current,
            Err(error) => {
                warn!(%error, "Maintenance cannot read current authority");
                break;
            }
        };
        if last_authority.is_some_and(|previous| previous != authority)
            || last_observation.is_some_and(|previous| previous != observation)
            || last_foreground.is_some_and(|previous| previous != foreground)
        {
            worker.discard_pending();
        }
        last_authority = Some(authority);
        last_observation = Some(observation);
        last_foreground = Some(foreground);

        match config.reasoning.idle_for(MAINTENANCE_CADENCE) {
            Ok(true) => {}
            Ok(false) => {
                let _ = config
                    .reasoning
                    .set_consolidation_pending(worker.queue_len());
                continue;
            }
            Err(error) => {
                warn!(%error, "Maintenance cannot read reasoning lane");
                break;
            }
        }
        if let Err(error) = worker.offer(&config, None) {
            warn!(%error, "Maintenance could not select a direct-user source");
            selection_failures = selection_failures.saturating_add(1);
            next_scan = Instant::now()
                + MAINTENANCE_CADENCE.max(background_retry_delay(selection_failures));
            continue;
        }
        selection_failures = 0;
        let _ = config
            .reasoning
            .set_consolidation_pending(worker.queue_len());
        let mut foreground_arrived = || {
            config
                .reasoning
                .foreground_generation()
                .map_or(true, |current| current != foreground)
        };
        if let Err(error) = worker.run_one(&config, None, &mut || Ok(()), &mut foreground_arrived) {
            warn!(%error, "Bounded maintenance unit failed");
        }
        let _ = config
            .reasoning
            .set_consolidation_pending(worker.queue_len());
    }
    worker.discard_pending();
    let _ = config.reasoning.set_consolidation_pending(0);
}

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
        settings.start_memory(&paths)?;
        let config = Arc::new(settings);

        // Start the IPC server with shared configuration
        let mut ipc = IpcServer::bind(Arc::clone(&config))?;
        ipc.start_speech()?;
        // A timed-out background provider call can leave the shared reasoning
        // lane unsettled. Keep this unqualified work off in the installed
        // daemon until a safe recovery route is available.
        let mut maintenance = MaintenanceScheduler::start(config, false)?;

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

        maintenance.shutdown();
        // Explicitly release the socket before reporting completion.
        drop(ipc);

        info!(agent = %self.name, "Shutdown complete");

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::context::context_budget::ContextBudget;
    use crate::context::engine::ContextEngine;
    use crate::inference;
    use crate::inference::coordinator::{LaneState, ReasoningCoordinator};
    use crate::observation::ObservationPolicy;
    use crate::screen_capture::{Frame, ScreenSource, WindowIdentity};
    use crate::voice::VoiceConfig;
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::{TcpListener, TcpStream};
    use std::os::unix::fs::PermissionsExt;
    use std::sync::{Mutex, mpsc};

    /// Any native identify/capture call in these text-only daemon fixtures is
    /// a test failure, including when an observation grant was never made.
    struct NoScreen;

    impl ScreenSource for NoScreen {
        fn identify(&self, _: u32, _: &[String]) -> io::Result<WindowIdentity> {
            panic!("text maintenance attempted native identification")
        }

        fn capture(&self, _: &WindowIdentity, _: &[String]) -> io::Result<Frame> {
            panic!("text maintenance attempted native capture")
        }
    }

    fn fixture_config(
        listener: &TcpListener,
        persistent: bool,
    ) -> (tempfile::TempDir, Arc<AgentConfig>) {
        let home = tempfile::tempdir().unwrap();
        std::fs::set_permissions(home.path(), std::fs::Permissions::from_mode(0o700)).unwrap();
        let path = home.path().join("memory.db");
        let engine = if persistent {
            ContextEngine::open_at(&path).unwrap()
        } else {
            ContextEngine::transient().unwrap()
        };
        let config = AgentConfig {
            model: "fixture-text".into(),
            endpoint: format!(
                "http://127.0.0.1:{}/v1/chat/completions",
                listener.local_addr().unwrap().port()
            ),
            stream_reasoning_effort: None,
            budget: ContextBudget::new(8192, 512, 512),
            memory_enabled: persistent,
            memory_path: path,
            engine: Arc::new(Mutex::new(engine)),
            emission_fence: Arc::new(Mutex::new(())),
            reasoning: Arc::new(ReasoningCoordinator::new()),
            observation: Arc::new(Mutex::new(ObservationPolicy::new().unwrap())),
            screen_source: Arc::new(NoScreen),
            context_started: true,
            voice: VoiceConfig::default(),
        };
        (home, Arc::new(config))
    }

    fn receive_request(wire: &mut TcpStream) -> serde_json::Value {
        wire.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
        let mut reader = BufReader::new(wire);
        let mut line = String::new();
        reader.read_line(&mut line).unwrap();
        assert!(line.starts_with("POST /v1/chat/completions "));
        let mut length = 0;
        loop {
            line.clear();
            reader.read_line(&mut line).unwrap();
            if line == "\r\n" {
                break;
            }
            if let Some((name, value)) = line.split_once(':')
                && name.eq_ignore_ascii_case("content-length")
            {
                length = value.trim().parse().unwrap();
            }
        }
        let mut body = vec![0; length];
        reader.read_exact(&mut body).unwrap();
        serde_json::from_slice(&body).unwrap()
    }

    fn send_reply(wire: &mut TcpStream, text: &str) {
        let body = serde_json::json!({
            "choices": [{"message": {"content": text}, "finish_reason": "stop"}]
        })
        .to_string();
        write!(wire, "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
    }

    #[test]
    fn daemon_maintenance_is_off_without_persistence_and_ask_still_works() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let (_home, config) = fixture_config(&listener, false);
        config
            .engine
            .lock()
            .unwrap()
            .commit_exchange("I want to visit Kyoto", "Okay", false)
            .unwrap();
        let mut maintenance = MaintenanceScheduler::start(Arc::clone(&config), true).unwrap();
        assert!(maintenance.worker.is_none());
        assert_eq!(config.reasoning.status().unwrap().consolidation_waiting, 0);
        let model = thread::spawn(move || {
            let (mut wire, _) = listener.accept().unwrap();
            let body = receive_request(&mut wire);
            assert_eq!(body["model"], "fixture-text");
            send_reply(&mut wire, "A normal text reply");
        });
        assert_eq!(
            inference::ask(&config, "How are you?").unwrap(),
            "A normal text reply"
        );
        model.join().unwrap();
        maintenance.shutdown();
        assert_eq!(config.reasoning.status().unwrap().lane, LaneState::Idle);
        assert_eq!(
            config
                .engine
                .lock()
                .unwrap()
                .list_page(None)
                .unwrap()
                .0
                .len(),
            2
        );
    }

    #[test]
    fn saved_memory_does_not_start_unqualified_background_work() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let (_home, config) = fixture_config(&listener, true);
        let mut maintenance = MaintenanceScheduler::start(Arc::clone(&config), false).unwrap();
        assert!(maintenance.worker.is_none());
        assert_eq!(config.reasoning.status().unwrap().consolidation_waiting, 0);
        maintenance.shutdown();
    }

    #[test]
    fn daemon_maintenance_stores_one_eligible_text_record_and_stops_cleanly() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let (_home, config) = fixture_config(&listener, true);
        config
            .engine
            .lock()
            .unwrap()
            .commit_exchange("I want to visit Kyoto", "Okay", false)
            .unwrap();
        let model = thread::spawn(move || {
            let (mut wire, _) = listener.accept().unwrap();
            let body = receive_request(&mut wire);
            assert!(body["tools"].is_null());
            send_reply(&mut wire, r#"{"kind":"task","text":"invented action"}"#);
        });
        let started = Instant::now();
        let mut maintenance = MaintenanceScheduler::start(Arc::clone(&config), true).unwrap();
        let mut stored = false;
        for _ in 0..300 {
            let rows = config.engine.lock().unwrap().list_page(None).unwrap().0;
            if rows.iter().any(|row| row.kind == "task") {
                assert_eq!(rows.iter().filter(|row| row.kind == "task").count(), 1);
                assert!(
                    rows.iter()
                        .any(|row| row.kind == "task" && row.text == "I want to visit Kyoto")
                );
                stored = true;
                break;
            }
            thread::sleep(Duration::from_millis(10));
        }
        assert!(stored, "daemon-owned text unit did not progress");
        maintenance.shutdown();
        model.join().unwrap();
        assert_eq!(config.reasoning.status().unwrap().consolidation_waiting, 0);
        assert_eq!(config.reasoning.status().unwrap().lane, LaneState::Idle);
        eprintln!(
            "P4 fixture: text unit and worker shutdown {} ms",
            started.elapsed().as_millis()
        );
    }

    #[test]
    fn daemon_text_maintenance_yields_to_waiting_ask_without_screen_work() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let (_home, config) = fixture_config(&listener, true);
        config
            .engine
            .lock()
            .unwrap()
            .commit_exchange("I want to visit Kyoto", "Okay", false)
            .unwrap();
        let (started_tx, started_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel();
        let model = thread::spawn(move || {
            let (mut first, _) = listener.accept().unwrap();
            let body = receive_request(&mut first);
            assert!(body["tools"].is_null());
            assert!(
                body["messages"][1]["content"]
                    .as_str()
                    .unwrap()
                    .contains("I want to visit Kyoto")
            );
            started_tx.send(()).unwrap();
            release_rx.recv_timeout(Duration::from_secs(3)).unwrap();
            send_reply(&mut first, r#"{"kind":"task","text":"visit Kyoto"}"#);
            let (mut second, _) = listener.accept().unwrap();
            let body = receive_request(&mut second);
            assert!(body["messages"].to_string().contains("What is next?"));
            send_reply(&mut second, "Ask completed");
        });
        let mut maintenance = MaintenanceScheduler::start(Arc::clone(&config), true).unwrap();
        started_rx.recv_timeout(Duration::from_secs(3)).unwrap();
        assert_eq!(
            config.reasoning.status().unwrap().lane,
            LaneState::Consolidation
        );
        assert_eq!(config.reasoning.status().unwrap().consolidation_waiting, 0);
        let ask_config = Arc::clone(&config);
        let ask = thread::spawn(move || inference::ask(&ask_config, "What is next?").unwrap());
        for _ in 0..100 {
            if config.reasoning.status().unwrap().interactive_waiting == 1 {
                break;
            }
            thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(config.reasoning.status().unwrap().interactive_waiting, 1);
        let release_at = Instant::now();
        release_tx.send(()).unwrap();
        assert_eq!(ask.join().unwrap(), "Ask completed");
        let ask_after_release = release_at.elapsed();
        model.join().unwrap();
        maintenance.shutdown();
        assert!(ask_after_release < Duration::from_secs(1));
        assert_eq!(config.reasoning.status().unwrap().consolidation_waiting, 0);
        assert_eq!(config.reasoning.status().unwrap().lane, LaneState::Idle);
        let rows = config.engine.lock().unwrap().list_page(None).unwrap().0;
        assert_eq!(rows.len(), 2);
        assert!(rows.iter().all(|row| row.kind != "task"));
        eprintln!(
            "P4 fixture: pending capacity 1, Ask after release {} ms",
            ask_after_release.as_millis()
        );
    }
}
