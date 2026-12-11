use slint::ComponentHandle;

use crate::protocol::{Request, Response};

mod activation;
mod x11_position;

slint::include_modules!();

pub(crate) fn run() -> Result<(), Box<dyn std::error::Error>> {
    let window = AssistantWindow::new()?;

    let _activation_guard = match activation::start(window.as_weak())? {
        activation::Startup::AlreadyRunning => {
            return Ok(());
        }

        activation::Startup::FirstInstance(guard) => {
            println!("Starting desktop client");
            guard
        }
    };

    let close_window = window.as_weak();
    window.on_close_window(move || {
        if let Some(ui) = close_window.upgrade()
            && let Err(error) = ui.window().hide()
        {
            eprintln!("Could not close desktop window: {error}");
        }
    });

    // Weak reference to the GUI window.
    let weak_window = window.as_weak();

    window.on_submit(move |prompt| {
        // Convert Slint's SharedString into an owned Rust String.
        let prompt = prompt.to_string();

        if prompt.trim().is_empty() {
            return;
        }

        // Show immediate feedback on the GUI thread.
        if let Some(ui) = weak_window.upgrade() {
            ui.set_user_message(prompt.clone().into());
            ui.set_reply("Thinking...".into());
        }

        // Clone the weak handle for this request.
        let worker_window = weak_window.clone();

        // Run the blocking IPC call on a separate thread.
        std::thread::spawn(move || {
            let request = Request::Ask { prompt };

            let answer = match crate::ipc::request(&request) {
                Ok(Response::Message { text }) => text,

                Ok(Response::Error { message }) => {
                    format!("Agent error: {message}")
                }

                Ok(other) => {
                    format!("Unexpected response: {other:?}")
                }

                Err(error) => {
                    format!("Could not contact Dope Agent: {error}")
                }
            };

            // Safely update Slint on the GUI event-loop thread.
            if let Err(error) = worker_window.upgrade_in_event_loop(move |ui| {
                ui.set_reply(answer.into());
            }) {
                eprintln!("Could not update desktop window: {error}");
            }
        });
    });

    window.show()?;
    if std::env::var_os("WAYLAND_DISPLAY").is_none() {
        let size = window.window().size();
        match x11_position::initial_position(size.width, size.height) {
            Ok(position) => window.window().set_position(position),
            Err(error) => eprintln!("Could not position desktop window: {error}"),
        }
    }
    slint::run_event_loop_until_quit()?;
    window.hide()?;

    Ok(())
}
