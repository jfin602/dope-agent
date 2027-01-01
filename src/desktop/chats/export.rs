//! Desktop transcript preview and explicit local Save. Tickets stay in RAM;
//! the daemon rechecks every source row and exact rendered bytes on Save.

use std::io;
use std::sync::{Arc, Mutex};

use sha2::{Digest, Sha256};
use slint::ComponentHandle;

use super::super::AssistantWindow;
use super::super::projects::{self, BrainScope};
use crate::protocol::{ChatExportTicket, ChatTurnRef, Request, Response};

type TicketStore = Arc<Mutex<Option<ChatExportTicket>>>;

fn matches_ui(ui: &AssistantWindow, scope: &BrainScope, ticket: &ChatExportTicket) -> bool {
    let selected_turn = ui.get_chat_export_only_turn().then(|| {
        (
            ui.get_chat_export_turn_id().to_string(),
            ui.get_chat_export_turn_revision().to_string(),
        )
    });
    let ticket_turn = ticket
        .turns
        .first()
        .map(|turn| (turn.exchange_id.to_string(), turn.revision.to_string()));
    projects::same_scope(ui, scope)
        && ticket.brain == scope.id
        && ticket.brain_epoch == scope.epoch
        && ui.get_chat_selected_id().as_str() == ticket.chat_id
        && ui.get_active_chat_epoch().parse::<i64>().ok() == Some(ticket.expected_chat_epoch)
        && ui.get_chat_export_include_tools() == ticket.include_tool_backed
        && selected_turn == ticket_turn
        && ui.get_chat_export_open()
}

fn read_preview(ticket: &ChatExportTicket) -> io::Result<String> {
    let mut markdown = String::with_capacity(ticket.bytes);
    let mut offset = 0;
    loop {
        let response = crate::ipc::request_with_approval(
            &Request::ChatExportRead {
                ticket: ticket.clone(),
                offset,
            },
            &mut |_, _| Ok(false),
        )?;
        match response {
            Response::ChatExportChunk {
                offset: returned,
                text,
                next_offset,
            } if returned == offset => {
                markdown.push_str(&text);
                if markdown.len() > ticket.bytes {
                    return Err(io::Error::other(
                        "Export preview exceeded its expected size",
                    ));
                }
                match next_offset {
                    Some(next) if next > offset => offset = next,
                    None => break,
                    _ => return Err(io::Error::other("Invalid export preview chunk")),
                }
            }
            Response::Error { message } => return Err(io::Error::other(message)),
            _ => return Err(io::Error::other("Unexpected export preview response")),
        }
    }
    if markdown.len() != ticket.bytes
        || format!("{:x}", Sha256::digest(markdown.as_bytes())) != ticket.sha256
    {
        return Err(io::Error::other("Export preview changed; preview again"));
    }
    Ok(markdown)
}

fn preview(window: slint::Weak<AssistantWindow>, tickets: TicketStore) {
    let Some(ui) = window.upgrade() else {
        return;
    };
    let Some(scope) = projects::scope(&ui) else {
        ui.set_chat_export_status("Brain unavailable".into());
        return;
    };
    if ui.get_chats_busy() {
        return;
    }
    let chat_id = ui.get_chat_selected_id().to_string();
    let Ok(chat_epoch) = ui.get_active_chat_epoch().parse::<i64>() else {
        ui.set_chat_export_status("Chat status unavailable".into());
        return;
    };
    let turns = if ui.get_chat_export_only_turn() {
        let (Ok(exchange_id), Ok(revision)) = (
            ui.get_chat_export_turn_id().parse::<i64>(),
            ui.get_chat_export_turn_revision().parse::<i64>(),
        ) else {
            ui.set_chat_export_status("Select a completed turn first".into());
            return;
        };
        vec![ChatTurnRef {
            chat_id: chat_id.clone(),
            exchange_id,
            revision,
        }]
    } else {
        Vec::new()
    };
    let include_tool_backed = ui.get_chat_export_include_tools();
    ui.set_chat_export_ready(false);
    ui.set_chat_export_preview("".into());
    ui.set_chat_export_status("Preparing exact preview...".into());
    ui.set_chats_busy(true);
    if let Ok(mut stored) = tickets.lock() {
        *stored = None;
    }
    std::thread::spawn(move || {
        let result = (|| -> io::Result<(ChatExportTicket, String)> {
            let response = crate::ipc::request_with_approval(
                &Request::ChatExportPreview {
                    brain: scope.id.clone(),
                    epoch: scope.epoch,
                    chat_id,
                    expected_chat_epoch: chat_epoch,
                    turns,
                    include_tool_backed,
                },
                &mut |_, _| Ok(false),
            )?;
            let ticket = match response {
                Response::ChatExportPrepared { ticket } => ticket,
                Response::Error { message } => return Err(io::Error::other(message)),
                _ => return Err(io::Error::other("Unexpected export ticket")),
            };
            let markdown = read_preview(&ticket)?;
            Ok((ticket, markdown))
        })();
        let _ = window.upgrade_in_event_loop(move |ui| {
            match result {
                Ok((ticket, markdown)) if matches_ui(&ui, &scope, &ticket) => {
                    ui.set_chat_export_preview(markdown.into());
                    ui.set_chat_export_status(format!(
                        "Exact preview: {} turn(s), {} tool-backed omitted, {} ineligible omitted, {}. Save creates an independent copy.",
                        ticket.included_turns, ticket.omitted_tool_backed,
                        ticket.omitted_ineligible, ticket.completeness,
                    ).into());
                    ui.set_chat_export_ready(true);
                    if let Ok(mut stored) = tickets.lock() { *stored = Some(ticket); }
                }
                Ok(_) => ui.set_chat_export_status("Selection changed; preview again".into()),
                Err(error) => ui.set_chat_export_status(error.to_string().into()),
            }
            ui.set_chats_busy(false);
        });
    });
}

fn save(window: slint::Weak<AssistantWindow>, tickets: TicketStore) {
    let Some(ui) = window.upgrade() else {
        return;
    };
    let Some(scope) = projects::scope(&ui) else {
        ui.set_chat_export_status("Brain unavailable".into());
        return;
    };
    if ui.get_chats_busy() || !ui.get_chat_export_ready() {
        return;
    }
    let ticket = tickets.lock().ok().and_then(|stored| stored.clone());
    let Some(ticket) = ticket.filter(|ticket| matches_ui(&ui, &scope, ticket)) else {
        ui.set_chat_export_ready(false);
        ui.set_chat_export_status("Selection changed; preview again".into());
        return;
    };
    ui.set_chats_busy(true);
    ui.set_chat_export_status("Choose a new Markdown filename...".into());
    std::thread::spawn(move || {
        let path = rfd::FileDialog::new()
            .add_filter("Markdown", &["md"])
            .set_file_name("dope-agent-chat.md")
            .save_file();
        let Some(path) = path else {
            let _ = window.upgrade_in_event_loop(|ui| {
                ui.set_chats_busy(false);
                ui.set_chat_export_status("Save cancelled".into());
            });
            return;
        };
        let Some(path) = path.to_str().map(str::to_owned) else {
            let _ = window.upgrade_in_event_loop(|ui| {
                ui.set_chats_busy(false);
                ui.set_chat_export_status("Choose a UTF-8 filename".into());
            });
            return;
        };
        let next_window = window.clone();
        let _ = window.upgrade_in_event_loop(move |ui| {
            if !matches_ui(&ui, &scope, &ticket) || !ui.get_chat_export_ready() {
                ui.set_chat_export_ready(false);
                ui.set_chat_export_status("Selection changed; preview again".into());
                ui.set_chats_busy(false);
                return;
            }
            // The picker can run for a long time; check the visible selection
            // again before asking the daemon to publish the chosen file.
            let response_scope = scope.clone();
            std::thread::spawn(move || {
                let response = crate::ipc::request_with_approval(
                    &Request::ChatExportSave { ticket: ticket.clone(), path },
                    &mut |_, _| Ok(false),
                );
                let _ = next_window.upgrade_in_event_loop(move |ui| {
                    if !projects::same_scope(&ui, &response_scope)
                        || ui.get_chat_selected_id().as_str() != ticket.chat_id
                    {
                        ui.set_chats_busy(false);
                        return;
                    }
                    match response {
                        Ok(Response::ChatExportSaved { path, bytes, sha256 })
                            if sha256 == ticket.sha256 && bytes == ticket.bytes => {
                                ui.set_chat_export_status(format!(
                                    "Saved {path}. This independent copy remains after chat deletion."
                                ).into());
                            }
                        Ok(Response::Error { message }) => {
                            ui.set_chat_export_ready(false);
                            ui.set_chat_export_status(message.into());
                        }
                        Ok(_) => ui.set_chat_export_status("Unexpected export save response".into()),
                        Err(error) => ui.set_chat_export_status(error.to_string().into()),
                    }
                    ui.set_chats_busy(false);
                });
            });
        });
    });
}

pub(super) fn wire(window: &AssistantWindow) {
    let tickets: TicketStore = Arc::new(Mutex::new(None));
    let preview_window = window.as_weak();
    let preview_tickets = tickets.clone();
    window.on_preview_chat_export(move || preview(preview_window.clone(), preview_tickets.clone()));
    let save_window = window.as_weak();
    window.on_save_chat_export(move || save(save_window.clone(), tickets.clone()));
}
