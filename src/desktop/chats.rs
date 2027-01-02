//! Owner chat controls for the existing Slint window. Labels change only
//! after the daemon returns the authoritative brain/chat status.

mod export;

use std::io;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::time::Duration;

use slint::{ComponentHandle, Model, ModelRc, Timer, TimerMode, VecModel};

use super::projects::{self, BrainScope};
use super::{AnswerBlock, AssistantWindow, ChatRow, ChatTurnRow, TranscriptTurnRow};
use crate::protocol::{ActivityTool, ChatTurnSummary, Request, Response, ToolPhase, TurnActivity};

const MAX_ACTIVITY_LINES: usize = 32;
const MAX_ACTIVITY_BYTES: usize = 2048;

/// Closed enum labels are the only activity text admitted to the Slint row.
/// No provider-controlled field or tool argument is formatted here.
fn activity_label(activity: TurnActivity) -> String {
    match activity {
        TurnActivity::ModelRequest => "Consulting model".into(),
        TurnActivity::RejectedCall => "Tool request rejected".into(),
        TurnActivity::Tool { tool, phase } => {
            let name = match tool {
                ActivityTool::Read => "Read file",
                ActivityTool::Inspect => "Inspect system",
                ActivityTool::Open => "Open target",
                ActivityTool::Write => "Write file",
                ActivityTool::WorkspaceRead => "Read project file",
                ActivityTool::WorkspaceList => "List project files",
                ActivityTool::RustDocs => "Look up Rust docs",
                ActivityTool::Diagnostic => "Run diagnostic",
            };
            let state = match phase {
                ToolPhase::Proposed => "proposed",
                ToolPhase::AwaitingApproval => "awaiting approval",
                ToolPhase::Approved => "approved",
                ToolPhase::NotApproved => "not approved",
                ToolPhase::Started => "started",
                ToolPhase::Succeeded => "succeeded",
                ToolPhase::Failed => "failed",
                ToolPhase::Rejected => "rejected",
            };
            format!("{name}: {state}")
        }
    }
}

fn bounded_activity(existing: &str, activity: TurnActivity) -> String {
    let label = activity_label(activity);
    if existing.lines().count() >= MAX_ACTIVITY_LINES
        || existing.len() + label.len() + usize::from(!existing.is_empty()) > MAX_ACTIVITY_BYTES
    {
        return existing.to_owned();
    }
    if existing.is_empty() {
        label
    } else {
        format!("{existing}\n{label}")
    }
}

pub(super) fn append_activity(ui: &AssistantWindow, activity: TurnActivity) {
    let next = bounded_activity(ui.get_current_work_details().as_str(), activity);
    ui.set_current_work_details(next.into());
}

fn chat_rows(entries: Vec<crate::protocol::ChatSummary>) -> ModelRc<ChatRow> {
    ModelRc::new(VecModel::from(
        entries
            .into_iter()
            .map(|chat| ChatRow {
                id: chat.id.into(),
                title: chat.title.into(),
                archived: chat.archived,
                completeness: chat.completeness.into(),
                use_saved_memory: chat.use_saved_memory,
            })
            .collect::<Vec<_>>(),
    ))
}

fn turn_rows(entries: Vec<crate::protocol::ChatTurnSummary>) -> ModelRc<ChatTurnRow> {
    ModelRc::new(VecModel::from(
        entries
            .into_iter()
            .map(|turn| ChatTurnRow {
                chat_id: turn.chat_id.into(),
                exchange_id: turn.exchange_id.to_string().into(),
                revision: turn.revision.to_string().into(),
                user_preview: turn.user_preview.into(),
                answer_preview: turn.answer_preview.into(),
                tool_backed: turn.tool_backed,
            })
            .collect::<Vec<_>>(),
    ))
}

/// The owner IPC is capped at 4 KiB, so assemble one complete saved turn from
/// validated chunks before placing it in the visible transcript.
fn read_turn(scope: &BrainScope, turn: &ChatTurnSummary) -> io::Result<TranscriptTurnRow> {
    let mut joined = String::new();
    let mut offset = 0;
    let mut user_bytes = None;
    loop {
        let response = crate::ipc::request_with_approval(
            &Request::ChatTurnText {
                brain: scope.id.clone(),
                epoch: scope.epoch,
                chat_id: turn.chat_id.clone(),
                exchange_id: turn.exchange_id,
                revision: turn.revision,
                offset,
            },
            &mut |_, _| Ok(false),
        )?;
        let Response::ChatTurnTextChunk {
            brain,
            brain_epoch,
            chat_id,
            exchange_id,
            revision,
            offset: returned,
            user_bytes: boundary,
            text,
            next_offset,
        } = response
        else {
            return Err(io::Error::other(
                "Transcript turn changed; refresh the chat",
            ));
        };
        if brain != scope.id
            || brain_epoch != scope.epoch
            || chat_id != turn.chat_id
            || exchange_id != turn.exchange_id
            || revision != turn.revision
            || returned != offset
            || user_bytes.is_some_and(|previous| previous != boundary)
            || joined.len() + text.len() > 256 * 1024
        {
            return Err(io::Error::other("Invalid transcript chunk"));
        }
        user_bytes = Some(boundary);
        joined.push_str(&text);
        match next_offset {
            Some(next) if next == joined.len() && next > offset => offset = next,
            None => break,
            _ => return Err(io::Error::other("Invalid transcript continuation")),
        }
    }
    let boundary = user_bytes.ok_or_else(|| io::Error::other("Empty transcript turn"))?;
    if !joined.is_char_boundary(boundary) {
        return Err(io::Error::other("Invalid transcript speaker boundary"));
    }
    let (user, answer) = joined.split_at(boundary);
    Ok(TranscriptTurnRow {
        turn_key: turn.turn_key.clone().unwrap_or_default().into(),
        exchange_id: turn.exchange_id.to_string().into(),
        created_at: turn.created_at.clone().into(),
        user: user.into(),
        answer: answer.into(),
        note: "".into(),
        work_status: "Finished".into(),
        work_elapsed: "".into(),
        work_expanded: false,
        work_details: "".into(),
    })
}

/// Preserve only same-turn, in-session disclosure state when an authoritative
/// transcript reload replaces text. The current turn remains a separate row.
fn reconcile_transcript(
    mut loaded: Vec<TranscriptTurnRow>,
    displayed: &[TranscriptTurnRow],
    current_key: &str,
) -> Vec<TranscriptTurnRow> {
    loaded.retain(|row| current_key.is_empty() || row.turn_key.as_str() != current_key);
    for row in &mut loaded {
        if row.turn_key.is_empty() {
            continue;
        }
        if let Some(old) = displayed.iter().find(|old| old.turn_key == row.turn_key) {
            row.work_status = old.work_status.clone();
            row.work_elapsed = old.work_elapsed.clone();
            row.work_expanded = old.work_expanded;
            row.work_details = old.work_details.clone();
        }
    }
    loaded
}

/// Load every retained completed turn for the active chat in chronological
/// order. The UI keeps rendering its current in-flight turn separately.
fn load_active_transcript(window: slint::Weak<AssistantWindow>) {
    let Some(ui) = window.upgrade() else {
        return;
    };
    let Some(scope) = projects::scope(&ui) else {
        return;
    };
    let chat_id = ui.get_active_chat_id().to_string();
    let chat_epoch = ui.get_active_chat_epoch().to_string();
    if chat_id.is_empty() || ui.get_private_chat_active() {
        return;
    }
    ui.set_transcript_status("Loading transcript...".into());
    drop(ui);
    std::thread::spawn(move || {
        let result = (|| -> io::Result<Vec<TranscriptTurnRow>> {
            let mut before_id = None;
            let mut newest_first = Vec::new();
            loop {
                let response = crate::ipc::request_with_approval(
                    &Request::ChatTurns {
                        brain: scope.id.clone(),
                        epoch: scope.epoch,
                        chat_id: chat_id.clone(),
                        before_id,
                    },
                    &mut |_, _| Ok(false),
                )?;
                let Response::ChatTurnPage {
                    brain,
                    brain_epoch,
                    chat_id: returned,
                    entries,
                    next_before,
                } = response
                else {
                    return Err(io::Error::other(
                        "Transcript page changed; refresh the chat",
                    ));
                };
                if brain != scope.id
                    || brain_epoch != scope.epoch
                    || returned != chat_id
                    || entries.len() > 4
                    || newest_first.len() + entries.len() > 500
                    || next_before
                        .is_some_and(|next| before_id.is_some_and(|before| next >= before))
                {
                    return Err(io::Error::other("Invalid transcript page"));
                }
                let mut last_id = before_id.unwrap_or(i64::MAX);
                for turn in entries {
                    if turn.exchange_id <= 0 || turn.exchange_id >= last_id {
                        return Err(io::Error::other("Invalid transcript order"));
                    }
                    last_id = turn.exchange_id;
                    newest_first.push(read_turn(&scope, &turn)?);
                }
                match next_before {
                    Some(next) if next == last_id => before_id = Some(next),
                    None => break,
                    Some(_) => return Err(io::Error::other("Invalid transcript page cursor")),
                }
            }
            newest_first.reverse();
            Ok(newest_first)
        })();
        let _ = window.upgrade_in_event_loop(move |ui| {
            if projects::same_scope(&ui, &scope)
                && ui.get_active_chat_id().as_str() == chat_id
                && ui.get_active_chat_epoch().as_str() == chat_epoch
                && !ui.get_private_chat_active()
            {
                match result {
                    Ok(rows) => {
                        let displayed: Vec<_> = ui.get_transcript_rows().iter().collect();
                        let rows = reconcile_transcript(
                            rows,
                            &displayed,
                            ui.get_current_turn_key().as_str(),
                        );
                        ui.set_transcript_rows(ModelRc::new(VecModel::from(rows)));
                        ui.set_transcript_status("".into());
                    }
                    Err(error) => ui.set_transcript_status(
                        format!("Could not load transcript: {error}").into(),
                    ),
                }
            }
        });
    });
}

/// Preserve the just-finished visible turn when the next one starts, including
/// an explicitly labeled unsaved error or private RAM answer.
pub(super) fn retain_visible_turn(ui: &AssistantWindow) {
    let user = ui.get_user_message();
    let answer = ui.get_reply();
    if user.is_empty() || answer.is_empty() {
        return;
    }
    let mut rows: Vec<TranscriptTurnRow> = ui.get_transcript_rows().iter().collect();
    let note = if ui.get_private_chat_active() || ui.get_private_next() {
        "Private RAM"
    } else if ui.get_inference_state().as_str() != "success" {
        "Not saved"
    } else {
        ""
    };
    rows.push(TranscriptTurnRow {
        turn_key: ui.get_current_turn_key(),
        exchange_id: "".into(),
        created_at: ui.get_current_turn_time(),
        user,
        answer,
        note: note.into(),
        work_status: match ui.get_inference_state().as_str() {
            "success" => "Finished",
            "settling" => "Settling",
            _ => "Failed",
        }
        .into(),
        work_elapsed: ui.get_current_work_elapsed(),
        work_expanded: ui.get_current_work_expanded(),
        work_details: ui.get_current_work_details(),
    });
    ui.set_transcript_rows(ModelRc::new(VecModel::from(rows)));
}

/// Drop all client-only details at a chat, brain or private-session boundary.
/// The daemon's saved transcript is loaded separately after the new scope is
/// confirmed; no old row or provisional answer may bridge that transition.
pub(super) fn clear_visible_turn(ui: &AssistantWindow) {
    ui.set_user_message("".into());
    ui.set_reply("".into());
    ui.set_provisional_reply("".into());
    ui.set_answer_blocks(ModelRc::new(VecModel::<AnswerBlock>::from(Vec::new())));
    ui.set_current_turn_id("".into());
    ui.set_current_turn_key("".into());
    ui.set_current_turn_time("".into());
    ui.set_current_work_expanded(true);
    ui.set_current_work_elapsed("".into());
    ui.set_current_work_details("".into());
    ui.set_answer_speak_ready(false);
    ui.set_request_progress("".into());
    ui.set_approval_summary("".into());
}

fn apply_status(ui: &AssistantWindow, response: Response, expected: &BrainScope) -> io::Result<()> {
    let Response::ChatStatus {
        brain,
        brain_epoch,
        chat,
        chat_epoch,
        private_active,
        usage,
    } = response
    else {
        return Err(io::Error::other("Unexpected chat status"));
    };
    if brain != expected.id || brain_epoch != expected.epoch || !projects::same_scope(ui, expected)
    {
        return Err(io::Error::new(
            io::ErrorKind::Interrupted,
            "Brain changed; refresh chats",
        ));
    }
    let old_id = ui.get_active_chat_id().to_string();
    let old_title = ui.get_active_chat_title().to_string();
    let old_private = ui.get_private_chat_active();
    let selected_active = ui.get_chat_selected_id().as_str() == chat.id;
    let selected_changed = selected_active
        && (ui.get_chat_selected_archived() != chat.archived
            || ui.get_chat_selected_memory() != chat.use_saved_memory);
    if !old_id.is_empty() && old_id != chat.id {
        // Keep the typed composer draft, but never show an answer or selected
        // other-chat reference beneath a different active chat.
        ui.set_chat_reference_id("".into());
        ui.set_chat_reference_chat_id("".into());
        ui.set_chat_reference_revision("".into());
        ui.set_private_next(false);
    }
    let entered_private_elsewhere = !old_private && private_active && !ui.get_private_next();
    if old_id != chat.id || (old_private && !private_active) || entered_private_elsewhere {
        // A chat or privacy boundary must never retain the prior transcript.
        clear_visible_turn(ui);
        ui.set_transcript_rows(ModelRc::new(
            VecModel::<TranscriptTurnRow>::from(Vec::new()),
        ));
        ui.set_transcript_status("".into());
        ui.invoke_reset_transcript_scroll();
    }
    ui.set_active_chat_id(chat.id.clone().into());
    ui.set_active_chat_title(chat.title.clone().into());
    ui.set_active_chat_epoch(chat_epoch.to_string().into());
    ui.set_private_chat_active(private_active);
    ui.set_chat_known(true);
    if (old_id != chat.id || old_private != private_active) && !private_active {
        load_active_transcript(ui.as_weak());
    }
    if selected_active {
        if ui.get_chat_title_input().as_str() == ui.get_chat_selected_title().as_str() {
            ui.set_chat_title_input(chat.title.clone().into());
        }
        ui.set_chat_selected_title(chat.title.into());
        ui.set_chat_selected_archived(chat.archived);
        ui.set_chat_selected_memory(chat.use_saved_memory);
    }
    if ui.get_chats_open()
        && !ui.get_chats_busy()
        && (old_id != ui.get_active_chat_id().as_str()
            || old_title != ui.get_active_chat_title().as_str()
            || selected_changed)
    {
        ui.invoke_load_chats();
    }
    if usage.active_chat_unsaved_gaps > 0 && ui.get_chats_status().is_empty() {
        ui.set_chats_status(
            format!(
                "This chat has {} unsaved turn(s); its transcript is incomplete.",
                usage.active_chat_unsaved_gaps
            )
            .into(),
        );
    }
    Ok(())
}

fn refresh_status(window: slint::Weak<AssistantWindow>, busy: Arc<AtomicBool>) {
    if busy.swap(true, Ordering::AcqRel) {
        return;
    }
    let Some(ui) = window.upgrade() else {
        busy.store(false, Ordering::Release);
        return;
    };
    if !ui.get_brain_known() || ui.get_chats_busy() {
        busy.store(false, Ordering::Release);
        return;
    }
    let Some(expected) = projects::scope(&ui) else {
        busy.store(false, Ordering::Release);
        return;
    };
    drop(ui);
    std::thread::spawn(move || {
        let result = crate::ipc::request_with_approval(&Request::ChatStatus, &mut |_, _| Ok(false));
        let _ = window.upgrade_in_event_loop(move |ui| {
            if !ui.get_chats_busy() {
                match result {
                    Ok(response @ Response::ChatStatus { .. }) => {
                        let _ = apply_status(&ui, response, &expected);
                    }
                    _ => {
                        ui.set_chat_known(false);
                    }
                }
            }
            busy.store(false, Ordering::Release);
        });
    });
}

fn load_page(window: slint::Weak<AssistantWindow>, after_id: Option<String>) {
    let Some(ui) = window.upgrade() else {
        return;
    };
    let Some(scope) = projects::scope(&ui) else {
        ui.set_chats_status("Brain unavailable".into());
        return;
    };
    if ui.get_chats_busy() {
        return;
    }
    let query = ui.get_chat_query().to_string();
    ui.set_chats_busy(true);
    drop(ui);
    std::thread::spawn(move || {
        let response = crate::ipc::request_with_approval(
            &Request::ChatList {
                brain: scope.id.clone(),
                epoch: scope.epoch,
                after_id,
                query: (!query.trim().is_empty()).then_some(query),
            },
            &mut |_, _| Ok(false),
        );
        let _ = window.upgrade_in_event_loop(move |ui| {
            if projects::same_scope(&ui, &scope) {
                match response {
                    Ok(Response::ChatPage {
                        brain,
                        brain_epoch,
                        entries,
                        next_after,
                    }) if brain == scope.id && brain_epoch == scope.epoch => {
                        ui.set_chat_rows(chat_rows(entries));
                        ui.set_chat_next_after(next_after.unwrap_or_default().into());
                        ui.set_chats_status("".into());
                    }
                    Ok(Response::Error { message }) => ui.set_chats_status(message.into()),
                    Ok(_) => ui.set_chats_status("Chat list changed; refresh".into()),
                    Err(error) => ui.set_chats_status(error.to_string().into()),
                }
            }
            ui.set_chats_busy(false);
        });
    });
}

fn load_turns(window: slint::Weak<AssistantWindow>, before_id: Option<i64>) {
    let Some(ui) = window.upgrade() else {
        return;
    };
    let Some(scope) = projects::scope(&ui) else {
        return;
    };
    let chat_id = ui.get_chat_selected_id().to_string();
    if chat_id.is_empty() || ui.get_chats_busy() {
        return;
    }
    ui.set_chats_busy(true);
    drop(ui);
    std::thread::spawn(move || {
        let response = crate::ipc::request_with_approval(
            &Request::ChatTurns {
                brain: scope.id.clone(),
                epoch: scope.epoch,
                chat_id: chat_id.clone(),
                before_id,
            },
            &mut |_, _| Ok(false),
        );
        let _ = window.upgrade_in_event_loop(move |ui| {
            if projects::same_scope(&ui, &scope) && ui.get_chat_selected_id().as_str() == chat_id {
                match response {
                    Ok(Response::ChatTurnPage {
                        brain,
                        brain_epoch,
                        entries,
                        next_before,
                        ..
                    }) if brain == scope.id && brain_epoch == scope.epoch => {
                        ui.set_chat_turn_rows(turn_rows(entries));
                        ui.set_chat_turn_before(
                            next_before
                                .map_or_else(String::new, |id| id.to_string())
                                .into(),
                        );
                    }
                    Ok(Response::Error { message }) => ui.set_chats_status(message.into()),
                    Ok(_) => ui.set_chats_status("Turn list changed; refresh".into()),
                    Err(error) => ui.set_chats_status(error.to_string().into()),
                }
            }
            ui.set_chats_busy(false);
        });
    });
}

fn mutation_request(ui: &AssistantWindow, scope: &BrainScope, action: &str) -> io::Result<Request> {
    let expected_chat_epoch = ui
        .get_active_chat_epoch()
        .parse::<i64>()
        .map_err(|_| io::Error::other("Chat status unavailable"))?;
    let chat_id = ui.get_active_chat_id().to_string();
    let selected = ui.get_chat_selected_id().to_string();
    let request = match action {
        "select" => Request::ChatSelect {
            brain: scope.id.clone(),
            epoch: scope.epoch,
            chat_id: selected,
            expected_chat_epoch,
        },
        "rename" => Request::ChatRename {
            brain: scope.id.clone(),
            epoch: scope.epoch,
            chat_id,
            expected_chat_epoch,
            title: ui.get_chat_title_input().to_string(),
        },
        "archive" => Request::ChatArchive {
            brain: scope.id.clone(),
            epoch: scope.epoch,
            chat_id,
            expected_chat_epoch,
            archived: !ui.get_chat_selected_archived(),
        },
        "toggle-memory" => Request::ChatSavedMemory {
            brain: scope.id.clone(),
            epoch: scope.epoch,
            chat_id,
            expected_chat_epoch,
            enabled: !ui.get_chat_selected_memory(),
        },
        "clear" => Request::ChatClear {
            brain: scope.id.clone(),
            epoch: scope.epoch,
            chat_id,
            expected_chat_epoch,
        },
        "confirm-delete" => Request::ChatDelete {
            brain: scope.id.clone(),
            epoch: scope.epoch,
            chat_id: selected.clone(),
            expected_chat_epoch,
            confirm_id: selected,
        },
        _ => return Err(io::Error::other("Unknown chat action")),
    };
    Ok(request)
}

fn run_action(window: slint::Weak<AssistantWindow>, action: String) {
    if action == "more" {
        let Some(ui) = window.upgrade() else {
            return;
        };
        let cursor = ui.get_chat_next_after().to_string();
        if !cursor.is_empty() {
            drop(ui);
            load_page(window, Some(cursor));
        }
        return;
    }
    if action == "more-turns" {
        let Some(ui) = window.upgrade() else {
            return;
        };
        let cursor = ui.get_chat_turn_before().parse::<i64>().ok();
        if cursor.is_some() {
            drop(ui);
            load_turns(window, cursor);
        }
        return;
    }
    let Some(ui) = window.upgrade() else {
        return;
    };
    let Some(scope) = projects::scope(&ui) else {
        ui.set_chats_status("Brain unavailable".into());
        return;
    };
    if ui.get_chats_busy() || !ui.get_chat_known() {
        return;
    }
    let request = if action == "new-and-select" || action == "close-private" {
        None
    } else {
        match mutation_request(&ui, &scope, &action) {
            Ok(request) => Some(request),
            Err(error) => {
                ui.set_chats_status(error.to_string().into());
                return;
            }
        }
    };
    let chat_epoch = ui.get_active_chat_epoch().parse::<i64>().ok();
    ui.set_chats_busy(true);
    ui.set_chats_status("Waiting for the agent...".into());
    drop(ui);
    std::thread::spawn(move || {
        let response = if action == "new-and-select" {
            match (
                chat_epoch,
                crate::ipc::request_with_approval(
                    &Request::ChatCreate {
                        brain: scope.id.clone(),
                        epoch: scope.epoch,
                        title: "New chat".into(),
                    },
                    &mut |_, _| Ok(false),
                ),
            ) {
                (Some(chat_epoch), Ok(Response::ChatCreated { chat, .. })) => {
                    crate::ipc::request_with_approval(
                        &Request::ChatSelect {
                            brain: scope.id.clone(),
                            epoch: scope.epoch,
                            chat_id: chat.id,
                            expected_chat_epoch: chat_epoch,
                        },
                        &mut |_, _| Ok(false),
                    )
                }
                (_, other) => other,
            }
        } else {
            crate::ipc::request_with_approval(
                &request.unwrap_or(Request::PrivateChatClose),
                &mut |_, _| Ok(false),
            )
        };
        let _ = window.upgrade_in_event_loop(move |ui| {
            let mut reload = false;
            if projects::same_scope(&ui, &scope) {
                match response {
                    Ok(status @ Response::ChatStatus { .. }) => {
                        if apply_status(&ui, status, &scope).is_ok() {
                            ui.set_chats_status("Chat updated".into());
                            ui.set_chat_confirming(false);
                            if matches!(
                                action.as_str(),
                                "new-and-select" | "select" | "confirm-delete"
                            ) {
                                ui.set_chat_selected_id(ui.get_active_chat_id());
                                ui.set_chat_selected_title(ui.get_active_chat_title());
                                ui.set_chat_turn_rows(ModelRc::new(VecModel::<ChatTurnRow>::from(
                                    Vec::new(),
                                )));
                                ui.set_chat_turn_before("".into());
                            }
                            reload = true;
                        }
                    }
                    Ok(Response::Message { text }) if action == "close-private" => {
                        ui.set_private_chat_active(false);
                        ui.set_private_next(false);
                        clear_visible_turn(&ui);
                        ui.set_transcript_rows(ModelRc::new(VecModel::<TranscriptTurnRow>::from(
                            Vec::new(),
                        )));
                        ui.set_transcript_status("".into());
                        ui.invoke_reset_transcript_scroll();
                        ui.set_answer_blocks(ModelRc::new(VecModel::<AnswerBlock>::from(
                            Vec::new(),
                        )));
                        ui.set_chats_status(text.into());
                        load_active_transcript(ui.as_weak());
                    }
                    Ok(Response::Error { message }) => ui.set_chats_status(message.into()),
                    Ok(_) => ui.set_chats_status("Chat changed; refresh status".into()),
                    Err(error) => ui.set_chats_status(error.to_string().into()),
                }
            }
            ui.set_chats_busy(false);
            if reload {
                ui.invoke_load_chats();
            }
        });
    });
}

pub(super) fn wire(window: &AssistantWindow) -> Timer {
    export::wire(window);
    let toggle_window = window.as_weak();
    window.on_toggle_turn_working(move |index| {
        let Some(ui) = toggle_window.upgrade() else {
            return;
        };
        let rows = ui.get_transcript_rows();
        let Some(mut row) = rows.row_data(index as usize) else {
            return;
        };
        row.work_expanded = !row.work_expanded;
        rows.set_row_data(index as usize, row);
    });
    let busy = Arc::new(AtomicBool::new(false));
    let status_window = window.as_weak();
    refresh_status(status_window.clone(), busy.clone());
    let timer = Timer::default();
    timer.start(
        TimerMode::Repeated,
        Duration::from_millis(1500),
        move || {
            refresh_status(status_window.clone(), busy.clone());
        },
    );
    let list_window = window.as_weak();
    window.on_load_chats(move || load_page(list_window.clone(), None));
    let turns_window = window.as_weak();
    window.on_load_chat_turns(move || load_turns(turns_window.clone(), None));
    let action_window = window.as_weak();
    window.on_chat_action(move |action| run_action(action_window.clone(), action.to_string()));
    timer
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(key: &str, answer: &str) -> TranscriptTurnRow {
        TranscriptTurnRow {
            turn_key: key.into(),
            exchange_id: "1".into(),
            created_at: "2027-01-01T00:00:00.000Z".into(),
            user: "Question".into(),
            answer: answer.into(),
            note: "".into(),
            work_status: "Finished".into(),
            work_elapsed: "".into(),
            work_expanded: false,
            work_details: "".into(),
        }
    }

    #[test]
    fn reload_keeps_only_matching_in_session_work_and_authoritative_text() {
        let mut old = row("a", "old answer");
        old.work_elapsed = "2.4s".into();
        old.work_details = "Verified activity".into();
        old.work_expanded = true;
        let loaded = vec![row("a", "saved answer"), row("b", "other answer")];
        let merged = reconcile_transcript(loaded, &[old], "");
        assert_eq!(merged[0].answer.as_str(), "saved answer");
        assert_eq!(merged[0].work_elapsed.as_str(), "2.4s");
        assert_eq!(merged[0].work_details.as_str(), "Verified activity");
        assert!(merged[0].work_expanded);
        assert!(merged[1].work_details.is_empty());
        assert!(merged[1].work_elapsed.is_empty());
    }

    #[test]
    fn reload_does_not_duplicate_current_turn() {
        let rows = reconcile_transcript(
            vec![row("old", "one"), row("current", "two")],
            &[],
            "current",
        );
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].turn_key.as_str(), "old");
    }

    #[test]
    fn activity_labels_are_static_and_bounded() {
        let proposed = TurnActivity::Tool {
            tool: ActivityTool::Write,
            phase: ToolPhase::Proposed,
        };
        let denied = TurnActivity::Tool {
            tool: ActivityTool::Write,
            phase: ToolPhase::NotApproved,
        };
        let mut details = bounded_activity("", proposed);
        details = bounded_activity(&details, denied);
        assert_eq!(details, "Write file: proposed\nWrite file: not approved");
        assert!(!details.contains("/secret"));
        for _ in 0..100 {
            details = bounded_activity(&details, TurnActivity::ModelRequest);
        }
        assert_eq!(details.lines().count(), MAX_ACTIVITY_LINES);
        assert!(details.len() <= MAX_ACTIVITY_BYTES);
    }

    #[test]
    #[ignore = "requires disposable X11 display"]
    fn private_closure_clears_visible_details_and_retained_text_is_unchanged() {
        let ui = AssistantWindow::new().unwrap();
        let long_answer = "answer 🦀 ".repeat(3000);
        ui.set_user_message("private question".into());
        ui.set_reply(long_answer.clone().into());
        ui.set_current_turn_key("private-key".into());
        ui.set_current_work_details("Safe activity".into());
        ui.set_inference_state("error".into());
        ui.set_private_next(true);
        retain_visible_turn(&ui);
        let retained = ui.get_transcript_rows().row_data(0).unwrap();
        assert_eq!(retained.answer.as_str(), long_answer);
        assert_eq!(retained.note.as_str(), "Private RAM");
        assert_eq!(retained.work_status.as_str(), "Failed");
        clear_visible_turn(&ui);
        ui.set_transcript_rows(ModelRc::new(
            VecModel::<TranscriptTurnRow>::from(Vec::new()),
        ));
        assert!(ui.get_user_message().is_empty());
        assert!(ui.get_current_work_details().is_empty());
        assert_eq!(ui.get_transcript_rows().row_count(), 0);
    }

    #[test]
    #[ignore = "requires disposable X11 display"]
    fn chat_switch_does_not_attach_old_turn_to_the_new_chat() {
        let ui = AssistantWindow::new().unwrap();
        ui.set_brain_known(true);
        ui.set_active_brain_epoch("1".into());
        ui.set_active_chat_id("old".into());
        ui.set_user_message("old request".into());
        ui.set_reply("old answer".into());
        ui.set_current_work_details("old activity".into());
        let response = Response::ChatStatus {
            brain: crate::protocol::BrainId::General,
            brain_epoch: 1,
            chat: crate::protocol::ChatSummary {
                id: "new".into(),
                title: "New chat".into(),
                created_at: "2027-01-01T00:00:00.000Z".into(),
                updated_at: "2027-01-01T00:00:00.000Z".into(),
                archived: false,
                use_saved_memory: false,
                completeness: "complete".into(),
            },
            chat_epoch: 2,
            usage: crate::protocol::ChatUsage {
                retained_turns: 0,
                turn_limit: 10,
                payload_bytes: 0,
                payload_limit_bytes: 1024,
                active_chat_unsaved_gaps: 0,
            },
            private_active: true,
        };
        apply_status(
            &ui,
            response,
            &BrainScope {
                id: crate::protocol::BrainId::General,
                epoch: 1,
            },
        )
        .unwrap();
        assert_eq!(ui.get_active_chat_id().as_str(), "new");
        assert!(ui.get_user_message().is_empty());
        assert!(ui.get_reply().is_empty());
        assert!(ui.get_current_work_details().is_empty());
    }
}
