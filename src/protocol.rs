use serde::{Deserialize, Serialize};

/// A client may echo this identity for stale-operation checks. Only the
/// daemon's active selection determines which engine actually handles work.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "id", rename_all = "snake_case")]
pub enum BrainId {
    General,
    Project(String),
}

/// The daemon reports this opaque identity with one selected brain. Clients
/// echo it on scoped turns so an old window cannot silently target a new chat.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatRef {
    pub id: String,
    pub epoch: i64,
}

/// A one-request owner selection of a completed turn in another chat of the
/// currently selected brain. The daemon rechecks each field in SQLite.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatTurnRef {
    pub chat_id: String,
    pub exchange_id: i64,
    pub revision: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatSummary {
    pub id: String,
    pub title: String,
    pub created_at: String,
    pub updated_at: String,
    pub archived: bool,
    pub use_saved_memory: bool,
    pub completeness: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatUsage {
    pub retained_turns: i64,
    pub turn_limit: i64,
    pub payload_bytes: i64,
    pub payload_limit_bytes: i64,
    pub active_chat_unsaved_gaps: i64,
}

/// A bounded owner-facing transcript row. The preview is display text only;
/// one-turn references and exports recheck the stable ID and revision.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatTurnSummary {
    pub chat_id: String,
    pub exchange_id: i64,
    pub revision: i64,
    /// The desktop uses this only to reconcile an in-session turn after reload.
    /// It is never rendered or included in a transcript export.
    #[serde(default)]
    pub turn_key: Option<String>,
    pub created_at: String,
    pub user_preview: String,
    pub answer_preview: String,
    pub tool_backed: bool,
}

/// Stateless preview identity. Each read and save re-renders authoritative
/// rows and compares the SHA-256, so changed sources require a new preview.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatExportTicket {
    pub brain: BrainId,
    pub brain_epoch: u64,
    pub chat_id: String,
    pub expected_chat_epoch: i64,
    pub turns: Vec<ChatTurnRef>,
    pub include_tool_backed: bool,
    pub exported_at: String,
    pub sha256: String,
    pub bytes: usize,
    pub included_turns: usize,
    pub omitted_tool_backed: usize,
    pub omitted_ineligible: usize,
    pub completeness: String,
}

/// Owner-authored learning notes. These labels never assert that a model
/// response or a file change proved mastery.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LearningKind {
    Objective,
    Exercise,
    Hint,
    Attempt,
    Unresolved,
    Preference,
    Checkpoint,
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "command", rename_all = "snake_case")]
pub enum Request {
    Ping,
    Uptime,
    ObservationStatus,
    /// Change the saved full-display permission without resetting brain selection.
    ScreenMonitorSet {
        brain: BrainId,
        epoch: u64,
        enabled: bool,
    },
    ObservationChange {
        expected_epoch: u64,
        action: ObservationAction,
    },
    Models,
    BrainStatus,
    ChatStatus,
    ChatList {
        brain: BrainId,
        epoch: u64,
        after_id: Option<String>,
        query: Option<String>,
    },
    ChatTurns {
        brain: BrainId,
        epoch: u64,
        chat_id: String,
        before_id: Option<i64>,
    },
    ChatTurnText {
        brain: BrainId,
        epoch: u64,
        chat_id: String,
        exchange_id: i64,
        revision: i64,
        offset: usize,
    },
    ChatCreate {
        brain: BrainId,
        epoch: u64,
        title: String,
    },
    ChatSelect {
        brain: BrainId,
        epoch: u64,
        chat_id: String,
        expected_chat_epoch: i64,
    },
    ChatDelete {
        brain: BrainId,
        epoch: u64,
        chat_id: String,
        expected_chat_epoch: i64,
        confirm_id: String,
    },
    ChatRename {
        brain: BrainId,
        epoch: u64,
        chat_id: String,
        expected_chat_epoch: i64,
        title: String,
    },
    ChatArchive {
        brain: BrainId,
        epoch: u64,
        chat_id: String,
        expected_chat_epoch: i64,
        archived: bool,
    },
    ChatSavedMemory {
        brain: BrainId,
        epoch: u64,
        chat_id: String,
        expected_chat_epoch: i64,
        enabled: bool,
    },
    ChatClear {
        brain: BrainId,
        epoch: u64,
        chat_id: String,
        expected_chat_epoch: i64,
    },
    ChatExportPreview {
        brain: BrainId,
        epoch: u64,
        chat_id: String,
        expected_chat_epoch: i64,
        turns: Vec<ChatTurnRef>,
        include_tool_backed: bool,
    },
    ChatExportRead {
        ticket: ChatExportTicket,
        offset: usize,
    },
    ChatExportSave {
        ticket: ChatExportTicket,
        path: String,
    },
    PrivateChatClose,
    TerminalStatus,
    TerminalChange {
        brain: BrainId,
        epoch: u64,
        enable: bool,
    },
    ProjectDocs {
        brain: BrainId,
        epoch: u64,
    },
    ProjectKnowledgeStatus {
        brain: BrainId,
        epoch: u64,
    },
    ProjectKnowledgeRefresh {
        brain: BrainId,
        epoch: u64,
    },
    /// Selection requires an exact confirmation of the canonical project root.
    ProjectSelect {
        id: String,
    },
    ProjectGeneral,
    Ask {
        prompt: String,
    },
    /// Desktop turns echo the visible brain and epoch. The daemon still owns
    /// selection and rejects a stale client before any model or memory work.
    ScopedAsk {
        brain: BrainId,
        epoch: u64,
        #[serde(default)]
        chat: Option<ChatRef>,
        /// Stable across a client retry. Older clients omit this and use the
        /// selected chat without delivery reconciliation.
        #[serde(default)]
        turn_key: Option<String>,
        #[serde(default)]
        references: Vec<ChatTurnRef>,
        prompt: String,
        read_path: Option<String>,
        write_path: Option<String>,
        model: Option<String>,
        image_path: Option<String>,
        private: bool,
    },
    ScopedAskStream {
        brain: BrainId,
        epoch: u64,
        #[serde(default)]
        chat: Option<ChatRef>,
        #[serde(default)]
        turn_key: Option<String>,
        #[serde(default)]
        references: Vec<ChatTurnRef>,
        turn_id: u64,
        prompt: String,
        read_path: Option<String>,
        write_path: Option<String>,
        model: Option<String>,
        image_path: Option<String>,
        private: bool,
    },
    AskWithFile {
        prompt: String,
        path: String,
    },
    AskWithSelection {
        prompt: String,
        read_path: Option<String>,
        write_path: Option<String>,
        #[serde(default)]
        model: Option<String>,
        #[serde(default)]
        image_path: Option<String>,
    },
    /// Explicitly isolated request. Selected paths still need their usual grants.
    PrivateAsk {
        prompt: String,
        read_path: Option<String>,
        write_path: Option<String>,
    },
    AskStream {
        turn_id: u64,
        prompt: String,
        read_path: Option<String>,
        write_path: Option<String>,
        #[serde(default)]
        model: Option<String>,
        #[serde(default)]
        image_path: Option<String>,
    },
    /// A foreground client requests one transient observation with its current
    /// daemon status epoch. Image bytes never cross this IPC boundary.
    GroundedAskStream {
        turn_id: u64,
        prompt: String,
        scope: Option<ObservationScope>,
        expected_epoch: u64,
        /// Native foreground window owned by this IPC peer.
        foreground_window: u32,
    },
    PrivateAskStream {
        turn_id: u64,
        prompt: String,
        read_path: Option<String>,
        write_path: Option<String>,
    },
    CancelTurn {
        turn_id: u64,
    },
    TurnStatus {
        turn_id: u64,
    },
    ReasoningStatus,
    SpeechStatus,
    SpeechTranscribe {
        utterance_id: u64,
        wav_bytes: u32,
    },
    SpeechSynthesize {
        turn_id: u64,
        phrase_id: u32,
        text: String,
    },
    SpeechCancel {
        kind: SpeechKind,
        id: u64,
    },
    MemoryList {
        before_id: Option<i64>,
    },
    MemoryListScoped {
        brain: BrainId,
        epoch: u64,
        before_id: Option<i64>,
    },
    MemorySearchScoped {
        brain: BrainId,
        epoch: u64,
        query: String,
    },
    MemoryInspectScoped {
        brain: BrainId,
        epoch: u64,
        id: i64,
    },
    MemoryCorrectScoped {
        brain: BrainId,
        epoch: u64,
        source_id: i64,
        expected_revision: i64,
        claim: String,
    },
    LearningRecord {
        brain: BrainId,
        epoch: u64,
        kind: LearningKind,
        source_id: i64,
        source_revision: i64,
        text: String,
    },
    MemoryDormantList {
        before_id: Option<i64>,
    },
    MemorySearch {
        query: String,
    },
    MemoryDormantSearch {
        query: String,
    },
    MemoryInspect {
        id: i64,
        target: MemoryTarget,
    },
    MemoryCorrect {
        source_id: i64,
        expected_revision: i64,
        claim: String,
    },
    MemoryDelete {
        id: i64,
    },
    MemoryDeleteScoped {
        brain: BrainId,
        epoch: u64,
        id: i64,
        expected_revision: i64,
    },
    MemoryDormantDelete {
        id: i64,
    },
    MemoryClear,
    MemoryDeleteAll {
        target: MemoryTarget,
    },
    MemoryReuse {
        id: i64,
        expected_revision: i64,
        expected_epoch: u64,
    },
    ProjectList {
        after_id: Option<String>,
    },
    ProjectCreate {
        name: String,
        root: String,
    },
    ProjectCreateNew {
        name: String,
        parent: String,
        folder: String,
    },
    ProjectRename {
        id: String,
        name: String,
    },
    ProjectRelink {
        id: String,
        root: String,
    },
    ProjectUnregister {
        id: String,
    },
    ProjectRestore {
        id: String,
    },
    ProjectDeleteBrain {
        id: String,
    },
}

/// Management metadata only. Selection and memory routing use a separate
/// daemon-owned brain identity in later Mentor tasks.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectEntry {
    pub id: String,
    pub name: String,
    pub root: String,
    pub database_path: String,
    pub active: bool,
}

/// Metadata only; documentation excerpts never cross this status response.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectDocEntry {
    pub path: String,
    pub size: u64,
    pub truncated: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MemoryTarget {
    Active,
    Dormant,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MemoryEntry {
    pub id: i64,
    pub created_at: String,
    pub user_preview: String,
    pub answer_preview: String,
    pub tool_backed: bool,
    pub source: String,
    pub source_id: Option<i64>,
    pub revision: i64,
    pub lifecycle: String,
    pub kind: String,
    pub uncertainty: String,
    pub scope: String,
    pub provenance: String,
    pub storage_consent: String,
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Response {
    Pong,
    ObservationStatus {
        status: ObservationStatus,
    },
    Models {
        configured: String,
        available: Vec<String>,
    },
    BrainStatus {
        brain: BrainId,
        name: String,
        root: Option<String>,
        epoch: u64,
        read_granted: bool,
    },
    ChatStatus {
        brain: BrainId,
        brain_epoch: u64,
        chat: ChatSummary,
        chat_epoch: i64,
        usage: ChatUsage,
        private_active: bool,
    },
    ChatCreated {
        brain: BrainId,
        brain_epoch: u64,
        chat: ChatSummary,
    },
    ChatPage {
        brain: BrainId,
        brain_epoch: u64,
        entries: Vec<ChatSummary>,
        next_after: Option<String>,
    },
    ChatTurnPage {
        brain: BrainId,
        brain_epoch: u64,
        chat_id: String,
        entries: Vec<ChatTurnSummary>,
        next_before: Option<i64>,
    },
    ChatTurnTextChunk {
        brain: BrainId,
        brain_epoch: u64,
        chat_id: String,
        exchange_id: i64,
        revision: i64,
        offset: usize,
        user_bytes: usize,
        text: String,
        next_offset: Option<usize>,
    },
    ChatExportPrepared {
        ticket: ChatExportTicket,
    },
    ChatExportChunk {
        offset: usize,
        text: String,
        next_offset: Option<usize>,
    },
    ChatExportSaved {
        path: String,
        bytes: usize,
        sha256: String,
    },
    TerminalStatus {
        brain: BrainId,
        epoch: u64,
        root: Option<String>,
        enabled: bool,
        sandbox: String,
    },
    ProjectDocs {
        brain: BrainId,
        epoch: u64,
        entries: Vec<ProjectDocEntry>,
        unavailable: usize,
        skipped: usize,
        truncated: bool,
    },
    ProjectKnowledgeStatus {
        brain: BrainId,
        epoch: u64,
        phase: String,
        processed: usize,
        pending: usize,
        error: Option<String>,
        facts: Vec<MemoryEntry>,
    },
    ProjectKnowledgeRefreshQueued {
        brain: BrainId,
        epoch: u64,
        generation: u64,
    },
    Uptime {
        seconds: u64,
        formatted: String,
    },
    Message {
        text: String,
    },
    Stream {
        turn_id: u64,
        event_id: u64,
        event: StreamEvent,
    },
    TurnStatus {
        turn_id: u64,
        state: TurnState,
    },
    ReasoningStatus {
        lane: String,
        interactive_waiting: usize,
        observation_waiting: usize,
        consolidation_waiting: usize,
        longest_wait_ms: u64,
    },
    SpeechStatus {
        configured: bool,
        backend: String,
        description: String,
        observed_reachable: Option<bool>,
        observed_loaded: Option<bool>,
        stt: SpeechRuntimeStatus,
        tts: SpeechRuntimeStatus,
    },
    SpeechTranscript {
        utterance_id: u64,
        text: String,
    },
    SpeechAudio {
        turn_id: u64,
        phrase_id: u32,
        wav_bytes: u32,
    },
    SpeechCancelled {
        kind: SpeechKind,
        id: u64,
    },
    SpeechError {
        kind: SpeechKind,
        id: u64,
        message: String,
    },
    Approval {
        id: String,
        summary: String,
    },
    MemoryPage {
        entries: Vec<MemoryEntry>,
        next_before_id: Option<i64>,
    },
    ScopedMemoryPage {
        brain: BrainId,
        epoch: u64,
        entries: Vec<MemoryEntry>,
        next_before_id: Option<i64>,
    },
    ScopedMemoryDetail {
        brain: BrainId,
        epoch: u64,
        entry: MemoryEntry,
    },
    MemoryDetail {
        entry: MemoryEntry,
    },
    MemoryDeleted {
        id: i64,
    },
    ScopedMemoryDeleted {
        brain: BrainId,
        epoch: u64,
        id: i64,
    },
    MemoryCorrected {
        source_id: i64,
        id: i64,
        revision: i64,
    },
    ScopedMemoryCorrected {
        brain: BrainId,
        epoch: u64,
        source_id: i64,
        id: i64,
        revision: i64,
    },
    LearningRecorded {
        brain: BrainId,
        epoch: u64,
        id: i64,
    },
    MemoryCleared,
    MemoryAllDeleted {
        target: MemoryTarget,
    },
    MemoryReused {
        id: i64,
    },
    ProjectPage {
        entries: Vec<ProjectEntry>,
        next_after_id: Option<String>,
        invalid_ids: Vec<String>,
    },
    ProjectChanged {
        entry: ProjectEntry,
    },
    ProjectDeleted {
        id: String,
    },
    Error {
        message: String,
    },
}

/// A scope is an owner selection, not proof that an X11 target still exists.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ObservationScope {
    Window { id: u32 },
    Display { name: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ObservationAction {
    Grant {
        scope: ObservationScope,
        excluded_apps: Vec<String>,
        seconds: u32,
    },
    Pause,
    Resume,
    Revoke,
    StoreGrant {
        scope: ObservationScope,
        seconds: u32,
    },
    StorePause,
    StoreResume,
    StoreRevoke,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ObservationPhase {
    Off,
    Armed,
    Capturing,
    SendingImage,
    Paused,
    Expired,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StoragePhase {
    Off,
    Armed,
    Paused,
    Expired,
}

/// Only the daemon's current status can authorize a capture attempt.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ObservationStatus {
    pub phase: ObservationPhase,
    pub epoch: u64,
    pub scope: Option<ObservationScope>,
    pub excluded_apps: Vec<String>,
    pub expires_in_seconds: Option<u32>,
    pub interpretation_storage_enabled: bool,
    pub storage_phase: StoragePhase,
    pub storage_scope: Option<ObservationScope>,
    pub storage_expires_in_seconds: Option<u32>,
    pub storage_grant_id: Option<String>,
    pub capture_supported: bool,
    pub capture_grant_id: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TurnState {
    Active,
    CancelRequested,
    Settled,
    Unknown,
}

#[derive(Debug, Clone, Copy, Hash, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SpeechKind {
    Transcription,
    Synthesis,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SpeechRuntimePhase {
    DisabledByUser,
    ExternalConfigured,
    Loading,
    Ready,
    Unavailable,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpeechRuntimeStatus {
    pub state: SpeechRuntimePhase,
    pub reason: Option<String>,
    pub epoch: u64,
    pub pid: Option<u32>,
}

impl SpeechRuntimeStatus {
    pub fn new(state: SpeechRuntimePhase) -> Self {
        Self {
            state,
            reason: None,
            epoch: 0,
            pid: None,
        }
    }
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum StreamEvent {
    /// Temporary Mentor thought, never part of the canonical answer.
    Provisional {
        text: String,
    },
    /// The client may use its existing acknowledgement if no thought arrived.
    ProvisionalUnavailable,
    Delta {
        text: String,
    },
    /// Only typed, payload-free observations from Rust's checked tool path.
    Activity {
        activity: TurnActivity,
    },
    /// The client must acknowledge applying this stage to its visible window
    /// before work continues; native rendering remains a separate gate.
    Observation {
        phase: ObservationPhase,
        ack_id: String,
    },
    FinalChunk {
        text: String,
    },
    Complete,
    Error {
        message: String,
    },
}

/// UI work summaries must never carry model text, arguments, results or paths.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TurnActivity {
    ModelRequest,
    RejectedCall,
    Tool {
        tool: ActivityTool,
        phase: ToolPhase,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActivityTool {
    Read,
    Inspect,
    Open,
    Write,
    WorkspaceRead,
    WorkspaceList,
    RustDocs,
    Diagnostic,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ToolPhase {
    Proposed,
    AwaitingApproval,
    Approved,
    NotApproved,
    Started,
    Succeeded,
    Failed,
    Rejected,
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Decision {
    pub id: String,
    pub approve: bool,
}

#[cfg(test)]
mod tests {
    use super::{
        MemoryEntry, Request, Response, SpeechKind, SpeechRuntimePhase, SpeechRuntimeStatus,
        StreamEvent, TurnState,
    };

    #[test]
    fn requests_round_trip() {
        for request in [
            Request::Ping,
            Request::Uptime,
            Request::Models,
            Request::Ask {
                prompt: "Hello".into(),
            },
            Request::AskWithFile {
                prompt: "Explain this file".into(),
                path: "/tmp/example.txt".into(),
            },
            Request::AskWithSelection {
                prompt: "Summarize and save".into(),
                read_path: Some("/tmp/source.txt".into()),
                write_path: Some("/tmp/summary.md".into()),
                model: Some("test-model".into()),
                image_path: None,
            },
            Request::PrivateAsk {
                prompt: "Only this turn".into(),
                read_path: None,
                write_path: None,
            },
            Request::AskStream {
                turn_id: 9,
                prompt: "Say hello".into(),
                read_path: None,
                write_path: None,
                model: None,
                image_path: None,
            },
            Request::PrivateAskStream {
                turn_id: 10,
                prompt: "Say privately".into(),
                read_path: None,
                write_path: None,
            },
            Request::CancelTurn { turn_id: 9 },
            Request::TurnStatus { turn_id: 9 },
            Request::SpeechStatus,
            Request::SpeechTranscribe {
                utterance_id: 7,
                wav_bytes: 44,
            },
            Request::SpeechSynthesize {
                turn_id: 9,
                phrase_id: 1,
                text: "Hi".into(),
            },
            Request::SpeechCancel {
                kind: SpeechKind::Synthesis,
                id: 9,
            },
            Request::MemoryList {
                before_id: Some(21),
            },
            Request::MemorySearch {
                query: "hello".into(),
            },
            Request::MemoryCorrect {
                source_id: 21,
                expected_revision: 1,
                claim: "updated".into(),
            },
            Request::MemoryDelete { id: 21 },
        ] {
            let json = serde_json::to_vec(&request).unwrap();
            assert_eq!(serde_json::from_slice::<Request>(&json).unwrap(), request);
        }
    }

    #[test]
    fn responses_round_trip() {
        for response in [
            Response::Pong,
            Response::Uptime {
                seconds: 42,
                formatted: "42 seconds".into(),
            },
            Response::Message {
                text: "hello 🌿".into(),
            },
            Response::Stream {
                turn_id: 9,
                event_id: 1,
                event: StreamEvent::Delta { text: "Hi".into() },
            },
            Response::TurnStatus {
                turn_id: 9,
                state: TurnState::CancelRequested,
            },
            Response::SpeechStatus {
                configured: true,
                backend: "voice-lab".into(),
                description: "configured".into(),
                observed_reachable: None,
                observed_loaded: None,
                stt: SpeechRuntimeStatus::new(SpeechRuntimePhase::ExternalConfigured),
                tts: SpeechRuntimeStatus::new(SpeechRuntimePhase::ExternalConfigured),
            },
            Response::SpeechTranscript {
                utterance_id: 7,
                text: "Hi".into(),
            },
            Response::SpeechAudio {
                turn_id: 9,
                phrase_id: 1,
                wav_bytes: 44,
            },
            Response::SpeechCancelled {
                kind: SpeechKind::Synthesis,
                id: 9,
            },
            Response::SpeechError {
                kind: SpeechKind::Synthesis,
                id: 9,
                message: "stopped".into(),
            },
            Response::Approval {
                id: "one-use".into(),
                summary: "Open website: https://example.com".into(),
            },
            Response::MemoryPage {
                entries: vec![MemoryEntry {
                    id: 21,
                    created_at: "2026-12-12T00:00:00Z".into(),
                    user_preview: "hello".into(),
                    answer_preview: "world".into(),
                    tool_backed: false,
                    source: "user_turn".into(),
                    source_id: None,
                    revision: 1,
                    lifecycle: "active".into(),
                    kind: "exchange".into(),
                    uncertainty: "direct_user".into(),
                    scope: "normal".into(),
                    provenance: "User-authored request".into(),
                    storage_consent: "off".into(),
                }],
                next_before_id: None,
            },
            Response::MemoryDeleted { id: 21 },
            Response::MemoryCorrected {
                source_id: 21,
                id: 22,
                revision: 2,
            },
            Response::Error {
                message: "bad request".into(),
            },
        ] {
            let json = serde_json::to_vec(&response).unwrap();
            assert_eq!(serde_json::from_slice::<Response>(&json).unwrap(), response);
        }
    }
}
