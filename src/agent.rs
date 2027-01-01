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
use crate::inference::coordinator::{ReasoningCoordinator, background_retry_delay};
use crate::inference::observation_worker::{ObservationResult, ObservationWorker};
use crate::inference::project_knowledge::ProjectKnowledgeWorker;
use crate::ipc::IpcServer;
use crate::observation::ObservationPolicy;
use crate::observation_events::ObservationEvent;
use crate::projects::selection::BrainLease;
use crate::protocol::BrainId;
use crate::protocol::ObservationScope;

/// The screen checkbox owns one bounded full-display sample at a time. Only
/// changed pixels become one bounded, uncertain activity record after model
/// proof; an arriving question invalidates the pending proposal before write.
struct ScreenMonitor {
    stop: Arc<AtomicBool>,
    worker: Option<thread::JoinHandle<()>>,
}

impl ScreenMonitor {
    fn start(config: Arc<AgentConfig>, background: Arc<AgentConfig>) -> io::Result<Self> {
        let stop = Arc::new(AtomicBool::new(false));
        let worker_stop = Arc::clone(&stop);
        let worker = Some(
            thread::Builder::new()
                .name(String::from("dope-screen-monitor"))
                .spawn(move || run_screen_monitor(config, background, worker_stop))?,
        );
        Ok(Self { stop, worker })
    }

    fn shutdown(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(worker) = self.worker.take()
            && worker.join().is_err()
        {
            warn!("Screen monitor panicked during shutdown");
        }
    }
}

impl Drop for ScreenMonitor {
    fn drop(&mut self) {
        self.shutdown();
    }
}

/// A single capture unit also gives fixture tests an exact, device-free seam.
fn sample_screen_once(config: &AgentConfig) -> io::Result<Option<bool>> {
    if !config.screen_monitor_enabled.load(Ordering::Acquire)
        || !config.reasoning.idle_for(Duration::ZERO)?
    {
        return Ok(None);
    }
    let scope = ObservationScope::Display {
        name: "all".to_owned(),
    };
    ObservationPolicy::capture_requested(
        &config.observation,
        config.screen_source.as_ref(),
        &scope,
        false,
    )
    .map(Some)
}

/// A monitor unit keeps the selected brain lease until its model request and
/// possible database write have settled. The same capture grant can then
/// follow the selected brain without sharing either brain's stored context.
fn selected_background_config(base: &AgentConfig, lease: &BrainLease) -> AgentConfig {
    let mut selected = base.clone();
    selected.engine = Arc::clone(&lease.engine);
    if matches!(lease.id, BrainId::Project(_)) {
        selected.memory_enabled = true;
    }
    selected
}

fn project_reference(lease: &BrainLease) -> Option<(String, String)> {
    let root = lease.root_grant.as_ref()?;
    Some((lease.name.clone(), root.root.to_string_lossy().into_owned()))
}

fn run_screen_monitor(
    config: Arc<AgentConfig>,
    background: Arc<AgentConfig>,
    stop: Arc<AtomicBool>,
) {
    let cadence = Duration::from_secs(u64::from(config.screen_capture_interval_secs));
    let mut observation = ObservationWorker::new();
    let mut revision = 0_u64;
    let mut next_sample = Instant::now() + cadence;
    let mut last_error = None;
    let mut last_activity_error = None;
    let mut last_brain_epoch = config.brains.status().ok().map(|(_, _, epoch, _)| epoch);
    while !stop.load(Ordering::Acquire) {
        if Instant::now() < next_sample {
            thread::sleep(Duration::from_millis(100));
            continue;
        }
        next_sample = Instant::now() + cadence;
        if !config.screen_monitor_enabled.load(Ordering::Acquire) {
            continue;
        }
        // The lease pins both the target database and the project reference.
        // A switch waits for the whole capture/model/commit unit to settle.
        let brain_lease = match config.brains.admit() {
            Ok(lease) => lease,
            Err(error) => {
                warn!(%error, "Screen monitor cannot check active brain");
                continue;
            }
        };
        if last_brain_epoch.is_some_and(|previous| previous != brain_lease.epoch) {
            // A fresh brain must not reuse a cached frame, pixel digest or
            // queued hint from the prior selection, even if pixels match.
            if let Err(error) = config
                .observation
                .lock()
                .map_err(|_| io::Error::other("Observation state unavailable"))
                .and_then(|mut policy| policy.invalidate_work())
            {
                warn!(%error, "Screen monitor could not reset after project switch");
                continue;
            }
            observation = ObservationWorker::new();
            revision = 0;
        }
        last_brain_epoch = Some(brain_lease.epoch);
        let selected = selected_background_config(&background, &brain_lease);
        let project = project_reference(&brain_lease);
        // Do not capture when no active brain can retain an observation or
        // the exact configured model lacks a separate background slot.
        if !selected.memory_enabled || !crate::inference::background_parallel_ready(&selected) {
            continue;
        }
        match sample_screen_once(&config) {
            Ok(Some(duplicate)) => {
                last_error = None;
                if !duplicate {
                    debug!("Screen changed");
                    revision = revision.saturating_add(1);
                    match process_screen_change(
                        &config,
                        &selected,
                        &stop,
                        &mut observation,
                        revision,
                        project
                            .as_ref()
                            .map(|(name, folder)| (name.as_str(), folder.as_str())),
                    ) {
                        Ok(ObservationResult::Stored(_))
                        | Ok(ObservationResult::DuplicatePixels) => {
                            last_activity_error = None;
                        }
                        result => {
                            // A failed proof or interpretation must not mark
                            // unchanged pixels as permanently handled.
                            if let Ok(mut policy) = config.observation.lock() {
                                policy.retry_background_sample();
                            }
                            observation.retry_unstored();
                            if let Err(error) = result
                                && last_activity_error != Some(error.kind())
                            {
                                warn!(%error, "Screen activity could not be processed");
                                last_activity_error = Some(error.kind());
                            }
                        }
                    }
                }
            }
            Ok(None) => {}
            Err(error) => {
                // Capture can race with a foreground turn or a Settings change.
                // Repeat errors are throttled; no pixels or window text enter logs.
                let kind = error.kind();
                if last_error != Some(kind) {
                    warn!(%error, "Screen monitor could not capture");
                    last_error = Some(kind);
                }
            }
        }
    }
    if let Ok(mut policy) = config.observation.lock() {
        policy.clear_frame();
    }
}

/// Consent is the running daemon's session checkbox, not the presence of an
/// open popup. The generation fence also rejects a result after a question
/// has already ended.
fn process_screen_change(
    foreground: &AgentConfig,
    background: &AgentConfig,
    stop: &AtomicBool,
    worker: &mut ObservationWorker,
    revision: u64,
    project: Option<(&str, &str)>,
) -> io::Result<ObservationResult> {
    let generation = foreground.reasoning.foreground_generation()?;
    let mut active = || {
        if stop.load(Ordering::Acquire)
            || foreground.reasoning.foreground_generation()? != generation
            || !foreground.reasoning.idle_for(Duration::ZERO)?
        {
            return Err(io::Error::new(
                io::ErrorKind::WouldBlock,
                "Question has priority",
            ));
        }
        Ok(())
    };
    if !worker.prepare_monitor(background, &mut active)? {
        return Ok(ObservationResult::NoWork);
    }
    let status = background
        .observation
        .lock()
        .map_err(|_| io::Error::other("Observation state unavailable"))?
        .status()?;
    let event = ObservationEvent {
        scope: ObservationScope::Display {
            name: "all".to_owned(),
        },
        epoch: status.epoch,
        revision,
        observed_at: Instant::now(),
    };
    if worker.offer(background, event, false, &mut active)? {
        let result = worker
            .run_next_with_project(
                background,
                background.screen_source.as_ref(),
                project,
                &mut active,
                &mut |_| Ok(()),
            )
            .map_err(io::Error::other)?;
        if let ObservationResult::Stored(id) = result {
            debug!(id, "Screen activity stored");
        }
        return Ok(result);
    }
    Ok(ObservationResult::NoWork)
}

fn compact_activity_once(
    config: &AgentConfig,
    foreground: &ReasoningCoordinator,
) -> io::Result<Option<i64>> {
    if !config.screen_monitor_enabled.load(Ordering::Acquire)
        || !config.memory_enabled
        || !foreground.idle_for(Duration::ZERO)?
    {
        return Ok(None);
    }
    let generation = foreground.foreground_generation()?;
    let _emission = match config.emission_fence.try_lock() {
        Ok(guard) => guard,
        Err(std::sync::TryLockError::WouldBlock) => return Ok(None),
        Err(std::sync::TryLockError::Poisoned(_)) => {
            return Err(io::Error::other("Answer emission state poisoned"));
        }
    };
    let scope = ObservationScope::Display {
        name: "all".to_owned(),
    };
    let mut policy = config
        .observation
        .lock()
        .map_err(|_| io::Error::other("Observation state unavailable"))?;
    let capture = match policy.lease(&scope) {
        Ok(lease) => lease,
        Err(_) => return Ok(None),
    };
    let storage = policy.storage_lease(config.memory_enabled, false)?;
    if foreground.foreground_generation()? != generation {
        return Ok(None);
    }
    let mut engine = config
        .engine
        .lock()
        .map_err(|_| io::Error::other("Context engine lock poisoned"))?;
    let epoch = engine.authority_epoch();
    engine.compact_display_activity(&capture, &storage, epoch, &|| {
        foreground
            .foreground_generation()
            .map_or(true, |current| current != generation)
    })
}

/// The daemon owns one low-priority maintenance worker. Its pending text
/// source lives only in this thread; display episodes are grouped directly
/// from validated current-grant observations at each timer tick.
struct MaintenanceScheduler {
    stop: Arc<AtomicBool>,
    worker: Option<thread::JoinHandle<()>>,
}

impl MaintenanceScheduler {
    fn start(
        config: Arc<AgentConfig>,
        foreground: Arc<ReasoningCoordinator>,
        allow_background: bool,
        require_parallel: bool,
    ) -> io::Result<Self> {
        let stop = Arc::new(AtomicBool::new(false));
        let worker = if allow_background {
            let worker_stop = Arc::clone(&stop);
            Some(
                thread::Builder::new()
                    .name(String::from("dope-maintenance"))
                    .spawn(move || {
                        run_maintenance(config, foreground, require_parallel, worker_stop)
                    })?,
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

fn run_maintenance(
    config: Arc<AgentConfig>,
    foreground_reasoning: Arc<ReasoningCoordinator>,
    require_parallel: bool,
    stop: Arc<AtomicBool>,
) {
    let cadence = Duration::from_secs(u64::from(config.context_compaction_interval_secs));
    let mut worker = ConsolidationWorker::new();
    let mut project_knowledge = ProjectKnowledgeWorker::new();
    let mut last_authority = None;
    let mut last_observation = None;
    let mut last_foreground = None;
    let mut selection_failures: u32 = 0;
    let mut next_scan = Instant::now() + cadence;

    while !stop.load(Ordering::Acquire) {
        // Selection queues a fresh project pass immediately. Each tick spends
        // at most one bounded model unit and yields to a foreground arrival.
        if let Err(error) = project_knowledge.tick(&config, &foreground_reasoning, require_parallel)
        {
            warn!(%error, "Project documentation refresh yielded");
        }
        if Instant::now() < next_scan {
            thread::sleep(Duration::from_millis(100));
            continue;
        }
        next_scan = Instant::now() + cadence;

        let brain_lease = match config.brains.admit() {
            Ok(lease) => lease,
            Err(error) => {
                warn!(%error, "Maintenance cannot check active brain");
                worker.discard_pending();
                continue;
            }
        };
        let selected = selected_background_config(&config, &brain_lease);
        if matches!(brain_lease.id, BrainId::Project(_)) {
            // Project display episodes use that project's engine. General's
            // pending text consolidation must never follow the switch.
            worker.discard_pending();
            if foreground_reasoning.idle_for(cadence).unwrap_or(false) {
                for _ in 0..4 {
                    match compact_activity_once(&selected, &foreground_reasoning) {
                        Ok(Some(id)) => debug!(id, "Project display activity compacted"),
                        Ok(None) => break,
                        Err(error) => {
                            warn!(%error, "Project display compaction failed");
                            break;
                        }
                    }
                }
            }
            continue;
        }
        if !selected.memory_enabled {
            worker.discard_pending();
            continue;
        }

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
            let foreground = foreground_reasoning.foreground_generation()?;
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

        match foreground_reasoning.idle_for(cadence) {
            Ok(true) => {}
            Ok(false) => {
                let _ = foreground_reasoning.set_consolidation_pending(worker.queue_len());
                continue;
            }
            Err(error) => {
                warn!(%error, "Maintenance cannot read reasoning lane");
                break;
            }
        }
        // At a 15-second capture cadence, a five-minute interval can collect
        // twenty records. Four short batches keep up while checking for a new
        // question before each transaction.
        for _ in 0..4 {
            match compact_activity_once(&config, &foreground_reasoning) {
                Ok(Some(id)) => debug!(id, "Display activity compacted"),
                Ok(None) => break,
                Err(error) => {
                    warn!(%error, "Display compaction failed");
                    break;
                }
            }
        }
        if require_parallel && !crate::inference::background_parallel_ready(&config) {
            continue;
        }
        if let Err(error) = worker.offer(&config, None) {
            warn!(%error, "Maintenance could not select a direct-user source");
            selection_failures = selection_failures.saturating_add(1);
            next_scan = Instant::now() + cadence.max(background_retry_delay(selection_failures));
            continue;
        }
        selection_failures = 0;
        let _ = foreground_reasoning.set_consolidation_pending(worker.queue_len());
        let mut foreground_arrived = || {
            foreground_reasoning
                .foreground_generation()
                .map_or(true, |current| current != foreground)
        };
        if let Err(error) = worker.run_one(&config, None, &mut || Ok(()), &mut foreground_arrived) {
            warn!(%error, "Bounded maintenance unit failed");
        }
        let _ = foreground_reasoning.set_consolidation_pending(worker.queue_len());
    }
    worker.discard_pending();
    let _ = foreground_reasoning.set_consolidation_pending(0);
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
        // Screen capture has no startup grant. The desktop checkbox must
        // establish it explicitly in each daemon session.
        let config = Arc::new(settings);

        // Start the IPC server with shared configuration
        let mut ipc = IpcServer::bind(Arc::clone(&config))?;
        ipc.start_speech()?;
        // Background calls use one separate admission lane. A provider timeout
        // can settle that lane without making an arriving question unavailable;
        // the provider must advertise two concurrent slots before work starts.
        let background = Arc::new(AgentConfig {
            reasoning: Arc::new(ReasoningCoordinator::new()),
            ..config.as_ref().clone()
        });
        let mut maintenance = MaintenanceScheduler::start(
            Arc::clone(&background),
            Arc::clone(&config.reasoning),
            true,
            true,
        )?;
        let mut screen_monitor = ScreenMonitor::start(config, background)?;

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

        screen_monitor.shutdown();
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

    struct SampleDisplay;

    impl ScreenSource for SampleDisplay {
        fn identify(&self, _: u32, _: &[String]) -> io::Result<WindowIdentity> {
            Ok(display_identity())
        }

        fn capture(&self, baseline: &WindowIdentity, _: &[String]) -> io::Result<Frame> {
            Ok(Frame {
                identity: baseline.clone(),
                bytes: vec![0; 16],
                captured_at: Instant::now(),
                epoch: 0,
            })
        }
    }

    fn display_identity() -> WindowIdentity {
        WindowIdentity {
            id: 1,
            root: 1,
            parent: 1,
            instance: "fixture".into(),
            class: "fixture".into(),
            pid: 0,
            x: 0,
            y: 0,
            width: 2,
            height: 2,
            depth: 24,
            visual: 7,
        }
    }

    #[test]
    fn screen_timer_samples_only_when_enabled_and_keeps_one_ram_frame() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let (_home, mut config) = fixture_config(&listener, false);
        assert_eq!(sample_screen_once(&config).unwrap(), None);
        let mutable = Arc::get_mut(&mut config).unwrap();
        mutable
            .screen_monitor_enabled
            .store(true, Ordering::Release);
        mutable.screen_source = Arc::new(SampleDisplay);
        mutable
            .observation
            .lock()
            .unwrap()
            .enable_screen_monitor(display_identity(), false)
            .unwrap();
        assert_eq!(sample_screen_once(&config).unwrap(), Some(false));
        assert_eq!(sample_screen_once(&config).unwrap(), Some(true));
        config.observation.lock().unwrap().retry_background_sample();
        assert_eq!(sample_screen_once(&config).unwrap(), Some(false));
        assert_eq!(
            config.observation.lock().unwrap().frame_bytes_for_test(),
            Some(16)
        );
        assert!(!config.memory_path.exists());
    }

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
        let engine = Arc::new(Mutex::new(engine));
        let config = AgentConfig {
            model: "fixture-text".into(),
            endpoint: format!(
                "http://127.0.0.1:{}/v1/chat/completions",
                listener.local_addr().unwrap().port()
            ),
            stream_reasoning_effort: None,
            budget: ContextBudget::new(8192, 512, 512),
            memory_enabled: persistent,
            screen_monitor_enabled: Arc::new(AtomicBool::new(false)),
            screen_capture_interval_secs: 15,
            context_compaction_interval_secs: 1,
            memory_path: path,
            workspace_grant: None,
            terminal_grant: None,
            brains: crate::projects::selection::BrainRouter::new(Arc::clone(&engine)).unwrap(),
            engine,
            admitted_chat: None,
            admitted_turn_key: None,
            admitted_references: Vec::new(),
            private_engine: None,
            emission_fence: Arc::new(Mutex::new(())),
            reasoning: Arc::new(ReasoningCoordinator::new()),
            observation: Arc::new(Mutex::new(ObservationPolicy::new().unwrap())),
            screen_source: Arc::new(NoScreen),
            context_started: true,
            voice: VoiceConfig::default(),
        };
        (home, Arc::new(config))
    }

    #[test]
    fn background_observation_uses_selected_project_engine_and_reference() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let (home, config) = fixture_config(&listener, false);
        let private_home = home.path().join(".config");
        std::fs::create_dir(&private_home).unwrap();
        std::fs::set_permissions(&private_home, std::fs::Permissions::from_mode(0o700)).unwrap();
        let registry = crate::projects::Registry::new(private_home.join("dope-agent"));
        let root = home.path().join("workspace");
        std::fs::create_dir(&root).unwrap();
        let project = registry.create_existing("My Project", &root).unwrap();
        config
            .brains
            .select_project(&registry, &project.id)
            .unwrap();

        let lease = config.brains.admit().unwrap();
        let selected = selected_background_config(&config, &lease);
        assert!(selected.memory_enabled);
        assert!(Arc::ptr_eq(&selected.engine, &lease.engine));
        assert!(!Arc::ptr_eq(&selected.engine, &config.engine));
        assert_eq!(
            project_reference(&lease),
            Some(("My Project".into(), root.to_string_lossy().into_owned()))
        );
        selected
            .engine
            .lock()
            .unwrap()
            .commit_exchange("project only", "noted", false)
            .unwrap();
        assert!(
            config
                .engine
                .lock()
                .unwrap()
                .list_page(None)
                .unwrap()
                .0
                .is_empty()
        );
        drop(lease);
        config.brains.select_general().unwrap();
        assert!(project_reference(&config.brains.admit().unwrap()).is_none());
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
    fn daemon_maintenance_skips_general_without_persistence_and_ask_still_works() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let (_home, config) = fixture_config(&listener, false);
        config
            .engine
            .lock()
            .unwrap()
            .commit_exchange("I want to visit Kyoto", "Okay", false)
            .unwrap();
        let mut maintenance = MaintenanceScheduler::start(
            Arc::clone(&config),
            Arc::clone(&config.reasoning),
            true,
            false,
        )
        .unwrap();
        assert!(maintenance.worker.is_some());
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
        let mut maintenance = MaintenanceScheduler::start(
            Arc::clone(&config),
            Arc::clone(&config.reasoning),
            false,
            false,
        )
        .unwrap();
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
        let mut maintenance = MaintenanceScheduler::start(
            Arc::clone(&config),
            Arc::clone(&config.reasoning),
            true,
            false,
        )
        .unwrap();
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
        let mut maintenance = MaintenanceScheduler::start(
            Arc::clone(&config),
            Arc::clone(&config.reasoning),
            true,
            false,
        )
        .unwrap();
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
