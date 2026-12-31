mod agent;
mod commands;
mod config;
mod context;
mod desktop;
mod inference;
mod ipc;
mod logging;
mod moonshine;
mod moonshine_worker;
mod observation;
#[allow(dead_code)] // P6 connects this tested intake after the P3/P5 gates.
mod observation_events;
mod pocket;
mod projects;
mod protocol;
mod screen_capture;
mod speech_ipc;
mod tools;
mod voice;
mod voice_audio;
mod voice_capture;
mod voice_phrases;
mod voice_playback;

use agent::Agent;
use std::env;
use std::process::ExitCode;

use crate::protocol::{ObservationAction, ObservationScope, Request};
use tracing::error;

fn main() -> ExitCode {
    logging::init();

    let command = env::args().nth(1);

    match command.as_deref() {
        Some("moonshine-worker") => {
            let mut args = env::args().skip(2);
            let result = (|| {
                let fd = args
                    .next()
                    .ok_or_else(|| std::io::Error::other("Missing worker descriptor"))?
                    .parse::<i32>()
                    .map_err(std::io::Error::other)?;
                let root = args
                    .next()
                    .ok_or_else(|| std::io::Error::other("Missing package root"))?;
                if args.next().is_some() {
                    return Err(std::io::Error::other("Unexpected worker argument"));
                }
                moonshine::worker_main(fd, std::path::Path::new(&root))
            })();
            if result.is_ok() {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            }
        }
        Some("run") => {
            let agent = Agent::new();

            match agent.run() {
                Ok(()) => ExitCode::SUCCESS,

                Err(error) => {
                    error!(%error, "Agent runtime failed");
                    ExitCode::FAILURE
                }
            }
        }

        Some("ping") => commands::ipc_action(Request::Ping),

        Some("uptime") => commands::ipc_action(Request::Uptime),

        Some("reasoning") => match env::args().skip(2).collect::<Vec<_>>().as_slice() {
            [action] if action == "status" => commands::ipc_action(Request::ReasoningStatus),
            _ => {
                eprintln!("Usage: dope-agent reasoning status");
                ExitCode::FAILURE
            }
        },

        Some("observe") => {
            let args: Vec<String> = env::args().skip(2).collect();
            match args.as_slice() {
                [action] if action == "status" => commands::ipc_action(Request::ObservationStatus),
                [action] if action == "pause" => {
                    commands::observation_action(ObservationAction::Pause)
                }
                [action] if action == "resume" => {
                    commands::observation_action(ObservationAction::Resume)
                }
                [action] if action == "revoke" => {
                    commands::observation_action(ObservationAction::Revoke)
                }
                [group, action, raw_seconds] if group == "storage" && action == "grant" => {
                    match raw_seconds.parse::<u32>() {
                        Ok(seconds) => {
                            let status = ipc::request_with_approval(
                                &Request::ObservationStatus,
                                &mut |_, _| Ok(false),
                            );
                            match status {
                                Ok(protocol::Response::ObservationStatus {
                                    status:
                                        protocol::ObservationStatus {
                                            scope: Some(scope), ..
                                        },
                                }) => commands::observation_action(ObservationAction::StoreGrant {
                                    scope,
                                    seconds,
                                }),
                                _ => {
                                    eprintln!(
                                        "An active selected-window capture grant is required."
                                    );
                                    ExitCode::FAILURE
                                }
                            }
                        }
                        Err(_) => {
                            eprintln!(
                                "Storage consent duration must be a valid number of seconds."
                            );
                            ExitCode::FAILURE
                        }
                    }
                }
                [group, action] if group == "storage" && action == "pause" => {
                    commands::observation_action(ObservationAction::StorePause)
                }
                [group, action] if group == "storage" && action == "resume" => {
                    commands::observation_action(ObservationAction::StoreResume)
                }
                [group, action] if group == "storage" && action == "revoke" => {
                    commands::observation_action(ObservationAction::StoreRevoke)
                }
                [action, raw_id, raw_seconds, excluded @ ..] if action == "grant-window" => {
                    let id = raw_id
                        .strip_prefix("0x")
                        .map_or_else(|| raw_id.parse::<u32>(), |hex| u32::from_str_radix(hex, 16));
                    match (id, raw_seconds.parse::<u32>()) {
                        (Ok(id), Ok(seconds)) => {
                            commands::observation_action(ObservationAction::Grant {
                                scope: ObservationScope::Window { id },
                                excluded_apps: excluded.to_vec(),
                                seconds,
                            })
                        }
                        _ => {
                            eprintln!("Window ID and seconds must be valid positive numbers.");
                            ExitCode::FAILURE
                        }
                    }
                }
                _ => {
                    eprintln!(
                        "Usage: dope-agent observe status | grant-window <id> <seconds> [excluded-app ...] | pause | resume | revoke | storage grant <seconds> | storage pause | storage resume | storage revoke. Display capture is unavailable."
                    );
                    ExitCode::FAILURE
                }
            }
        }

        Some("voice") => {
            let args: Vec<String> = env::args().skip(2).collect();
            if !matches!(args.as_slice(), [action] if action == "status")
                && !matches!(args.as_slice(), [action, _] if action == "probe")
            {
                eprintln!("Usage: dope-agent voice status | voice probe <mono-16k-pcm16.wav>");
                return ExitCode::FAILURE;
            }
            match args.as_slice() {
                [_] => {
                    match ipc::request_with_approval(&Request::SpeechStatus, &mut |_, _| Ok(false))
                    {
                        Ok(protocol::Response::SpeechStatus {
                            configured,
                            backend,
                            description,
                            observed_reachable,
                            observed_loaded,
                            stt,
                            tts,
                        }) => {
                            println!(
                                "{description}\nSpeech configured: {configured}; backend: {backend}; STT: {:?} (epoch {}, pid {:?}); TTS: {:?} (epoch {}, pid {:?}); observed reachable: {}; observed loaded: {}",
                                stt.state,
                                stt.epoch,
                                stt.pid,
                                tts.state,
                                tts.epoch,
                                tts.pid,
                                observed_reachable
                                    .map_or("unverified".to_owned(), |v| v.to_string()),
                                observed_loaded.map_or("unverified".to_owned(), |v| v.to_string())
                            );
                            ExitCode::SUCCESS
                        }
                        Ok(other) => {
                            eprintln!("Unexpected speech status: {other:?}");
                            ExitCode::FAILURE
                        }
                        Err(error) => {
                            eprintln!("Could not contact Dope Agent: {error}");
                            ExitCode::FAILURE
                        }
                    }
                }
                [_, path] => match voice::probe(path) {
                    Ok(report) => {
                        println!("{report}");
                        ExitCode::SUCCESS
                    }
                    Err(error) => {
                        eprintln!("Voice probe failed: {error}");
                        ExitCode::FAILURE
                    }
                },
                _ => unreachable!(),
            }
        }

        Some("chat") => commands::chat_action(&env::args().skip(2).collect::<Vec<_>>()),

        Some("memory") => {
            let args: Vec<String> = env::args().skip(2).collect();
            match args.as_slice() {
                [action] if action == "clear" => commands::ipc_action(Request::MemoryClear),
                [action] if action == "delete-all" => {
                    commands::ipc_action(Request::MemoryDeleteAll {
                        target: crate::protocol::MemoryTarget::Active,
                    })
                }
                [target, action] if target == "dormant" && action == "list" => {
                    commands::ipc_action(Request::MemoryDormantList { before_id: None })
                }
                [target, action] if target == "dormant" && action == "delete-all" => {
                    commands::ipc_action(Request::MemoryDeleteAll {
                        target: crate::protocol::MemoryTarget::Dormant,
                    })
                }
                [target, action, words @ ..]
                    if target == "dormant" && action == "search" && !words.is_empty() =>
                {
                    commands::ipc_action(Request::MemoryDormantSearch {
                        query: words.join(" "),
                    })
                }
                [target, action, raw_id]
                    if target == "dormant"
                        && matches!(action.as_str(), "list" | "inspect" | "delete") =>
                {
                    match raw_id.parse::<i64>() {
                        Ok(id) if id > 0 && action == "list" => {
                            commands::ipc_action(Request::MemoryDormantList {
                                before_id: Some(id),
                            })
                        }
                        Ok(id) if id > 0 && action == "inspect" => {
                            commands::ipc_action(Request::MemoryInspect {
                                id,
                                target: crate::protocol::MemoryTarget::Dormant,
                            })
                        }
                        Ok(id) if id > 0 => {
                            commands::ipc_action(Request::MemoryDormantDelete { id })
                        }
                        _ => {
                            eprintln!("Memory ID must be a positive integer.");
                            ExitCode::FAILURE
                        }
                    }
                }
                [action, raw_id] if action == "inspect" => match raw_id.parse::<i64>() {
                    Ok(id) if id > 0 => commands::ipc_action(Request::MemoryInspect {
                        id,
                        target: crate::protocol::MemoryTarget::Active,
                    }),
                    _ => {
                        eprintln!("Memory ID must be a positive integer.");
                        ExitCode::FAILURE
                    }
                },
                [action, raw_id, raw_revision] if action == "reuse" => {
                    match (raw_id.parse::<i64>(), raw_revision.parse::<i64>()) {
                        (Ok(id), Ok(revision)) if id > 0 && revision > 0 => {
                            commands::memory_reuse(id, revision)
                        }
                        _ => {
                            eprintln!("Observation ID and revision must be positive integers.");
                            ExitCode::FAILURE
                        }
                    }
                }
                [action] if action == "list" => {
                    commands::ipc_action(Request::MemoryList { before_id: None })
                }
                [action, words @ ..] if action == "search" && !words.is_empty() => {
                    commands::ipc_action(Request::MemorySearch {
                        query: words.join(" "),
                    })
                }
                [action, raw_id, raw_revision, words @ ..]
                    if action == "correct" && !words.is_empty() =>
                {
                    match (raw_id.parse::<i64>(), raw_revision.parse::<i64>()) {
                        (Ok(source_id), Ok(expected_revision))
                            if source_id > 0 && expected_revision > 0 =>
                        {
                            commands::ipc_action(Request::MemoryCorrect {
                                source_id,
                                expected_revision,
                                claim: words.join(" "),
                            })
                        }
                        _ => {
                            eprintln!("Source ID and revision must be positive integers.");
                            ExitCode::FAILURE
                        }
                    }
                }
                [action, raw_id] if action == "list" || action == "delete" => {
                    match raw_id.parse::<i64>() {
                        Ok(id) if id > 0 && action == "list" => {
                            commands::ipc_action(Request::MemoryList {
                                before_id: Some(id),
                            })
                        }
                        Ok(id) if id > 0 => commands::memory_delete(id),
                        _ => {
                            eprintln!("Memory ID must be a positive integer.");
                            ExitCode::FAILURE
                        }
                    }
                }
                _ => {
                    eprintln!(
                        "Usage: dope-agent memory list [before-id] | search <query> | inspect <id> | correct <id> <revision> <claim> | delete <id> | clear | delete-all | reuse <id> <revision> | dormant list [before-id] | dormant search <query> | dormant inspect <id> | dormant delete <id> | dormant delete-all"
                    );
                    ExitCode::FAILURE
                }
            }
        }

        Some("project") => {
            let args = env::args().skip(2).collect::<Vec<_>>();
            match args.as_slice() {
                [area, action] if area == "memory" && action == "list" => {
                    commands::project_scoped_action(|brain, epoch| Request::MemoryListScoped {
                        brain,
                        epoch,
                        before_id: None,
                    })
                }
                [area, action, raw_id] if area == "memory" && action == "list" => {
                    match raw_id.parse::<i64>() {
                        Ok(before_id) if before_id > 0 => {
                            commands::project_scoped_action(|brain, epoch| {
                                Request::MemoryListScoped {
                                    brain,
                                    epoch,
                                    before_id: Some(before_id),
                                }
                            })
                        }
                        _ => {
                            eprintln!("Memory ID must be a positive integer.");
                            ExitCode::FAILURE
                        }
                    }
                }
                [area, action, words @ ..]
                    if area == "memory" && action == "search" && !words.is_empty() =>
                {
                    let query = words.join(" ");
                    commands::project_scoped_action(|brain, epoch| Request::MemorySearchScoped {
                        brain,
                        epoch,
                        query,
                    })
                }
                [area, action, raw_id] if area == "memory" && action == "inspect" => {
                    match raw_id.parse::<i64>() {
                        Ok(id) if id > 0 => commands::project_scoped_action(|brain, epoch| {
                            Request::MemoryInspectScoped { brain, epoch, id }
                        }),
                        _ => {
                            eprintln!("Memory ID must be a positive integer.");
                            ExitCode::FAILURE
                        }
                    }
                }
                [area, action, raw_id, raw_revision] if area == "memory" && action == "delete" => {
                    match (raw_id.parse::<i64>(), raw_revision.parse::<i64>()) {
                        (Ok(id), Ok(expected_revision)) if id > 0 && expected_revision > 0 => {
                            commands::project_scoped_action(|brain, epoch| {
                                Request::MemoryDeleteScoped {
                                    brain,
                                    epoch,
                                    id,
                                    expected_revision,
                                }
                            })
                        }
                        _ => {
                            eprintln!("Memory ID and revision must be positive integers.");
                            ExitCode::FAILURE
                        }
                    }
                }
                [area, action, raw_id, raw_revision, words @ ..]
                    if area == "memory" && action == "correct" && !words.is_empty() =>
                {
                    match (raw_id.parse::<i64>(), raw_revision.parse::<i64>()) {
                        (Ok(source_id), Ok(expected_revision))
                            if source_id > 0 && expected_revision > 0 =>
                        {
                            let claim = words.join(" ");
                            commands::project_scoped_action(|brain, epoch| {
                                Request::MemoryCorrectScoped {
                                    brain,
                                    epoch,
                                    source_id,
                                    expected_revision,
                                    claim,
                                }
                            })
                        }
                        _ => {
                            eprintln!("Source ID and revision must be positive integers.");
                            ExitCode::FAILURE
                        }
                    }
                }
                [area, label, raw_id, raw_revision, words @ ..]
                    if area == "learn" && !words.is_empty() =>
                {
                    let kind = match label.as_str() {
                        "objective" => Some(crate::protocol::LearningKind::Objective),
                        "exercise" => Some(crate::protocol::LearningKind::Exercise),
                        "hint" => Some(crate::protocol::LearningKind::Hint),
                        "attempt" => Some(crate::protocol::LearningKind::Attempt),
                        "unresolved" => Some(crate::protocol::LearningKind::Unresolved),
                        "preference" => Some(crate::protocol::LearningKind::Preference),
                        "checkpoint" => Some(crate::protocol::LearningKind::Checkpoint),
                        _ => None,
                    };
                    match (kind, raw_id.parse::<i64>(), raw_revision.parse::<i64>()) {
                        (Some(kind), Ok(source_id), Ok(source_revision))
                            if source_id > 0 && source_revision > 0 =>
                        {
                            let text = words.join(" ");
                            commands::project_scoped_action(|brain, epoch| {
                                Request::LearningRecord {
                                    brain,
                                    epoch,
                                    kind,
                                    source_id,
                                    source_revision,
                                    text,
                                }
                            })
                        }
                        _ => {
                            eprintln!("Use a learning kind and a positive source ID and revision.");
                            ExitCode::FAILURE
                        }
                    }
                }
                [action] if action == "status" => commands::ipc_action(Request::BrainStatus),
                [action] if action == "docs" => commands::project_scoped_action(|brain, epoch| {
                    Request::ProjectDocs { brain, epoch }
                }),
                [action] if action == "knowledge" => {
                    commands::project_scoped_action(|brain, epoch| {
                        Request::ProjectKnowledgeStatus { brain, epoch }
                    })
                }
                [action] if action == "refresh" => {
                    commands::project_scoped_action(|brain, epoch| {
                        Request::ProjectKnowledgeRefresh { brain, epoch }
                    })
                }
                [group, action] if group == "terminal" && action == "status" => {
                    commands::ipc_action(Request::TerminalStatus)
                }
                [group, action]
                    if group == "terminal" && matches!(action.as_str(), "enable" | "revoke") =>
                {
                    let enable = action == "enable";
                    commands::project_scoped_action(|brain, epoch| Request::TerminalChange {
                        brain,
                        epoch,
                        enable,
                    })
                }
                [action, id] if action == "select" => {
                    commands::ipc_action(Request::ProjectSelect { id: id.clone() })
                }
                [action] if action == "general" => commands::ipc_action(Request::ProjectGeneral),
                [action] if action == "list" => {
                    commands::ipc_action(Request::ProjectList { after_id: None })
                }
                [action, after_id] if action == "list" => {
                    commands::ipc_action(Request::ProjectList {
                        after_id: Some(after_id.clone()),
                    })
                }
                [action, name, root] if action == "create" => {
                    commands::ipc_action(Request::ProjectCreate {
                        name: name.clone(),
                        root: root.clone(),
                    })
                }
                [action, name, parent, folder] if action == "create-new" => {
                    commands::ipc_action(Request::ProjectCreateNew {
                        name: name.clone(),
                        parent: parent.clone(),
                        folder: folder.clone(),
                    })
                }
                [action, id, name] if action == "rename" => {
                    commands::ipc_action(Request::ProjectRename {
                        id: id.clone(),
                        name: name.clone(),
                    })
                }
                [action, id, root] if action == "relink" => {
                    commands::ipc_action(Request::ProjectRelink {
                        id: id.clone(),
                        root: root.clone(),
                    })
                }
                [action, id] if action == "unregister" => {
                    commands::ipc_action(Request::ProjectUnregister { id: id.clone() })
                }
                [action, id] if action == "restore" => {
                    commands::ipc_action(Request::ProjectRestore { id: id.clone() })
                }
                [action, id] if action == "delete-brain" => {
                    commands::ipc_action(Request::ProjectDeleteBrain { id: id.clone() })
                }
                _ => {
                    eprintln!(
                        "Usage: dope-agent project status | docs | knowledge | refresh | terminal status|enable|revoke | list [after-id] | select <id> | general | create <name> <absolute-root> | create-new <name> <absolute-parent> <folder> | rename <id> <name> | relink <id> <absolute-root> | unregister <id> | restore <id> | delete-brain <inactive-id> | memory list|search|inspect|correct ... | memory delete <id> <revision> | learn <objective|exercise|hint|attempt|unresolved|preference|checkpoint> <source-id> <revision> <note>"
                    );
                    ExitCode::FAILURE
                }
            }
        }

        Some("desktop") => match desktop::run() {
            Ok(()) => ExitCode::SUCCESS,

            Err(error) => {
                error!(%error, "Desktop failed to launch");
                ExitCode::FAILURE
            }
        },

        Some("ask") => {
            let mut args = env::args().skip(2);
            let mut read_path = None;
            let mut write_path = None;
            let mut private = false;
            let mut words = Vec::new();
            while let Some(arg) = args.next() {
                if words.is_empty() && arg == "--private" {
                    if private {
                        eprintln!("--private may appear only once");
                        return ExitCode::FAILURE;
                    }
                    private = true;
                } else if words.is_empty() && (arg == "--file" || arg == "--output") {
                    let Some(path) = args.next() else {
                        eprintln!(
                            "Usage: dope-agent ask [--private] [--file path] [--output path.txt] <message>"
                        );
                        return ExitCode::FAILURE;
                    };
                    let cwd = match env::current_dir() {
                        Ok(cwd) => cwd,
                        Err(error) => {
                            eprintln!("Could not resolve path: {error}");
                            return ExitCode::FAILURE;
                        }
                    };
                    let Some(path) = cwd.join(path).to_str().map(str::to_owned) else {
                        eprintln!("Selected path is not valid UTF-8");
                        return ExitCode::FAILURE;
                    };
                    let slot = if arg == "--file" {
                        &mut read_path
                    } else {
                        &mut write_path
                    };
                    if slot.replace(path).is_some() {
                        eprintln!("Each path option may appear only once");
                        return ExitCode::FAILURE;
                    }
                } else {
                    words.push(arg);
                }
            }
            let prompt = words.join(" ");
            if prompt.trim().is_empty() {
                eprintln!(
                    "Usage: dope-agent ask [--private] [--file path] [--output path.txt] <message>"
                );
                return ExitCode::FAILURE;
            }
            if private {
                return commands::ipc_action(Request::PrivateAsk {
                    prompt,
                    read_path,
                    write_path,
                });
            }
            match (read_path, write_path) {
                (None, None) => commands::ipc_action(Request::Ask { prompt }),
                (Some(path), None) => commands::ipc_action(Request::AskWithFile { prompt, path }),
                (read_path, write_path) => commands::ipc_action(Request::AskWithSelection {
                    prompt,
                    read_path,
                    write_path,
                    model: None,
                    image_path: None,
                }),
            }
        }

        Some("version") => {
            commands::version();
            ExitCode::SUCCESS
        }

        Some("help") | None => {
            commands::help();
            ExitCode::SUCCESS
        }

        Some(other) => {
            eprintln!("Unknown command: {other}");
            ExitCode::FAILURE
        }
    }
}
