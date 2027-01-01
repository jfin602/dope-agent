use crate::protocol::{
    BrainId, MemoryTarget, ObservationAction, ObservationScope, ObservationStatus, Request,
    Response,
};
use std::io::{self, BufRead, IsTerminal, Write};
use std::process::ExitCode;

/// Live capture and storage grants require a person at a terminal. A piped
/// answer must never turn a consent request into a scripted background grant.
fn confirm_live_grant(summary: &str, terminal: bool, input: &mut dyn BufRead) -> io::Result<bool> {
    if !terminal {
        eprintln!(
            "Screen and interpretation-storage grants require an interactive terminal confirmation."
        );
        return Ok(false);
    }
    eprint!("{summary}? Type yes to confirm: ");
    io::stderr().flush()?;
    let mut answer = String::new();
    Ok(input.read_line(&mut answer)? > 0 && answer.trim() == "yes")
}

pub fn ipc_action(request: Request) -> ExitCode {
    let memory_approval = match &request {
        Request::MemoryDelete { id } => Some(format!("Forget context document #{id}")),
        Request::MemoryDormantDelete { id } => Some(format!("Forget dormant context document #{id}")),
        Request::MemoryClear => Some("Clear active working context; stored documents remain available for explicit topic recall".into()),
        Request::MemoryDeleteAll { target: MemoryTarget::Active } => Some("Delete all active context documents and indexes".into()),
        Request::MemoryDeleteAll { target: MemoryTarget::Dormant } => Some("Delete all dormant memory.db documents and indexes".into()),
        _ => None,
    };
    let reuse_prefix = match &request {
        Request::MemoryReuse {
            id,
            expected_revision,
            ..
        } => Some(format!(
            "Select prior uncertain observation #{id} r{expected_revision}; Captured "
        )),
        _ => None,
    };
    let observation_grant = matches!(
        &request,
        Request::ObservationChange {
            action: ObservationAction::Grant { .. } | ObservationAction::StoreGrant { .. },
            ..
        }
    );
    let project_confirmation = matches!(
        &request,
        Request::ProjectCreate { .. }
            | Request::ProjectCreateNew { .. }
            | Request::ProjectRelink { .. }
            | Request::ProjectUnregister { .. }
            | Request::ProjectDeleteBrain { .. }
            | Request::MemoryDeleteScoped { .. }
            | Request::TerminalChange { enable: true, .. }
    );
    match crate::ipc::request_with_approval(&request, &mut |_, summary| {
        if project_confirmation {
            if !io::stdin().is_terminal() {
                eprintln!(
                    "Project creation, re-link and removal require an interactive terminal confirmation."
                );
                return Ok(false);
            }
            eprint!("{summary}? Type yes to confirm: ");
            io::stderr().flush()?;
            let mut answer = String::new();
            return Ok(io::stdin().read_line(&mut answer)? > 0 && answer.trim() == "yes");
        }
        if let Some(expected) = &memory_approval {
            if summary != expected || !io::stdin().is_terminal() {
                eprintln!("Changing stored context requires an interactive terminal confirmation.");
                return Ok(false);
            }
            eprint!("{summary}? Type yes to confirm: ");
            io::stderr().flush()?;
            let mut answer = String::new();
            return Ok(io::stdin().read_line(&mut answer)? > 0 && answer.trim() == "yes");
        }
        if let Some(prefix) = &reuse_prefix {
            if !summary.starts_with(prefix) || !io::stdin().is_terminal() {
                eprintln!(
                    "Prior observation selection requires an interactive terminal confirmation."
                );
                return Ok(false);
            }
            eprint!("{summary}? Type yes to confirm: ");
            io::stderr().flush()?;
            let mut answer = String::new();
            return Ok(io::stdin().read_line(&mut answer)? > 0 && answer.trim() == "yes");
        }
        if observation_grant {
            return confirm_live_grant(summary, io::stdin().is_terminal(), &mut io::stdin().lock());
        }
        println!("\nDope Agent proposes:\n{summary}\nApprove this action once? [y/N] ");
        io::stdout().flush()?;
        let mut answer = String::new();
        io::stdin().read_line(&mut answer)?;
        Ok(answer.trim().eq_ignore_ascii_case("y"))
    }) {
        Ok(Response::Pong) => {
            println!("pong");
            ExitCode::SUCCESS
        }

        Ok(Response::Uptime { formatted, .. }) => {
            println!("Agent uptime: {formatted}");
            ExitCode::SUCCESS
        }

        Ok(Response::Message { text }) => {
            println!("{text}");
            ExitCode::SUCCESS
        }

        Ok(Response::ChatStatus {
            brain,
            brain_epoch,
            chat,
            chat_epoch,
            usage,
            private_active,
        }) => {
            println!(
                "Chat {}: {} ({brain:?}, brain epoch {brain_epoch}, chat epoch {chat_epoch}; {}, {}, saved memory {}; {}/{} turns, {}/{} payload bytes, {} unsaved gaps)",
                chat.id,
                chat.title,
                chat.completeness,
                if chat.archived {
                    "archived"
                } else {
                    "unarchived"
                },
                if chat.use_saved_memory { "on" } else { "off" },
                usage.retained_turns,
                usage.turn_limit,
                usage.payload_bytes,
                usage.payload_limit_bytes,
                usage.active_chat_unsaved_gaps
            );
            if private_active {
                println!("Private RAM chat is active");
            }
            ExitCode::SUCCESS
        }

        Ok(Response::ChatCreated {
            brain,
            brain_epoch,
            chat,
        }) => {
            println!(
                "Created chat {}: {} ({brain:?}, brain epoch {brain_epoch})",
                chat.id, chat.title
            );
            ExitCode::SUCCESS
        }

        Ok(Response::ChatPage {
            entries,
            next_after,
            ..
        }) => {
            for chat in entries {
                println!(
                    "{}  {}  [{}{}]",
                    chat.id,
                    chat.title,
                    chat.completeness,
                    if chat.archived { ", archived" } else { "" }
                );
            }
            if let Some(cursor) = next_after {
                println!("More chats: dope-agent chat list {cursor}");
            }
            ExitCode::SUCCESS
        }

        Ok(Response::ChatTurnPage {
            entries,
            next_before,
            ..
        }) => {
            for turn in entries {
                println!(
                    "{}:{}  {}  User: {}  Assistant: {}{}",
                    turn.exchange_id,
                    turn.revision,
                    turn.created_at,
                    turn.user_preview,
                    turn.answer_preview,
                    if turn.tool_backed {
                        " [tool-backed]"
                    } else {
                        ""
                    }
                );
            }
            if let Some(cursor) = next_before {
                println!("More turns before ID {cursor}");
            }
            ExitCode::SUCCESS
        }

        Ok(Response::ChatExportPrepared { ticket }) => {
            println!(
                "Export preview ready: {} bytes, SHA-256 {}, {} included turns",
                ticket.bytes, ticket.sha256, ticket.included_turns
            );
            ExitCode::SUCCESS
        }
        Ok(Response::ChatExportChunk { text, .. }) => {
            print!("{text}");
            ExitCode::SUCCESS
        }
        Ok(Response::ChatExportSaved {
            path,
            bytes,
            sha256,
        }) => {
            println!("Saved {bytes} bytes to {path} (SHA-256 {sha256})");
            ExitCode::SUCCESS
        }

        Ok(Response::ObservationStatus { status }) => {
            println!("{}", observation_status_text(&status));
            ExitCode::SUCCESS
        }

        Ok(Response::ReasoningStatus {
            lane,
            interactive_waiting,
            observation_waiting,
            consolidation_waiting,
            longest_wait_ms,
        }) => {
            println!(
                "Reasoning: {lane}; waiting: {interactive_waiting} interactive, {observation_waiting} observation, {consolidation_waiting} consolidation; longest wait: {longest_wait_ms} ms"
            );
            if lane == "settling" {
                println!(
                    "Blocked: provider completion is unverified; no automatic recovery is available"
                );
            }
            ExitCode::SUCCESS
        }

        Ok(Response::MemoryPage {
            entries,
            next_before_id,
        }) => {
            if entries.is_empty() {
                println!("No context documents on this page.");
            }
            for entry in entries {
                println!(
                    "#{}  {}  {} ({}) r{} {}{}{}\n  Text: {}\n  Answer: {}\n  Scope: {}; uncertainty: {}; storage: {}\n  Origin: {}",
                    entry.id,
                    entry.created_at,
                    entry.source,
                    entry.kind,
                    entry.revision,
                    entry.lifecycle,
                    if entry.tool_backed {
                        "  [tool-backed]"
                    } else {
                        ""
                    },
                    entry
                        .source_id
                        .map_or_else(String::new, |id| format!("  corrects #{id}")),
                    entry.user_preview,
                    entry.answer_preview,
                    entry.scope,
                    entry.uncertainty,
                    entry.storage_consent,
                    entry.provenance,
                );
            }
            if let Some(id) = next_before_id {
                let target = if matches!(request, Request::MemoryDormantList { .. }) {
                    "dormant list"
                } else {
                    "list"
                };
                println!("More: dope-agent memory {target} {id}");
            }
            ExitCode::SUCCESS
        }

        Ok(Response::MemoryDetail { entry }) => {
            println!(
                "#{} {} r{} {} ({})\n  Text: {}\n  Scope: {}; uncertainty: {}; storage: {}\n  Origin: {}",
                entry.id,
                entry.kind,
                entry.revision,
                entry.lifecycle,
                entry.created_at,
                entry.user_preview,
                entry.scope,
                entry.uncertainty,
                entry.storage_consent,
                entry.provenance
            );
            ExitCode::SUCCESS
        }

        Ok(Response::MemoryCleared) => {
            println!(
                "Cleared active working context. Stored documents remain available for explicit topic recall."
            );
            ExitCode::SUCCESS
        }

        Ok(Response::MemoryAllDeleted { target }) => {
            println!(
                "Deleted all {target:?} context documents and indexes. SQLite backups and filesystem remnants may retain old bytes."
            );
            ExitCode::SUCCESS
        }

        Ok(Response::MemoryReused { id }) => {
            println!(
                "Selected uncertain observation #{id} for this live grant. Its original origin remains unchanged."
            );
            ExitCode::SUCCESS
        }

        Ok(Response::MemoryDeleted { id }) => {
            println!(
                "Forgot context document #{id}. SQLite deletion does not erase backups or filesystem remnants."
            );
            ExitCode::SUCCESS
        }

        Ok(Response::MemoryCorrected {
            source_id,
            id,
            revision,
        }) => {
            println!("Correction #{id} (revision {revision}) supersedes #{source_id}.");
            ExitCode::SUCCESS
        }

        Ok(Response::ProjectPage {
            entries,
            next_after_id,
            invalid_ids,
        }) => {
            if entries.is_empty() {
                println!("No projects on this page.");
            }
            for entry in entries {
                println!(
                    "{}  {}{}\n  Root: {}\n  Private brain: {}",
                    entry.id,
                    entry.name,
                    if entry.active { "" } else { " [unregistered]" },
                    entry.root,
                    entry.database_path
                );
            }
            for id in invalid_ids {
                eprintln!("Project entry {id} is invalid and cannot be selected.");
            }
            if let Some(id) = next_after_id {
                println!("More: dope-agent project list {id}");
            }
            ExitCode::SUCCESS
        }

        Ok(Response::ProjectChanged { entry }) => {
            println!(
                "Project {}: {}{}\n  Root: {}\n  Private brain: {}",
                entry.id,
                entry.name,
                if entry.active { "" } else { " [unregistered]" },
                entry.root,
                entry.database_path
            );
            ExitCode::SUCCESS
        }

        Ok(Response::ProjectDeleted { id }) => {
            println!(
                "Deleted private brain for project {id}. Its source folder remains. Backups may retain old records."
            );
            ExitCode::SUCCESS
        }

        Ok(Response::BrainStatus {
            brain,
            name,
            root,
            epoch,
            read_granted,
        }) => {
            println!(
                "{name} ({brain:?}), epoch {epoch}, folder read: {}",
                if read_granted { "granted" } else { "off" }
            );
            if let Some(root) = root {
                println!("Root: {root}");
            }
            if read_granted {
                match crate::ipc::request_with_approval(&Request::TerminalStatus, &mut |_, _| {
                    Ok(false)
                }) {
                    Ok(Response::TerminalStatus {
                        brain: current,
                        epoch: current_epoch,
                        enabled,
                        sandbox,
                        ..
                    }) if current == brain && current_epoch == epoch => {
                        println!(
                            "Terminal Diagnostics: {}; sandbox: {sandbox}",
                            if enabled { "on" } else { "off" }
                        );
                    }
                    _ => println!("Terminal Diagnostics: status changed; refresh project status"),
                }
            }
            ExitCode::SUCCESS
        }

        Ok(Response::TerminalStatus {
            brain,
            epoch,
            root,
            enabled,
            sandbox,
        }) => {
            println!(
                "Terminal Diagnostics: {} for {brain:?}, epoch {epoch}; sandbox: {sandbox}",
                if enabled { "on" } else { "off" }
            );
            if let Some(root) = root {
                println!("Root: {root}");
            }
            ExitCode::SUCCESS
        }

        Ok(Response::ProjectDocs {
            brain,
            epoch,
            entries,
            unavailable,
            skipped,
            truncated,
        }) => {
            println!("Documentation for {brain:?}, epoch {epoch}:");
            for entry in entries {
                println!(
                    "  {} ({} bytes{})",
                    entry.path,
                    entry.size,
                    if entry.truncated {
                        ", excerpt truncated"
                    } else {
                        ""
                    }
                );
            }
            println!(
                "Unavailable: {unavailable}; skipped: {skipped}; coverage: {}",
                if truncated {
                    "partial"
                } else {
                    "bounded complete"
                }
            );
            ExitCode::SUCCESS
        }

        Ok(Response::ProjectKnowledgeStatus {
            brain,
            epoch,
            phase,
            processed,
            pending,
            error,
            facts,
        }) => {
            println!(
                "Project knowledge for {brain:?}, epoch {epoch}: {phase}; processed {processed}; pending {pending}"
            );
            if let Some(error) = error {
                println!("Refresh error: {error}");
            }
            for fact in facts {
                println!(
                    "  #{} r{} {} [{}] {}",
                    fact.id, fact.revision, fact.user_preview, fact.uncertainty, fact.provenance
                );
            }
            ExitCode::SUCCESS
        }
        Ok(Response::ProjectKnowledgeRefreshQueued {
            brain,
            epoch,
            generation,
        }) => {
            println!("Refresh queued for {brain:?}, epoch {epoch}, generation {generation}.");
            ExitCode::SUCCESS
        }

        Ok(Response::ScopedMemoryPage {
            brain,
            epoch,
            entries,
            next_before_id,
        }) => {
            println!("Memory for {brain:?} at epoch {epoch}:");
            for entry in entries {
                println!("#{}  {}", entry.id, entry.user_preview);
            }
            if let Some(id) = next_before_id {
                println!("More before #{id}");
            }
            ExitCode::SUCCESS
        }

        Ok(Response::ScopedMemoryDeleted { brain, epoch, id }) => {
            println!("Forgot document #{id} in {brain:?} at epoch {epoch}.");
            ExitCode::SUCCESS
        }

        Ok(Response::ScopedMemoryDetail {
            brain,
            epoch,
            entry,
        }) => {
            println!("Memory for {brain:?} at epoch {epoch}:");
            println!(
                "#{}, revision {}, {}: {}",
                entry.id, entry.revision, entry.kind, entry.user_preview
            );
            println!("Provenance: {}", entry.provenance);
            ExitCode::SUCCESS
        }

        Ok(Response::ScopedMemoryCorrected {
            brain,
            epoch,
            source_id,
            id,
            revision,
        }) => {
            println!(
                "Correction #{id} (revision {revision}) supersedes #{source_id} in {brain:?} at epoch {epoch}."
            );
            ExitCode::SUCCESS
        }

        Ok(Response::LearningRecorded { brain, epoch, id }) => {
            println!("Saved owner learning note #{id} in {brain:?} at epoch {epoch}.");
            ExitCode::SUCCESS
        }

        Ok(
            Response::Approval { .. }
            | Response::Stream { .. }
            | Response::TurnStatus { .. }
            | Response::SpeechStatus { .. }
            | Response::SpeechTranscript { .. }
            | Response::SpeechAudio { .. }
            | Response::SpeechCancelled { .. }
            | Response::SpeechError { .. }
            | Response::Models { .. }
            | Response::ChatTurnTextChunk { .. },
        ) => ExitCode::FAILURE,

        Ok(Response::Error { message }) => {
            eprintln!("Agent error: {message}");
            ExitCode::FAILURE
        }

        Err(error) => {
            eprintln!("Could not contact Dope Agent: {error}");
            ExitCode::FAILURE
        }
    }
}

pub(crate) fn observation_status_text(status: &ObservationStatus) -> String {
    let scope = match &status.scope {
        Some(ObservationScope::Window { id }) => format!("window #{id}"),
        Some(ObservationScope::Display { name }) => format!("display {name}"),
        None => "none".to_owned(),
    };
    let excluded = if status.excluded_apps.is_empty() {
        "none".to_owned()
    } else {
        status.excluded_apps.join(", ")
    };
    format!(
        "Screen capture: {:?}; scope: {scope}; excluded apps: {excluded}; expires in: {}; capture supported: {}; epoch: {}\nInterpretation storage consent: {:?}; expires in: {}; durable writes require memory in the active brain. Pause/revoke capture stops new capture and normal screen-derived recall; stop storage consent stops future derived writes and normal recall; Forget deletes retained records. Existing records remain inspectable until deleted.",
        status.phase,
        status.expires_in_seconds.map_or_else(
            || "none".into(),
            |seconds| {
                if seconds == 0 {
                    "under 1 second".into()
                } else {
                    format!("{seconds} seconds")
                }
            }
        ),
        status.capture_supported,
        status.epoch,
        status.storage_phase,
        status
            .storage_expires_in_seconds
            .map_or_else(|| "none".into(), |seconds| format!("{seconds} seconds"))
    )
}

/// Read the current daemon epoch once; a concurrent change fails instead of retrying consent.
pub(crate) fn observation_action(action: ObservationAction) -> ExitCode {
    let status =
        crate::ipc::request_with_approval(&Request::ObservationStatus, &mut |_, _| Ok(false));
    let Ok(Response::ObservationStatus { status }) = status else {
        eprintln!("Could not read current screen observation status.");
        return ExitCode::FAILURE;
    };
    ipc_action(Request::ObservationChange {
        expected_epoch: status.epoch,
        action,
    })
}

pub fn memory_delete(id: i64) -> ExitCode {
    ipc_action(Request::MemoryDelete { id })
}

/// Capture one visible project scope for a CLI operation. The daemon checks
/// this ID and epoch again after admission, so a concurrent switch fails.
pub(crate) fn project_scoped_action(
    request: impl FnOnce(crate::protocol::BrainId, u64) -> Request,
) -> ExitCode {
    let status = crate::ipc::request_with_approval(&Request::BrainStatus, &mut |_, _| Ok(false));
    let Ok(Response::BrainStatus {
        brain: crate::protocol::BrainId::Project(id),
        epoch,
        ..
    }) = status
    else {
        eprintln!("Select a project before using this project operation.");
        return ExitCode::FAILURE;
    };
    ipc_action(request(crate::protocol::BrainId::Project(id), epoch))
}

pub fn memory_reuse(id: i64, expected_revision: i64) -> ExitCode {
    let status =
        crate::ipc::request_with_approval(&Request::ObservationStatus, &mut |_, _| Ok(false));
    let Ok(Response::ObservationStatus { status }) = status else {
        eprintln!("Could not read the current screen and storage grants.");
        return ExitCode::FAILURE;
    };
    ipc_action(Request::MemoryReuse {
        id,
        expected_revision,
        expected_epoch: status.epoch,
    })
}

pub fn version() {
    println!("Dope Agent v{}", env!("CARGO_PKG_VERSION"));
}

/// Build every owner chat command from a fresh daemon status. The echoed
/// brain and chat epochs prevent a second client from retargeting it.
pub fn chat_action(args: &[String]) -> ExitCode {
    let status = crate::ipc::request_with_approval(&Request::ChatStatus, &mut |_, _| Ok(false));
    let (brain, epoch, chat, chat_epoch) = match status {
        Ok(Response::ChatStatus {
            brain,
            brain_epoch,
            chat,
            chat_epoch,
            ..
        }) => (brain, brain_epoch, chat, chat_epoch),
        Ok(Response::Error { message }) => {
            eprintln!("{message}");
            return ExitCode::FAILURE;
        }
        Ok(other) => {
            eprintln!("Unexpected chat status: {other:?}");
            return ExitCode::FAILURE;
        }
        Err(error) => {
            eprintln!("Could not contact Dope Agent: {error}");
            return ExitCode::FAILURE;
        }
    };
    if args
        .first()
        .is_some_and(|action| action == "export-preview" || action == "export-save")
    {
        return chat_export_action(args, brain, epoch, chat_epoch);
    }
    let request = match args {
        [action] if action == "status" => Request::ChatStatus,
        [action] if action == "list" => Request::ChatList {
            brain,
            epoch,
            after_id: None,
            query: None,
        },
        [action, after] if action == "list" => Request::ChatList {
            brain,
            epoch,
            after_id: Some(after.clone()),
            query: None,
        },
        [action, words @ ..] if action == "search" && !words.is_empty() => Request::ChatList {
            brain,
            epoch,
            after_id: None,
            query: Some(words.join(" ")),
        },
        [action, id] if action == "turns" => Request::ChatTurns {
            brain,
            epoch,
            chat_id: id.clone(),
            before_id: None,
        },
        [action, id, raw_before] if action == "turns" => {
            let Ok(before_id) = raw_before.parse::<i64>() else {
                eprintln!("Turn cursor must be a positive ID.");
                return ExitCode::FAILURE;
            };
            Request::ChatTurns {
                brain,
                epoch,
                chat_id: id.clone(),
                before_id: Some(before_id),
            }
        }
        [action, words @ ..] if action == "new" && !words.is_empty() => Request::ChatCreate {
            brain,
            epoch,
            title: words.join(" "),
        },
        [action, id] if action == "select" => Request::ChatSelect {
            brain,
            epoch,
            chat_id: id.clone(),
            expected_chat_epoch: chat_epoch,
        },
        [action, words @ ..] if action == "rename" && !words.is_empty() => Request::ChatRename {
            brain,
            epoch,
            chat_id: chat.id,
            expected_chat_epoch: chat_epoch,
            title: words.join(" "),
        },
        [action] if action == "archive" || action == "unarchive" => Request::ChatArchive {
            brain,
            epoch,
            chat_id: chat.id,
            expected_chat_epoch: chat_epoch,
            archived: action == "archive",
        },
        [action, id] if action == "delete" => Request::ChatDelete {
            brain,
            epoch,
            chat_id: id.clone(),
            expected_chat_epoch: chat_epoch,
            confirm_id: id.clone(),
        },
        [action] if action == "clear" => Request::ChatClear {
            brain,
            epoch,
            chat_id: chat.id,
            expected_chat_epoch: chat_epoch,
        },
        [action, state] if action == "memory" && (state == "on" || state == "off") => {
            Request::ChatSavedMemory {
                brain,
                epoch,
                chat_id: chat.id,
                expected_chat_epoch: chat_epoch,
                enabled: state == "on",
            }
        }
        [action] if action == "private-close" => Request::PrivateChatClose,
        [action, source_chat, raw_id, raw_revision, words @ ..]
            if action == "ask-with" && !words.is_empty() =>
        {
            let (Ok(exchange_id), Ok(revision)) =
                (raw_id.parse::<i64>(), raw_revision.parse::<i64>())
            else {
                eprintln!("Turn ID and revision must be positive integers.");
                return ExitCode::FAILURE;
            };
            Request::ScopedAsk {
                brain,
                epoch,
                chat: Some(crate::protocol::ChatRef {
                    id: chat.id,
                    epoch: chat_epoch,
                }),
                turn_key: None,
                references: vec![crate::protocol::ChatTurnRef {
                    chat_id: source_chat.clone(),
                    exchange_id,
                    revision,
                }],
                prompt: words.join(" "),
                read_path: None,
                write_path: None,
                model: None,
                image_path: None,
                private: false,
            }
        }
        _ => {
            eprintln!(
                "Usage: chat status|list [after-id]|search <query>|turns <chat-id> [before-id]|new <title>|select <id>|rename <title>|archive|unarchive|delete <active-id>|clear|memory on|off|private-close|ask-with <chat-id> <turn-id> <revision> <prompt>|export-preview <chat-id> [id:revision ...] [--include-tools]|export-save <chat-id> <path> [id:revision ...] [--include-tools]"
            );
            return ExitCode::FAILURE;
        }
    };
    ipc_action(request)
}

/// CLI Save prints the exact preview first and requires an interactive
/// confirmation. The daemon still rechecks every source and the preview hash.
fn chat_export_action(args: &[String], brain: BrainId, epoch: u64, chat_epoch: i64) -> ExitCode {
    let save = args[0] == "export-save";
    let minimum = if save { 3 } else { 2 };
    if args.len() < minimum {
        eprintln!(
            "Usage: chat export-preview <chat-id> [id:revision ...] [--include-tools] | chat export-save <chat-id> <absolute.md> [id:revision ...] [--include-tools]"
        );
        return ExitCode::FAILURE;
    }
    let chat_id = args[1].clone();
    let path = save.then(|| args[2].clone());
    let raw_turns = &args[minimum..];
    let include_tool_backed = raw_turns
        .last()
        .is_some_and(|part| part == "--include-tools");
    let raw_turns = if include_tool_backed {
        &raw_turns[..raw_turns.len() - 1]
    } else {
        raw_turns
    };
    if raw_turns.len() > 16 {
        eprintln!("Select at most 16 turns for one export.");
        return ExitCode::FAILURE;
    }
    let mut turns = Vec::new();
    for raw in raw_turns {
        let Some((id, revision)) = raw.split_once(':') else {
            eprintln!("Use exact turn IDs as id:revision from chat turns.");
            return ExitCode::FAILURE;
        };
        let (Ok(exchange_id), Ok(revision)) = (id.parse::<i64>(), revision.parse::<i64>()) else {
            eprintln!("Use exact positive turn IDs and revisions.");
            return ExitCode::FAILURE;
        };
        turns.push(crate::protocol::ChatTurnRef {
            chat_id: chat_id.clone(),
            exchange_id,
            revision,
        });
    }
    let response = crate::ipc::request_with_approval(
        &Request::ChatExportPreview {
            brain,
            epoch,
            chat_id,
            expected_chat_epoch: chat_epoch,
            turns,
            include_tool_backed,
        },
        &mut |_, _| Ok(false),
    );
    let ticket = match response {
        Ok(Response::ChatExportPrepared { ticket }) => ticket,
        Ok(Response::Error { message }) => {
            eprintln!("{message}");
            return ExitCode::FAILURE;
        }
        Ok(other) => {
            eprintln!("Unexpected export preview: {other:?}");
            return ExitCode::FAILURE;
        }
        Err(error) => {
            eprintln!("Could not preview export: {error}");
            return ExitCode::FAILURE;
        }
    };
    let mut markdown = String::with_capacity(ticket.bytes);
    let mut offset = 0;
    loop {
        let response = crate::ipc::request_with_approval(
            &Request::ChatExportRead {
                ticket: ticket.clone(),
                offset,
            },
            &mut |_, _| Ok(false),
        );
        match response {
            Ok(Response::ChatExportChunk {
                offset: returned,
                text,
                next_offset,
            }) if returned == offset => {
                markdown.push_str(&text);
                match next_offset {
                    Some(next) if next > offset => offset = next,
                    None => break,
                    _ => {
                        eprintln!("Invalid export preview chunk");
                        return ExitCode::FAILURE;
                    }
                }
            }
            Ok(Response::Error { message }) => {
                eprintln!("{message}");
                return ExitCode::FAILURE;
            }
            Ok(other) => {
                eprintln!("Unexpected export chunk: {other:?}");
                return ExitCode::FAILURE;
            }
            Err(error) => {
                eprintln!("Could not read export preview: {error}");
                return ExitCode::FAILURE;
            }
        }
    }
    use sha2::{Digest, Sha256};
    if markdown.len() != ticket.bytes
        || format!("{:x}", Sha256::digest(markdown.as_bytes())) != ticket.sha256
    {
        eprintln!("Export preview changed; preview again.");
        return ExitCode::FAILURE;
    }
    print!("{markdown}");
    if !save {
        return ExitCode::SUCCESS;
    }
    let path = path.expect("save path checked above");
    if !io::stdin().is_terminal() {
        eprintln!("Interactive review is required before saving an export.");
        return ExitCode::FAILURE;
    }
    println!("\nSave this exact preview to {path}? Type yes to continue:");
    let mut answer = String::new();
    if io::stdin().read_line(&mut answer).is_err() || answer.trim() != "yes" {
        eprintln!("Export was not saved.");
        return ExitCode::FAILURE;
    }
    ipc_action(Request::ChatExportSave { ticket, path })
}

pub fn help() {
    println!(
        "{}",
        concat!(
            "Dope Agent Commands:\n\n",
            "run      Run the agent in the foreground\n",
            "desktop  Open the Slint desktop client\n",
            "ask      Ask the agent a question\n",
            "ask --file <path> <message>  Ask about a selected file\n",
            "ask --private <message>      Continue an isolated RAM chat until close or switch\n",
            "chat status|list|search|turns|new|select|rename|archive|unarchive|delete|clear|memory|private-close|ask-with  Manage the selected brain's chats\n",
            "chat export-preview|export-save  Review selected completed turns as Markdown, then save to a chosen .md path\n",
            "memory list [before-id]  Show bounded context previews\n",
            "memory search <query>    Search active context, including uncertain records\n",
            "memory inspect <id>     Show source, scope, uncertainty and provenance\n",
            "memory correct <id> <revision> <claim>  Correct a source document\n",
            "memory delete <id>     Forget a document and dependent records (confirmation required)\n",
            "memory clear           Clear implicit recent context; explicit topic recall can still find stored records\n",
            "memory delete-all      Delete all documents and indexes in the active store\n",
            "memory reuse <id> <revision>  Explicitly select one prior uncertain observation under current grants\n",
            "memory dormant list|search|inspect|delete|delete-all  Inspect or delete an existing memory.db while persistence is off\n",
            "project status|list|create|create-new|select|general  Manage the active project brain\n",
            "project rename|relink|unregister|restore|delete-brain  Manage registered projects\n",
            "project memory|learn  Inspect private memory and record owner learning notes\n",
            "project terminal status|enable|revoke  Manage separate sandbox diagnostic permission\n",
            "project docs            Map bounded eligible project documentation\n",
            "voice status            Show configured local speech capability\n",
            "voice probe <wav>       Probe STT/TTS without microphone or playback\n",
            "observe status         Show live screen permission\n",
            "reasoning status       Show model lane and queue counts\n",
            "observe grant-window <id> <seconds> [excluded-app ...]  Confirm a selected X11 window\n",
            "observe pause|resume|revoke  Change live screen permission\n",
            "observe storage grant <seconds>|pause|resume|revoke  Change separate live interpretation storage consent\n",
            "ping     Check the agent connection\n",
            "uptime   Show agent uptime\n",
            "version  Show package version\n",
            "help     Show this help message"
        )
    );
}

#[cfg(test)]
mod consent_tests {
    use super::*;

    #[test]
    fn scripted_yes_cannot_confirm_live_storage_grant() {
        let mut piped = io::Cursor::new(b"yes\n");
        assert!(!confirm_live_grant("Save screen interpretations", false, &mut piped).unwrap());
        assert_eq!(piped.position(), 0);
    }
}
