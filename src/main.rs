mod agent;
mod commands;
mod ipc;
mod llm;
mod logging;
mod protocol;
mod system_info;

use agent::Agent;
use std::env;
use std::process::ExitCode;

use crate::protocol::Request;
use tracing::error;

fn main() -> ExitCode {
    logging::init();

    let agent: Agent = Agent::new();
    let command: Option<String> = env::args().nth(1);

    match command.as_deref() {
        Some("run") => match agent.run() {
            Ok(()) => ExitCode::SUCCESS,

            Err(error) => {
                error!(%error, "Agent runtime failed");
                ExitCode::FAILURE
            }
        },

        Some("start") => commands::service_action("start"),
        Some("stop") => commands::service_action("stop"),
        Some("status") => commands::service_status(),

        Some("ping") => commands::ipc_action(Request::Ping),
        Some("uptime") => commands::ipc_action(Request::Uptime),
        Some("hello") => commands::ipc_action(Request::Hello),
        Some("stats") => commands::ipc_action(Request::Stats),
        Some("memory") => commands::ipc_action(Request::Memory),

        Some("ask") => {
            let prompt = env::args().skip(2).collect::<Vec<_>>().join(" ");

            let model = env::var("DOPE_AGENT_MODEL").unwrap_or_else(|_| "qwen3-0.6b".into());

            if prompt.trim().is_empty() {
                eprintln!("Usage: dope-agent ask <message>");
                ExitCode::FAILURE
            } else {
                commands::ipc_action(Request::Ask { prompt, model })
            }
        }

        Some("echo") => {
            let text = env::args().skip(2).collect::<Vec<_>>().join(" ");

            if text.is_empty() {
                eprintln!("Usage: dope-agent echo <message>");
                ExitCode::FAILURE
            } else {
                commands::ipc_action(Request::Echo { text })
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
