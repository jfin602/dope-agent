use crate::protocol::{ObservationAction, ObservationScope, ObservationStatus, Request, Response};
use std::io::{self, IsTerminal, Write};
use std::process::ExitCode;

pub fn ipc_action(request: Request) -> ExitCode {
    let delete_id = match &request {
        Request::MemoryDelete { id } => Some(*id),
        _ => None,
    };
    let observation_grant = matches!(
        &request,
        Request::ObservationChange {
            action: ObservationAction::Grant { .. },
            ..
        }
    );
    match crate::ipc::request_with_approval(&request, &mut |_, summary| {
        if let Some(id) = delete_id {
            if summary != format!("Forget context document #{id}") || !io::stdin().is_terminal() {
                eprintln!("Forgetting context requires an interactive terminal confirmation.");
                return Ok(false);
            }
            eprint!("{summary}? Type yes to confirm: ");
            io::stderr().flush()?;
            let mut answer = String::new();
            return Ok(io::stdin().read_line(&mut answer)? > 0 && answer.trim() == "yes");
        }
        if observation_grant {
            if !io::stdin().is_terminal() {
                eprintln!("Screen observation requires an interactive terminal confirmation.");
                return Ok(false);
            }
            eprint!("{summary}? Type yes to confirm: ");
            io::stderr().flush()?;
            let mut answer = String::new();
            return Ok(io::stdin().read_line(&mut answer)? > 0 && answer.trim() == "yes");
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
                    "#{}  {}  {} r{} {}{}{}\n  User: {}\n  Answer: {}",
                    entry.id,
                    entry.created_at,
                    entry.source,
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
                    entry.answer_preview
                );
            }
            if let Some(id) = next_before_id {
                println!("More: dope-agent memory list {id}");
            }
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

        Ok(
            Response::Approval { .. }
            | Response::Stream { .. }
            | Response::TurnStatus { .. }
            | Response::SpeechStatus { .. }
            | Response::SpeechTranscript { .. }
            | Response::SpeechAudio { .. }
            | Response::SpeechCancelled { .. }
            | Response::SpeechError { .. },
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
        "Screen observation: {:?}; scope: {scope}; excluded apps: {excluded}; expires in: {}; capture supported: {}; interpretation storage: off; epoch: {}",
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
        status.epoch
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

pub fn version() {
    println!("Dope Agent v{}", env!("CARGO_PKG_VERSION"));
}

pub fn help() {
    println!(
        "{}",
        concat!(
            "Dope Agent Commands:\n\n",
            "run      Run the agent in the foreground\n",
            "ask      Ask the agent a question\n",
            "ask --file <path> <message>  Ask about a selected file\n",
            "ask --private <message>      Ask one isolated private turn\n",
            "memory list [before-id]  Show bounded context previews\n",
            "memory search <query>    Search active user evidence\n",
            "memory correct <id> <revision> <claim>  Correct a source document\n",
            "memory delete <id>     Forget a document and dependent corrections (confirmation required)\n",
            "voice status            Show configured local speech capability\n",
            "voice probe <wav>       Probe STT/TTS without microphone or playback\n",
            "observe status         Show live screen permission\n",
            "reasoning status       Show model lane and queue counts\n",
            "observe grant-window <id> <seconds> [excluded-app ...]  Confirm a selected X11 window\n",
            "observe pause|resume|revoke  Change live screen permission\n",
            "ping     Check the agent connection\n",
            "uptime   Show agent uptime\n",
            "version  Show package version\n",
            "help     Show this help message"
        )
    );
}
