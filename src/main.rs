mod agent;
mod commands;
mod logging;

use agent::Agent;
use std::env;
use std::process::ExitCode;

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
