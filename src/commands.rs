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
            "status   Show agent status",
            "version  Show this help message\n",
            "help     Show this help message"
        )
    );
}
