use crate::protocol::{Request, Response};
use std::process::{Command, ExitCode};

pub fn service_action(action: &str) -> ExitCode {
    let result = Command::new("systemctl")
        .args(["--user", action, "dope-agent.service"])
        .status();

    match result {
        Ok(status) if status.success() => ExitCode::SUCCESS,

        Ok(status) => {
            eprintln!("Service command failed: {status}");
            ExitCode::FAILURE
        }

        Err(error) => {
            eprintln!("Could not execute systemctl: {error}");
            ExitCode::FAILURE
        }
    }
}

pub fn service_status() -> ExitCode {
    let result = Command::new("systemctl")
        .args(["--user", "is-active", "dope-agent.service"])
        .output();

    match result {
        Ok(output) => {
            let state = String::from_utf8_lossy(&output.stdout);
            let state = state.trim();

            match state {
                "active" => println!("Dope Agent: running"),
                "inactive" => println!("Dope Agent: stopped"),
                "failed" => println!("Dope Agent: failed"),
                other => println!("Dope Agent: {other}"),
            }

            if output.status.success() || state == "inactive" {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            }
        }

        Err(error) => {
            eprintln!("Status check failed: {error}");
            ExitCode::FAILURE
        }
    }
}

pub fn ipc_action(request: Request) -> ExitCode {
    match crate::ipc::request(&request) {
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

        Ok(Response::Stats {
            requests_handled,
            active_workers,
        }) => {
            println!("Requests handled: {requests_handled}, active workers: {active_workers}");
            ExitCode::SUCCESS
        }

        Ok(Response::Memory {
            total_kib,
            available_kib,
        }) => {
            let used_kib = total_kib.saturating_sub(available_kib);

            let used_gib = used_kib as f64 / 1_048_576.0;
            let total_gib = total_kib as f64 / 1_048_576.0;

            println!("RAM: {used_gib:.2} GiB / {total_gib:.2} GiB");

            ExitCode::SUCCESS
        }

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

pub fn version() {
    println!("Dope Agent v{}", env!("CARGO_PKG_VERSION"));
}

pub fn help() {
    println!(
        "{}",
        concat!(
            "Dope Agent Commands:\n\n",
            "start    Start the agent\n",
            "stop     Stop the agent\n",
            "status   Show agent status\n",
            "ping     Check the agent connection\n",
            "uptime   Show agent uptime\n",
            "hello    Get an agent greeting\n",
            "echo     Repeat a message\n",
            "stats    Show IPC statistics\n",
            "version  Show package version\n",
            "help     Show this help message\n",
            "run      Run the agent in the foreground"
        )
    );
}
