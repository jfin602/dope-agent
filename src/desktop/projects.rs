//! In-window project management. The daemon owns all registration changes;
//! this page only displays confirmed responses and relays one-use approvals.

use std::io;
use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;

use slint::{ComponentHandle, ModelRc, VecModel};

use super::{AssistantWindow, ProjectRow};
use crate::protocol::{ProjectEntry, Request, Response};

type PendingConfirmation = Arc<Mutex<Option<mpsc::Sender<bool>>>>;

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
    let current = entries.iter().find(|entry| entry.id == selected);
    if let Some(project) = current {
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

pub(super) fn wire(window: &AssistantWindow) {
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
        let result_window = list_window.clone();
        let result = std::thread::Builder::new()
            .name("desktop-project-list".into())
            .spawn(move || {
                let result = fetch_projects();
                let _ = result_window.upgrade_in_event_loop(move |ui| {
                    ui.set_projects_busy(false);
                    if !ui.get_projects_open() {
                        return;
                    }
                    match result {
                        Ok((entries, invalid)) => show_projects(&ui, entries, invalid),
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
        let request = match request_for_action(&ui, action.as_str()) {
            Ok(request) => request,
            Err(error) => {
                ui.set_projects_status(error.to_string().into());
                return;
            }
        };
        ui.set_projects_busy(true);
        ui.set_projects_status("".into());
        let result_window = action_window.clone();
        let approval_window = action_window.clone();
        let approval_pending = pending.clone();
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
                let _ = result_window.upgrade_in_event_loop(move |ui| {
                    ui.set_projects_busy(false);
                    ui.set_project_confirmation("".into());
                    if !ui.get_projects_open() {
                        return;
                    }
                    match response {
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
}
