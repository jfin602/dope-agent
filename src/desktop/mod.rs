use slint::ComponentHandle;
use std::io;
use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
};

use crate::protocol::{Request, Response};

mod activation;
mod x11_position;
mod x11_sticky;

slint::include_modules!();

fn answer(result: io::Result<Response>) -> (&'static str, String) {
    match result {
        Ok(Response::Message { text }) => ("success", text),
        Ok(Response::Error { message }) if message.starts_with("LLM request failed:") => (
            "error",
            format!("Local model/provider unavailable: {message}"),
        ),
        Ok(Response::Error { message }) => ("error", format!("Agent error: {message}")),
        Ok(_) => ("error", "Unexpected response from Dope Agent".into()),
        Err(error)
            if error.kind() == io::ErrorKind::TimedOut
                || error.kind() == io::ErrorKind::WouldBlock =>
        {
            (
                "error",
                "Dope Agent request timed out. Please try again.".into(),
            )
        }
        Err(error)
            if error.kind() == io::ErrorKind::InvalidInput
                || error.to_string().contains("oversized") =>
        {
            ("error", format!("IPC size limit: {error}"))
        }
        Err(error)
            if error.kind() == io::ErrorKind::NotFound
                || error.kind() == io::ErrorKind::ConnectionRefused =>
        {
            (
                "error",
                "Dope Agent daemon is unavailable. Start the user service and try again.".into(),
            )
        }
        Err(error) => ("error", format!("Could not contact Dope Agent: {error}")),
    }
}

fn should_apply_result(active_id: u64, result_id: u64, state: &str) -> bool {
    active_id == result_id && state == "processing"
}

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

    let weak_window = window.as_weak();
    let generation = Arc::new(AtomicU64::new(0));

    window.on_submit(move |prompt| {
        let prompt = prompt.to_string();
        if prompt.trim().is_empty() {
            return;
        }
        let Some(ui) = weak_window.upgrade() else {
            return;
        };
        if ui.get_inference_state() == "processing" {
            return;
        }
        let request_id = generation.fetch_add(1, Ordering::Relaxed).wrapping_add(1);
        ui.set_user_message(prompt.clone().into());
        ui.set_reply("".into());
        ui.set_status("".into());
        ui.set_inference_state("processing".into());

        let worker_window = weak_window.clone();
        let result_generation = generation.clone();
        let spawn = std::thread::Builder::new()
            .name("desktop-ask".into())
            .spawn(move || {
                let (state, text) = answer(crate::ipc::request(&Request::Ask { prompt }));
                if let Err(error) = worker_window.upgrade_in_event_loop(move |ui| {
                    if !should_apply_result(
                        result_generation.load(Ordering::Relaxed),
                        request_id,
                        &ui.get_inference_state(),
                    ) {
                        return;
                    }
                    ui.set_reply(text.into());
                    ui.set_inference_state(state.into());
                }) {
                    eprintln!("Could not update desktop window: {error}");
                }
            });
        if let Err(error) = spawn {
            ui.set_inference_state("error".into());
            ui.set_reply(format!("Could not start request: {error}").into());
        }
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

#[cfg(test)]
mod tests {
    use super::{answer, should_apply_result};
    use crate::protocol::Response;
    use std::io;

    #[test]
    fn late_results_cannot_replace_a_new_request() {
        assert!(should_apply_result(2, 2, "processing"));
        assert!(!should_apply_result(2, 1, "processing"));
        assert!(!should_apply_result(2, 2, "success"));
    }

    #[test]
    fn request_failures_return_to_an_error_state() {
        for result in [
            Err(io::Error::new(io::ErrorKind::TimedOut, "timeout")),
            Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Request is too large",
            )),
            Ok(Response::Error {
                message: "LLM request failed: offline".into(),
            }),
            Ok(Response::Pong),
        ] {
            assert_eq!(answer(result).0, "error");
        }
    }
}
