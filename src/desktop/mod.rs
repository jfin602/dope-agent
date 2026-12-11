use slint::ComponentHandle;

use crate::protocol::{Request, Response};

mod activation;
mod x11_position;
mod x11_sticky;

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
    window.invoke_focus_input();
    let setup_window = window.as_weak();
    slint::Timer::single_shot(std::time::Duration::from_millis(100), move || {
        let Some(window) = setup_window.upgrade() else {
            return;
        };
        match x11_sticky::window_id(window.window()) {
            Ok(window_id) => {
                window.set_sticky_available(true);
                if let Err(error) = x11_sticky::activate(window_id) {
                    eprintln!("Could not focus desktop window: {error}");
                }
                let sticky_window = window.as_weak();
                window.on_toggle_sticky(move || {
                    if let Some(ui) = sticky_window.upgrade() {
                        if ui.get_sticky_pending() {
                            return;
                        }
                        let window_id = match x11_sticky::window_id(ui.window()) {
                            Ok(id) => id,
                            Err(error) => {
                                ui.set_status(format!("Sticky unavailable: {error}").into());
                                return;
                            }
                        };
                        let enabled = !ui.get_sticky();
                        ui.set_sticky_pending(true);
                        ui.set_status("Changing workspace visibility...".into());
                        let result_window = sticky_window.clone();
                        std::thread::spawn(move || {
                            let result = x11_sticky::set(window_id, enabled);
                            if let Err(error) = result_window.upgrade_in_event_loop(move |ui| {
                                ui.set_sticky_pending(false);
                                match result {
                                    Ok(()) => {
                                        ui.set_sticky(enabled);
                                        ui.set_status("".into());
                                    }
                                    Err(error) => {
                                        ui.set_status(format!("Sticky failed: {error}").into())
                                    }
                                }
                            }) {
                                eprintln!("Could not update Sticky status: {error}");
                            }
                        });
                    }
                });
            }
            Err(error) => window.set_status(format!("Sticky unavailable: {error}").into()),
        }
    });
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
