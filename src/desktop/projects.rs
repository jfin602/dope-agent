//! In-window project management. The daemon owns all registration changes;
//! this page only displays confirmed responses and relays one-use approvals.

use std::io;
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, AtomicU64, Ordering},
    mpsc,
};
use std::time::Duration;

use slint::{ComponentHandle, ModelRc, Timer, TimerMode, VecModel};

use super::{AssistantWindow, MemoryRow, ProjectRow};
use crate::protocol::{BrainId, ProjectEntry, Request, Response};

type PendingConfirmation = Arc<Mutex<Option<mpsc::Sender<bool>>>>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct BrainScope {
    pub(super) id: BrainId,
    pub(super) epoch: u64,
}

/// UI labels are advisory; every request also echoes this daemon-issued token
/// so a second client cannot retarget a pending Ask or Memory operation.
pub(super) fn scope(ui: &AssistantWindow) -> Option<BrainScope> {
    if !ui.get_brain_known() {
        return None;
    }
    let epoch = ui.get_active_brain_epoch().parse().ok()?;
    let id = ui.get_active_brain_id().to_string();
    Some(BrainScope {
        id: if id.is_empty() {
            BrainId::General
        } else {
            BrainId::Project(id)
        },
        epoch,
    })
}

pub(super) fn same_scope(ui: &AssistantWindow, expected: &BrainScope) -> bool {
    scope(ui).as_ref() == Some(expected)
}

fn apply_status(
    ui: &AssistantWindow,
    response: Response,
    turns: &AtomicU64,
    memory: &AtomicU64,
) -> io::Result<()> {
    let Response::BrainStatus {
        brain,
        name,
        root,
        epoch,
        read_granted,
    } = response
    else {
        return Err(io::Error::other("Unexpected brain status"));
    };
    let project_id = match &brain {
        BrainId::General if root.is_none() && !read_granted => String::new(),
        BrainId::Project(id) if root.is_some() && read_granted => id.clone(),
        _ => return Err(io::Error::other("Brain status has no valid read grant")),
    };
    let old_epoch = ui.get_active_brain_epoch().to_string();
    let changed = !old_epoch.is_empty()
        && (ui.get_active_brain_id().as_str() != project_id || old_epoch != epoch.to_string());
    if changed {
        // A second desktop or CLI can switch brains. Discard pending UI
        // callbacks before showing a new title, and never display old rows or
        // an old answer under the new project's name.
        let request_active = matches!(
            ui.get_inference_state().as_str(),
            "processing" | "approval" | "settling"
        );
        if request_active {
            // An approval may be waiting in the desktop worker. Deny it now
            // so it does not keep the old brain leased until its timeout.
            ui.invoke_deny_action();
        }
        turns.fetch_add(1, Ordering::AcqRel);
        memory.fetch_add(1, Ordering::AcqRel);
        if !matches!(ui.get_voice_state().as_str(), "idle" | "error") {
            ui.invoke_voice_cancel();
        }
        ui.set_memory_rows(ModelRc::new(VecModel::<MemoryRow>::from(Vec::new())));
        ui.set_chat_known(false);
        ui.set_active_chat_id("".into());
        ui.set_active_chat_title("".into());
        ui.set_active_chat_epoch("".into());
        ui.set_private_chat_active(false);
        ui.set_chat_reference_id("".into());
        ui.set_chat_reference_chat_id("".into());
        ui.set_chat_reference_revision("".into());
        ui.set_chat_rows(ModelRc::new(VecModel::from(Vec::new())));
        ui.set_chat_turn_rows(ModelRc::new(VecModel::from(Vec::new())));
        ui.set_transcript_rows(ModelRc::new(VecModel::from(Vec::new())));
        ui.set_transcript_status("".into());
        ui.set_chat_selected_id("".into());
        ui.set_chat_selected_title("".into());
        ui.set_chat_next_after("".into());
        ui.set_chat_turn_before("".into());
        ui.set_project_terminal_enabled(false);
        ui.set_project_terminal_sandbox("checking".into());
        ui.set_project_docs_summary("".into());
        ui.set_project_knowledge_summary("".into());
        ui.set_project_facts_summary("".into());
        ui.set_memory_busy(false);
        ui.set_memory_selected_id("".into());
        ui.set_memory_selected_revision("".into());
        ui.set_memory_next_before("".into());
        ui.set_memory_detail("".into());
        ui.set_memory_confirming(false);
        ui.set_memory_dormant(false);
        ui.set_read_path("".into());
        ui.set_write_path("".into());
        ui.set_image_path("".into());
        ui.set_attachment_name("".into());
        super::chats::clear_visible_turn(ui);
        if request_active {
            ui.set_inference_state("error".into());
            ui.set_status("Project scope changed; the previous answer was discarded.".into());
        }
    }
    ui.set_active_brain_id(project_id.into());
    ui.set_active_brain_epoch(epoch.to_string().into());
    ui.set_active_brain_name(name.into());
    ui.set_active_brain_root(root.unwrap_or_default().into());
    ui.set_brain_known(true);
    if changed && ui.get_memory_open() {
        ui.invoke_load_memory();
    }
    Ok(())
}

fn apply_terminal_status(ui: &AssistantWindow, response: Response) {
    if let Response::TerminalStatus {
        brain,
        epoch,
        enabled,
        sandbox,
        ..
    } = response
    {
        let shown_brain = if ui.get_active_brain_id().is_empty() {
            BrainId::General
        } else {
            BrainId::Project(ui.get_active_brain_id().to_string())
        };
        if ui.get_brain_known()
            && brain == shown_brain
            && epoch.to_string() == ui.get_active_brain_epoch().as_str()
        {
            ui.set_project_terminal_enabled(enabled);
            ui.set_project_terminal_sandbox(sandbox.into());
            return;
        }
    }
    ui.set_project_terminal_enabled(false);
    ui.set_project_terminal_sandbox("unavailable".into());
}

fn mark_status_unavailable(
    ui: &AssistantWindow,
    turns: &AtomicU64,
    memory: &AtomicU64,
    message: String,
) {
    // A disconnected or unhealthy daemon cannot attest to the currently
    // selected brain. Keep old text out of later callbacks until it can.
    if ui.get_brain_known() {
        let request_active = matches!(
            ui.get_inference_state().as_str(),
            "processing" | "approval" | "settling"
        );
        if request_active {
            ui.invoke_deny_action();
        }
        turns.fetch_add(1, Ordering::AcqRel);
        memory.fetch_add(1, Ordering::AcqRel);
        if !matches!(ui.get_voice_state().as_str(), "idle" | "error") {
            ui.invoke_voice_cancel();
        }
        ui.set_memory_rows(ModelRc::new(VecModel::<MemoryRow>::from(Vec::new())));
        ui.set_memory_busy(false);
        ui.set_memory_confirming(false);
        ui.set_request_progress("".into());
        ui.set_provisional_reply("".into());
        ui.set_approval_summary("".into());
        if request_active {
            ui.set_inference_state("error".into());
        }
    }
    ui.set_brain_known(false);
    ui.set_chat_known(false);
    ui.set_active_chat_id("".into());
    ui.set_active_chat_title("".into());
    ui.set_active_chat_epoch("".into());
    ui.set_private_chat_active(false);
    ui.set_chat_reference_id("".into());
    ui.set_chat_reference_chat_id("".into());
    ui.set_chat_reference_revision("".into());
    ui.set_project_terminal_enabled(false);
    ui.set_project_terminal_sandbox("unavailable".into());
    ui.set_project_docs_summary("".into());
    ui.set_project_knowledge_summary("".into());
    ui.set_project_facts_summary("".into());
    ui.set_status(message.into());
}

fn apply_knowledge_status(ui: &AssistantWindow, response: Response) {
    let Response::ProjectKnowledgeStatus {
        brain,
        epoch,
        phase,
        processed,
        pending,
        error,
        facts,
    } = response
    else {
        return;
    };
    if scope(ui).as_ref() != Some(&BrainScope { id: brain, epoch }) {
        return;
    }
    let detail = error.map_or_else(String::new, |value| format!("; {value}"));
    ui.set_project_knowledge_summary(
        format!("Knowledge: {phase}; processed {processed}; pending {pending}{detail}").into(),
    );
    let lines = facts
        .into_iter()
        .map(|fact| {
            format!(
                "#{} {} · {} · {} · {}",
                fact.id, fact.user_preview, fact.uncertainty, fact.created_at, fact.provenance,
            )
        })
        .collect::<Vec<_>>();
    ui.set_project_facts_summary(if lines.is_empty() {
        "No current source-backed facts. Open Memory to inspect records.".into()
    } else {
        lines.join("\n").into()
    });
}

fn apply_docs(ui: &AssistantWindow, response: Response) {
    if let Response::ProjectDocs {
        brain,
        epoch,
        entries,
        unavailable,
        skipped,
        truncated,
    } = response
        && scope(ui).as_ref() == Some(&BrainScope { id: brain, epoch })
    {
        let names = entries
            .iter()
            .map(|entry| entry.path.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        ui.set_project_docs_summary(
            format!(
                "Docs: {} found ({names}); {unavailable} unavailable; {skipped} skipped; {}",
                entries.len(),
                if truncated {
                    "partial coverage"
                } else {
                    "bounded coverage"
                },
            )
            .into(),
        );
    }
}

fn refresh_status(
    window: slint::Weak<AssistantWindow>,
    turns: Arc<AtomicU64>,
    memory: Arc<AtomicU64>,
    revision: Arc<AtomicU64>,
    busy: Arc<AtomicBool>,
) {
    if busy.swap(true, Ordering::AcqRel) {
        return;
    }
    let captured = revision.load(Ordering::Acquire);
    let projects_open = window.upgrade().is_some_and(|ui| ui.get_projects_open());
    let result_window = window.clone();
    let worker_busy = busy.clone();
    let spawn = std::thread::Builder::new()
        .name("desktop-brain-status".into())
        .spawn(move || {
            let result =
                crate::ipc::request_with_approval(&Request::BrainStatus, &mut |_, _| Ok(false));
            let terminal =
                crate::ipc::request_with_approval(&Request::TerminalStatus, &mut |_, _| Ok(false));
            let knowledge = match &result {
                Ok(Response::BrainStatus {
                    brain: BrainId::Project(id),
                    epoch,
                    ..
                }) if projects_open => Some(crate::ipc::request_with_approval(
                    &Request::ProjectKnowledgeStatus {
                        brain: BrainId::Project(id.clone()),
                        epoch: *epoch,
                    },
                    &mut |_, _| Ok(false),
                )),
                _ => None,
            };
            let callback_busy = worker_busy.clone();
            if result_window
                .upgrade_in_event_loop(move |ui| {
                    callback_busy.store(false, Ordering::Release);
                    if revision.load(Ordering::Acquire) != captured {
                        return;
                    }
                    match result {
                        Ok(response) => {
                            if let Err(error) = apply_status(&ui, response, &turns, &memory) {
                                mark_status_unavailable(
                                    &ui,
                                    &turns,
                                    &memory,
                                    format!("Project status unavailable: {error}"),
                                );
                            } else if let Ok(terminal) = terminal {
                                apply_terminal_status(&ui, terminal);
                                match knowledge {
                                    Some(Ok(Response::Error { message }))
                                        if !ui.get_active_brain_id().is_empty() =>
                                    {
                                        ui.set_project_knowledge_summary(
                                            format!("Knowledge unavailable: {message}").into(),
                                        )
                                    }
                                    Some(Ok(knowledge)) => apply_knowledge_status(&ui, knowledge),
                                    Some(Err(error)) => ui.set_project_knowledge_summary(
                                        format!("Knowledge unavailable: {error}").into(),
                                    ),
                                    None => {}
                                }
                            } else {
                                apply_terminal_status(
                                    &ui,
                                    Response::Error {
                                        message: "Terminal status unavailable".into(),
                                    },
                                );
                            }
                        }
                        Err(error) => {
                            mark_status_unavailable(
                                &ui,
                                &turns,
                                &memory,
                                format!("Agent connection unavailable: {error}"),
                            );
                        }
                    }
                })
                .is_err()
            {
                worker_busy.store(false, Ordering::Release);
            }
        });
    if spawn.is_err() {
        busy.store(false, Ordering::Release);
    }
}

/// Fetch bounded pages. A malformed or unhealthy registration is reported by
/// opaque ID and cannot become a selected row in the desktop client.
fn fetch_projects() -> io::Result<(Vec<ProjectEntry>, Vec<String>)> {
    let mut entries = Vec::new();
    let mut invalid = Vec::new();
    let mut cursor = None;
    for _ in 0..100 {
        let response = crate::ipc::request_with_approval(
            &Request::ProjectList {
                after_id: cursor.clone(),
            },
            &mut |_, _| Ok(false),
        )?;
        match response {
            Response::ProjectPage {
                entries: page,
                next_after_id,
                invalid_ids,
            } => {
                entries.extend(page);
                invalid.extend(invalid_ids);
                if let Some(next) = next_after_id {
                    cursor = Some(next);
                } else {
                    invalid.sort();
                    invalid.dedup();
                    return Ok((entries, invalid));
                }
            }
            Response::Error { message } => return Err(io::Error::other(message)),
            _ => return Err(io::Error::other("Unexpected project list response")),
        }
    }
    Err(io::Error::other(
        "Project list exceeds the desktop page limit",
    ))
}

fn show_projects(ui: &AssistantWindow, entries: Vec<ProjectEntry>, invalid: Vec<String>) {
    let selected = ui.get_project_selected_id().to_string();
    // Preserve a row the user deliberately chose. On first open, select the
    // daemon's active project so its full name and root are visible even when
    // the compact header has to elide a long title.
    let current = entries
        .iter()
        .find(|entry| entry.id == selected)
        .or_else(|| {
            let active = ui.get_active_brain_id();
            entries.iter().find(|entry| entry.id == active.as_str())
        });
    if let Some(project) = current {
        ui.set_project_selected_id(project.id.clone().into());
        ui.set_project_selected_name(project.name.clone().into());
        ui.set_project_selected_root(project.root.clone().into());
        ui.set_project_selected_database(project.database_path.clone().into());
        ui.set_project_selected_active(project.active);
    } else {
        ui.set_project_selected_id("".into());
        ui.set_project_selected_name("".into());
        ui.set_project_selected_root("".into());
        ui.set_project_selected_database("".into());
        ui.set_project_selected_active(false);
    }
    let rows = entries
        .into_iter()
        .map(|project| ProjectRow {
            id: project.id.into(),
            name: project.name.into(),
            root: project.root.into(),
            database_path: project.database_path.into(),
            active: project.active,
        })
        .collect::<Vec<_>>();
    ui.set_project_rows(ModelRc::new(VecModel::from(rows)));
    if !invalid.is_empty() {
        ui.set_projects_status(
            format!(
                "{} invalid project entry/entries: {}",
                invalid.len(),
                invalid.join(", ")
            )
            .into(),
        );
    }
}

fn request_for_action(ui: &AssistantWindow, action: &str) -> io::Result<Request> {
    let id = ui.get_project_selected_id().to_string();
    let name = ui.get_project_name_input().to_string();
    let root = ui.get_project_root_input().to_string();
    let folder = ui.get_project_folder_input().to_string();
    let request = match action {
        "existing" => Request::ProjectCreate { name, root },
        "new" => Request::ProjectCreateNew {
            name,
            parent: root,
            folder,
        },
        "rename" if !id.is_empty() => Request::ProjectRename { id, name },
        "relink" if !id.is_empty() => Request::ProjectRelink { id, root },
        "unregister" if !id.is_empty() => Request::ProjectUnregister { id },
        "restore" if !id.is_empty() => Request::ProjectRestore { id },
        "delete" if !id.is_empty() => Request::ProjectDeleteBrain { id },
        "select" if !id.is_empty() => Request::ProjectSelect { id },
        "general" => Request::ProjectGeneral,
        "terminal_on" | "terminal_off" => {
            let scope = scope(ui).ok_or_else(|| io::Error::other("Project status unavailable"))?;
            if !matches!(scope.id, BrainId::Project(_)) {
                return Err(io::Error::other("Select a project first"));
            }
            Request::TerminalChange {
                brain: scope.id,
                epoch: scope.epoch,
                enable: action == "terminal_on",
            }
        }
        "refresh_knowledge" => {
            let selected =
                scope(ui).ok_or_else(|| io::Error::other("Project status unavailable"))?;
            if !matches!(&selected.id, BrainId::Project(_)) {
                return Err(io::Error::other("Select a project first"));
            }
            Request::ProjectKnowledgeRefresh {
                brain: selected.id,
                epoch: selected.epoch,
            }
        }
        _ => {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Select a project",
            ));
        }
    };
    Ok(request)
}

fn ask_visible_confirmation(
    window: &slint::Weak<AssistantWindow>,
    pending: &PendingConfirmation,
    summary: &str,
) -> io::Result<bool> {
    let (sender, receiver) = mpsc::channel();
    {
        let mut slot = pending
            .lock()
            .map_err(|_| io::Error::other("Project confirmation unavailable"))?;
        *slot = Some(sender);
    }
    let summary = summary.to_owned();
    window
        .upgrade_in_event_loop(move |ui| {
            if ui.get_projects_open() && ui.window().is_visible() {
                ui.set_project_confirmation(summary.into());
            } else {
                ui.invoke_project_cancel();
            }
        })
        .map_err(io::Error::other)?;
    let confirmed = receiver
        .recv_timeout(Duration::from_secs(60))
        .unwrap_or(false);
    if let Ok(mut slot) = pending.lock() {
        slot.take();
    }
    let _ = window.upgrade_in_event_loop(|ui| ui.set_project_confirmation("".into()));
    Ok(confirmed)
}

pub(super) fn wire(
    window: &AssistantWindow,
    turns: Arc<AtomicU64>,
    memory: Arc<AtomicU64>,
) -> Timer {
    let revision = Arc::new(AtomicU64::new(0));
    let poll_busy = Arc::new(AtomicBool::new(false));
    refresh_status(
        window.as_weak(),
        turns.clone(),
        memory.clone(),
        revision.clone(),
        poll_busy.clone(),
    );
    let timer = Timer::default();
    let poll_window = window.as_weak();
    let poll_turns = turns.clone();
    let poll_memory = memory.clone();
    let poll_revision = revision.clone();
    timer.start(
        TimerMode::Repeated,
        Duration::from_millis(1500),
        move || {
            refresh_status(
                poll_window.clone(),
                poll_turns.clone(),
                poll_memory.clone(),
                poll_revision.clone(),
                poll_busy.clone(),
            );
        },
    );
    let list_window = window.as_weak();
    window.on_load_projects(move || {
        let Some(ui) = list_window.upgrade() else {
            return;
        };
        if ui.get_projects_busy() {
            return;
        }
        ui.set_projects_busy(true);
        ui.set_projects_status("".into());
        let expected_scope = scope(&ui);
        let result_window = list_window.clone();
        let result = std::thread::Builder::new()
            .name("desktop-project-list".into())
            .spawn(move || {
                let result = fetch_projects();
                let docs = expected_scope.as_ref().and_then(|selected| {
                    matches!(&selected.id, BrainId::Project(_)).then(|| {
                        crate::ipc::request_with_approval(
                            &Request::ProjectDocs {
                                brain: selected.id.clone(),
                                epoch: selected.epoch,
                            },
                            &mut |_, _| Ok(false),
                        )
                    })
                });
                let _ = result_window.upgrade_in_event_loop(move |ui| {
                    ui.set_projects_busy(false);
                    if !ui.get_projects_open() {
                        return;
                    }
                    match result {
                        Ok((entries, invalid)) => {
                            show_projects(&ui, entries, invalid);
                            match docs {
                                Some(Ok(Response::Error { message }))
                                    if expected_scope
                                        .as_ref()
                                        .is_some_and(|scope| same_scope(&ui, scope)) =>
                                {
                                    ui.set_project_docs_summary(
                                        format!("Docs unavailable: {message}").into(),
                                    )
                                }
                                Some(Ok(docs)) => apply_docs(&ui, docs),
                                Some(Err(error))
                                    if expected_scope
                                        .as_ref()
                                        .is_some_and(|scope| same_scope(&ui, scope)) =>
                                {
                                    ui.set_project_docs_summary(
                                        format!("Docs unavailable: {error}").into(),
                                    )
                                }
                                _ => {}
                            }
                        }
                        Err(error) => {
                            ui.set_projects_status(format!("Projects unavailable: {error}").into())
                        }
                    }
                });
            });
        if let Err(error) = result {
            ui.set_projects_busy(false);
            ui.set_projects_status(format!("Could not load projects: {error}").into());
        }
    });

    let picker_window = window.as_weak();
    window.on_pick_project_folder(move || {
        let Some(ui) = picker_window.upgrade() else {
            return;
        };
        if ui.get_projects_picking() || ui.get_projects_busy() {
            return;
        }
        ui.set_projects_picking(true);
        let result_window = picker_window.clone();
        let result = std::thread::Builder::new()
            .name("desktop-project-folder-picker".into())
            .spawn(move || {
                let picked = rfd::FileDialog::new().pick_folder();
                let _ = result_window.upgrade_in_event_loop(move |ui| {
                    ui.set_projects_picking(false);
                    if !ui.get_projects_open() || ui.get_projects_busy() {
                        return;
                    }
                    if let Some(path) = picked {
                        match path.to_str() {
                            Some(path) => ui.set_project_root_input(path.into()),
                            None => ui.set_projects_status("Folder path is not UTF-8.".into()),
                        }
                    }
                });
            });
        if let Err(error) = result {
            ui.set_projects_picking(false);
            ui.set_projects_status(format!("Could not open folder picker: {error}").into());
        }
    });

    let pending: PendingConfirmation = Arc::new(Mutex::new(None));
    let confirm_pending = pending.clone();
    let confirm_window = window.as_weak();
    window.on_project_confirm(move || {
        if let Some(ui) = confirm_window.upgrade()
            && ui.get_projects_open()
            && ui.get_project_confirmation() != ""
        {
            if let Ok(mut slot) = confirm_pending.lock()
                && let Some(sender) = slot.take()
            {
                let _ = sender.send(true);
            }
            ui.set_project_confirmation("".into());
        }
    });
    let cancel_pending = pending.clone();
    let cancel_window = window.as_weak();
    window.on_project_cancel(move || {
        if let Ok(mut slot) = cancel_pending.lock()
            && let Some(sender) = slot.take()
        {
            let _ = sender.send(false);
        }
        if let Some(ui) = cancel_window.upgrade() {
            ui.set_project_confirmation("".into());
        }
    });

    let action_window = window.as_weak();
    window.on_project_action(move |action| {
        let Some(ui) = action_window.upgrade() else {
            return;
        };
        if !ui.get_projects_open() || ui.get_projects_busy() {
            return;
        }
        if matches!(action.as_str(), "select" | "general")
            && ((action.as_str() == "select" && !ui.get_brain_known())
                || ui.get_memory_busy()
                || ui.get_settings_busy()
                || !matches!(ui.get_voice_state().as_str(), "idle" | "error")
                || matches!(
                    ui.get_inference_state().as_str(),
                    "processing" | "approval" | "settling"
                ))
        {
            ui.set_projects_status("Current work is still settling; try again when idle.".into());
            return;
        }
        let request = match request_for_action(&ui, action.as_str()) {
            Ok(request) => request,
            Err(error) => {
                ui.set_projects_status(error.to_string().into());
                return;
            }
        };
        ui.set_projects_busy(true);
        ui.set_projects_status("".into());
        let action_revision = revision.fetch_add(1, Ordering::AcqRel).wrapping_add(1);
        let result_window = action_window.clone();
        let approval_window = action_window.clone();
        let approval_pending = pending.clone();
        let result_revision = revision.clone();
        let result_turns = turns.clone();
        let result_memory = memory.clone();
        let result = std::thread::Builder::new()
            .name("desktop-project-change".into())
            .spawn(move || {
                let response = crate::ipc::request_with_approval(&request, &mut |_, summary| {
                    ask_visible_confirmation(&approval_window, &approval_pending, summary)
                });
                let refreshed = if matches!(
                    response,
                    Ok(Response::ProjectChanged { .. } | Response::ProjectDeleted { .. })
                ) {
                    Some(fetch_projects())
                } else {
                    None
                };
                let terminal_brain = if matches!(response, Ok(Response::TerminalStatus { .. })) {
                    Some(crate::ipc::request_with_approval(&Request::BrainStatus, &mut |_, _| Ok(false)))
                } else { None };
                let terminal_after_selection = if matches!(response, Ok(Response::BrainStatus { .. })) {
                    Some(crate::ipc::request_with_approval(&Request::TerminalStatus, &mut |_, _| Ok(false)))
                } else { None };
                let _ = result_window.upgrade_in_event_loop(move |ui| {
                    if result_revision.load(Ordering::Acquire) != action_revision {
                        return;
                    }
                    result_revision.fetch_add(1, Ordering::AcqRel);
                    ui.set_projects_busy(false);
                    ui.set_project_confirmation("".into());
                    if !ui.get_projects_open() {
                        return;
                    }
                    match response {
                        Ok(Response::ProjectKnowledgeRefreshQueued { brain, epoch, .. }) => {
                            if scope(&ui).as_ref() == Some(&BrainScope { id: brain, epoch }) {
                                ui.set_project_knowledge_summary("Knowledge: refresh queued".into());
                                ui.set_projects_status("Project knowledge refresh queued.".into());
                            }
                        }
                        Ok(terminal @ Response::TerminalStatus { .. }) => {
                            if let Some(Ok(brain)) = terminal_brain {
                                if apply_status(&ui, brain, &result_turns, &result_memory).is_ok() {
                                    apply_terminal_status(&ui, terminal);
                                    ui.set_projects_status("Terminal permission updated.".into());
                                } else { ui.set_projects_status("Project status changed; refresh before using Terminal Diagnostics.".into()); }
                            } else { ui.set_projects_status("Terminal permission changed; project status unavailable.".into()); }
                        }
                        Ok(status @ Response::BrainStatus { .. }) => {
                            match apply_status(&ui, status, &result_turns, &result_memory) {
                                Ok(()) => {
                                    if let Some(Ok(terminal)) = terminal_after_selection {
                                        apply_terminal_status(&ui, terminal);
                                    }
                                    ui.set_projects_status("Project selection updated.".into());
                                    ui.set_projects_open(false);
                                }
                                Err(error) => ui.set_projects_status(
                                    format!("Selection status invalid: {error}").into(),
                                ),
                            }
                        }
                        Ok(Response::ProjectChanged { .. } | Response::ProjectDeleted { .. }) => {
                            ui.set_project_form("list".into());
                            match refreshed {
                                Some(Ok((entries, invalid))) => {
                                    show_projects(&ui, entries, invalid);
                                    if ui.get_projects_status() == "" {
                                        ui.set_projects_status("Project change saved.".into());
                                    }
                                }
                                Some(Err(error)) => ui.set_projects_status(
                                    format!("Change saved; refresh failed: {error}").into(),
                                ),
                                _ => {}
                            }
                        }
                        Ok(Response::Error { message }) => ui.set_projects_status(message.into()),
                        Ok(_) => ui.set_projects_status("Unexpected project response.".into()),
                        Err(error) => {
                            ui.set_projects_status(format!("Project change failed: {error}").into())
                        }
                    }
                });
            });
        if let Err(error) = result {
            ui.set_projects_busy(false);
            ui.set_projects_status(format!("Could not start project change: {error}").into());
        }
    });
    timer
}

#[cfg(test)]
mod turn_presentation_tests {
    use super::*;

    #[test]
    #[ignore = "requires disposable X11 display"]
    fn brain_switch_discards_the_visible_old_turn() {
        let ui = AssistantWindow::new().unwrap();
        ui.set_brain_known(true);
        ui.set_active_brain_epoch("1".into());
        ui.set_active_chat_id("old chat".into());
        ui.set_user_message("old request".into());
        ui.set_reply("old answer".into());
        ui.set_current_work_details("old activity".into());
        ui.set_inference_state("processing".into());
        let turns = AtomicU64::new(0);
        let memory = AtomicU64::new(0);
        apply_status(
            &ui,
            Response::BrainStatus {
                brain: BrainId::Project("a".repeat(32)),
                name: "Other project".into(),
                root: Some("/disposable/project".into()),
                epoch: 2,
                read_granted: true,
            },
            &turns,
            &memory,
        )
        .unwrap();
        assert_eq!(turns.load(Ordering::Acquire), 1);
        assert_eq!(ui.get_active_brain_epoch().as_str(), "2");
        assert!(ui.get_user_message().is_empty());
        assert!(ui.get_reply().is_empty());
        assert!(ui.get_current_work_details().is_empty());
    }
}
