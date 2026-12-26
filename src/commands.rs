use crate::protocol::{Request, Response};
use std::io::{self, IsTerminal, Write};
use std::process::ExitCode;

pub fn ipc_action(request: Request) -> ExitCode {
    let delete_id = match &request {
        Request::MemoryDelete { id } => Some(*id),
        _ => None,
    };
    match crate::ipc::request_with_approval(&request, &mut |_, summary| {
        if let Some(id) = delete_id {
            if summary != format!("Forget context exchange #{id}") || !io::stdin().is_terminal() {
                eprintln!("Forgetting context requires an interactive terminal confirmation.");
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

        Ok(Response::MemoryPage {
            entries,
            next_before_id,
        }) => {
            if entries.is_empty() {
                println!("No context exchanges on this page.");
            }
            for entry in entries {
                println!(
                    "#{}  {}{}\n  You: {}\n  Answer: {}",
                    entry.id,
                    entry.created_at,
                    if entry.tool_backed {
                        "  [tool-backed]"
                    } else {
                        ""
                    },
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
            println!("Forgot context exchange #{id}.");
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
            | Response::Models { .. },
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
            "memory list [before-id]  Show active context previews\n",
            "memory delete <id>     Forget one exchange (confirmation required)\n",
            "voice status            Show configured local speech capability\n",
            "voice probe <wav>       Probe STT/TTS without microphone or playback\n",
            "ping     Check the agent connection\n",
            "uptime   Show agent uptime\n",
            "version  Show package version\n",
            "help     Show this help message"
        )
    );
}
