mod agent;
mod commands;
mod config;
mod context;
mod desktop;
mod inference;
mod ipc;
mod logging;
mod protocol;
mod tools;

use agent::Agent;
use std::env;
use std::process::ExitCode;

use crate::protocol::Request;
use tracing::error;

fn main() -> ExitCode {
    logging::init();

    let command = env::args().nth(1);

    match command.as_deref() {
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

        Some("desktop") => match desktop::run() {
            Ok(()) => ExitCode::SUCCESS,

            Err(error) => {
                error!(%error, "Desktop failed to launch");
                ExitCode::FAILURE
            }
        },

        Some("ask") => {
            let prompt = env::args().skip(2).collect::<Vec<_>>().join(" ");

            if prompt.trim().is_empty() {
                eprintln!("Usage: dope-agent ask <message>");
                ExitCode::FAILURE
            } else {
                commands::ipc_action(Request::Ask { prompt })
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
