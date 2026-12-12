use crate::protocol::{Request, Response};
use std::io::{self, Write};
use std::process::ExitCode;

pub fn ipc_action(request: Request) -> ExitCode {
    match crate::ipc::request_with_approval(&request, &mut |_, summary| {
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

        Ok(Response::Approval { .. }) => ExitCode::FAILURE,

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
            "run      Run the agent in the foreground\n",
            "ask      Ask the agent a question\n",
            "ask --file <path> <message>  Ask about a selected file\n",
            "ping     Check the agent connection\n",
            "uptime   Show agent uptime\n",
            "version  Show package version\n",
            "help     Show this help message"
        )
    );
}
