use slint::{ComponentHandle, ModelRc, VecModel};
use std::cell::RefCell;
use std::fs::File;
use std::io;
use std::io::Read;
use std::path::Path;
use std::rc::Rc;
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, AtomicU64, Ordering},
    mpsc,
};
use std::time::{Duration, Instant};

use crate::protocol::{BrainId, MemoryEntry, MemoryTarget, Request, Response, TurnState};
use crate::voice_capture::{Capture, CaptureEvent, Phase, VoiceState};
use crate::voice_phrases::Phrases;
use crate::voice_playback;

mod acknowledgement;
mod activation;
mod answer_display;
mod chats;
mod hotkey;
mod projects;
mod settings;
mod x11_position;
mod x11_sticky;

use answer_display::{AnswerChunks, AnswerSpeech, render_answer, sentence_count, speech_chunks};

slint::include_modules!();

/// One unpredictable key survives a retry of the same submitted turn. The
/// daemon stores it with the completed pair, so a lost reply can be replayed.
fn fresh_turn_key() -> io::Result<String> {
    let mut bytes = [0_u8; 16];
    File::open("/dev/urandom")?.read_exact(&mut bytes)?;
    Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}

/// The live row uses a wall-clock UTC timestamp; elapsed work uses `Instant`
/// so a clock adjustment cannot change the displayed duration.
fn utc_now() -> String {
    // SAFETY: `time` writes no pointer here; `gmtime_r` writes only to the
    // valid local `tm` storage before we read it.
    let seconds = unsafe { libc::time(std::ptr::null_mut()) };
    let mut utc = std::mem::MaybeUninit::<libc::tm>::uninit();
    let result = unsafe { libc::gmtime_r(&seconds, utc.as_mut_ptr()) };
    if result.is_null() {
        return "Time unavailable".into();
    }
    let utc = unsafe { utc.assume_init() };
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z",
        utc.tm_year + 1900,
        utc.tm_mon + 1,
        utc.tm_mday,
        utc.tm_hour,
        utc.tm_min,
        utc.tm_sec
    )
}

fn elapsed_label(elapsed: Duration) -> String {
    if elapsed.as_secs() >= 60 {
        format!("{}m {:02}s", elapsed.as_secs() / 60, elapsed.as_secs() % 60)
    } else {
        format!("{:.1}s", elapsed.as_secs_f64())
    }
}

fn memory_rows(entries: Vec<MemoryEntry>) -> ModelRc<MemoryRow> {
    let rows = entries
        .into_iter()
        .map(|entry| MemoryRow {
            id: entry.id.to_string().into(),
            created_at: entry.created_at.into(),
            user_preview: entry.user_preview.into(),
            answer_preview: entry.answer_preview.into(),
            tool_backed: entry.tool_backed,
            source: entry.source.into(),
            source_id: entry
                .source_id
                .map_or_else(String::new, |id| id.to_string())
                .into(),
            revision: entry.revision.to_string().into(),
            lifecycle: entry.lifecycle.into(),
            kind: entry.kind.into(),
            uncertainty: entry.uncertainty.into(),
            scope: entry.scope.into(),
            provenance: entry.provenance.into(),
            storage_consent: entry.storage_consent.into(),
        })
        .collect::<Vec<_>>();
    ModelRc::new(VecModel::from(rows))
}

/// A visible Slint confirmation authorizes only the selected target and
/// revision while the inspector remains open. The daemon still issues its
/// one-use same-socket challenge for the exact operation.
fn approve_visible_memory_action(
    window: &slint::Weak<AssistantWindow>,
    summary: &str,
    expected: &str,
    prefix: bool,
    selected: Option<(i64, i64)>,
    dormant: bool,
) -> io::Result<bool> {
    if !(if prefix {
        summary.starts_with(expected)
    } else {
        summary == expected
    }) {
        return Ok(false);
    }
    let (sender, receiver) = mpsc::channel();
    window
        .upgrade_in_event_loop(move |ui| {
            let still_selected = selected.is_none_or(|(id, revision)| {
                ui.get_memory_selected_id().as_str().parse::<i64>() == Ok(id)
                    && ui.get_memory_selected_revision().as_str().parse::<i64>() == Ok(revision)
            });
            let visible = ui.get_memory_open()
                && ui.window().is_visible()
                && ui.get_memory_dormant() == dormant
                && still_selected;
            let _ = sender.send(visible);
        })
        .map_err(io::Error::other)?;
    Ok(receiver
        .recv_timeout(std::time::Duration::from_secs(5))
        .unwrap_or(false))
}

fn refresh_models(window: slint::Weak<AssistantWindow>) {
    let _ = std::thread::Builder::new()
        .name("desktop-model-list".into())
        .spawn(move || {
            let result = crate::ipc::request_with_approval(&Request::Models, &mut |_, _| Ok(false));
            let _ = window.upgrade_in_event_loop(move |ui| {
                if let Ok(Response::Models {
                    configured,
                    available,
                }) = result
                {
                    let current = ui.get_selected_model().to_string();
                    let selected = if available.contains(&current) {
                        current
                    } else {
                        available.first().cloned().unwrap_or_default()
                    };
                    ui.set_model_options(ModelRc::new(VecModel::from(
                        available.into_iter().map(Into::into).collect::<Vec<_>>(),
                    )));
                    ui.set_configured_model(configured.clone().into());
                    ui.set_selected_model(selected.into());
                } else {
                    ui.set_model_options(ModelRc::new(VecModel::from(Vec::new())));
                    ui.set_selected_model("".into());
                }
            });
        });
}

fn picked_image(path: &Path) -> bool {
    let mut header = [0_u8; 12];
    let Ok(mut file) = File::open(path) else {
        return false;
    };
    let Ok(count) = file.read(&mut header) else {
        return false;
    };
    let bytes = &header[..count];
    bytes.starts_with(b"\x89PNG\r\n\x1a\n")
        || bytes.starts_with(b"\xff\xd8\xff")
        || (bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP"))
}

fn load_memory_page(
    window: slint::Weak<AssistantWindow>,
    generation: Arc<AtomicU64>,
    before_id: Option<i64>,
    query: Option<String>,
) {
    let Some(scope) = window.upgrade().and_then(|ui| projects::scope(&ui)) else {
        if let Some(ui) = window.upgrade() {
            ui.set_memory_status("Agent brain status is unavailable.".into());
        }
        return;
    };
    let request_id = generation.fetch_add(1, Ordering::Relaxed).wrapping_add(1);
    let dormant = matches!(scope.id, BrainId::General)
        && window.upgrade().is_some_and(|ui| ui.get_memory_dormant());
    if let Some(ui) = window.upgrade() {
        ui.set_memory_busy(true);
        ui.set_memory_status("".into());
        ui.set_memory_selected_id("".into());
        ui.set_memory_selected_revision("".into());
        ui.set_memory_selected_kind("".into());
        ui.set_memory_selected_uncertainty("".into());
        ui.set_memory_detail("".into());
    }
    let result_window = window.clone();
    let result_generation = generation.clone();
    let spawn = std::thread::Builder::new()
        .name("desktop-memory-list".into())
        .spawn(move || {
            let request = match (dormant, query) {
                (false, None) => Request::MemoryListScoped {
                    brain: scope.id.clone(),
                    epoch: scope.epoch,
                    before_id,
                },
                (true, None) => Request::MemoryDormantList { before_id },
                (false, Some(query)) => Request::MemorySearchScoped {
                    brain: scope.id.clone(),
                    epoch: scope.epoch,
                    query,
                },
                (true, Some(query)) => Request::MemoryDormantSearch { query },
            };
            let result = crate::ipc::request_with_approval(&request, &mut |_, _| Ok(false));
            let _ = result_window.upgrade_in_event_loop(move |ui| {
                if result_generation.load(Ordering::Relaxed) != request_id
                    || !ui.get_memory_open()
                    || !projects::same_scope(&ui, &scope)
                {
                    return;
                }
                ui.set_memory_busy(false);
                match result {
                    Ok(Response::MemoryPage {
                        entries,
                        next_before_id,
                    }) if dormant => {
                        let empty = entries.is_empty();
                        ui.set_memory_rows(memory_rows(entries));
                        ui.set_memory_next_before(
                            next_before_id
                                .map_or_else(String::new, |id| id.to_string())
                                .into(),
                        );
                        ui.set_memory_status(
                            if empty {
                                "No matching context documents."
                            } else {
                                "Select a document to forget it."
                            }
                            .into(),
                        );
                    }
                    Ok(Response::ScopedMemoryPage {
                        brain,
                        epoch,
                        entries,
                        next_before_id,
                    }) if brain == scope.id && epoch == scope.epoch => {
                        let empty = entries.is_empty();
                        ui.set_memory_rows(memory_rows(entries));
                        ui.set_memory_next_before(
                            next_before_id
                                .map_or_else(String::new, |id| id.to_string())
                                .into(),
                        );
                        ui.set_memory_status(
                            if empty {
                                "No matching context documents."
                            } else {
                                "Select a document to forget it."
                            }
                            .into(),
                        );
                    }
                    other => {
                        ui.set_memory_rows(memory_rows(Vec::new()));
                        ui.set_memory_next_before("".into());
                        match other {
                            Ok(Response::Error { message }) => ui.set_memory_status(message.into()),
                            Ok(_) => ui.set_memory_status("Unexpected memory response".into()),
                            Err(error) => {
                                ui.set_memory_status(format!("Memory unavailable: {error}").into())
                            }
                        }
                    }
                }
            });
        });
    if let Err(error) = spawn
        && let Some(ui) = window.upgrade()
    {
        ui.set_memory_busy(false);
        ui.set_memory_status(format!("Could not start memory request: {error}").into());
    }
}

fn delete_memory_row(
    window: slint::Weak<AssistantWindow>,
    generation: Arc<AtomicU64>,
    id: i64,
    revision: i64,
) {
    let Some(scope) = window.upgrade().and_then(|ui| projects::scope(&ui)) else {
        if let Some(ui) = window.upgrade() {
            ui.set_memory_status("Agent brain status is unavailable.".into());
        }
        return;
    };
    let request_id = generation.fetch_add(1, Ordering::Relaxed).wrapping_add(1);
    let source_lineage = window
        .upgrade()
        .is_some_and(|ui| ui.get_memory_selected_kind() == "project_source");
    let dormant = matches!(scope.id, BrainId::General)
        && window.upgrade().is_some_and(|ui| ui.get_memory_dormant());
    if let Some(ui) = window.upgrade() {
        ui.set_memory_busy(true);
        ui.set_memory_status("".into());
    }
    let result_window = window.clone();
    let approval_window = window.clone();
    let approval_generation = generation.clone();
    let result_generation = generation.clone();
    let spawn = std::thread::Builder::new()
        .name("desktop-memory-delete".into())
        .spawn(move || {
            let request = if dormant {
                Request::MemoryDormantDelete { id }
            } else {
                Request::MemoryDeleteScoped { brain: scope.id.clone(), epoch: scope.epoch, id, expected_revision: revision }
            };
            let expected = if dormant {
                format!("Forget dormant context document #{id}")
            } else {
                format!("Forget context document #{id} in {:?} at scope epoch {}", scope.id, scope.epoch)
            };
            let deleted = crate::ipc::request_with_approval(&request, &mut |_, summary| {
                if approval_generation.load(Ordering::Relaxed) != request_id {
                    return Ok(false);
                }
                approve_visible_memory_action(
                    &approval_window,
                    summary,
                    &expected,
                    false,
                    Some((id, revision)),
                    dormant,
                )
            });
            let deleted_in_scope = matches!(&deleted,
                Ok(Response::ScopedMemoryDeleted { brain, epoch, id: deleted_id })
                    if brain == &scope.id && *epoch == scope.epoch && *deleted_id == id)
                || (dormant && matches!(&deleted, Ok(Response::MemoryDeleted { id: deleted_id }) if *deleted_id == id));
            let result = if deleted_in_scope { Some(crate::ipc::request_with_approval(
                    &if dormant {
                        Request::MemoryDormantList { before_id: None }
                    } else {
                        Request::MemoryListScoped { brain: scope.id.clone(), epoch: scope.epoch, before_id: None }
                    },
                    &mut |_, _| Ok(false),
                )) } else { None };
            let _ = result_window.upgrade_in_event_loop(move |ui| {
                if result_generation.load(Ordering::Relaxed) != request_id || !ui.get_memory_open() || !projects::same_scope(&ui, &scope)
                {
                    return;
                }
                ui.set_memory_busy(false);
                if deleted_in_scope {
                        ui.set_memory_selected_id("".into());
                        ui.set_memory_selected_revision("".into());
                        ui.set_memory_selected_kind("".into());
                        ui.set_memory_detail("".into());
                        ui.set_memory_rows(memory_rows(Vec::new()));
                        ui.set_memory_next_before("".into());
                        match result {
                            Some(Ok(Response::MemoryPage {
                                entries,
                                next_before_id,
                            })) if dormant => {
                                ui.set_memory_rows(memory_rows(entries));
                                ui.set_memory_next_before(next_before_id.map_or_else(String::new, |next| next.to_string()).into());
                                ui.set_memory_status(format!("Forgot document #{id}; backups may retain old bytes.").into());
                            }
                            Some(Ok(Response::ScopedMemoryPage { brain, epoch, entries, next_before_id })) if brain == scope.id && epoch == scope.epoch => {
                                ui.set_memory_rows(memory_rows(entries));
                                ui.set_memory_next_before(
                                    next_before_id
                                        .map_or_else(String::new, |next| next.to_string())
                                        .into(),
                                );
                                ui.set_memory_status(if source_lineage {
                                    format!("Removed facts from source #{id}; retained its fingerprint to prevent unchanged re-learning.")
                                } else {
                                    format!("Forgot document #{id}; backups may retain old bytes.")
                                }.into());
                            }
                            _ => ui.set_memory_status(
                                format!("Deleted #{id}, but could not refresh the list.").into(),
                            ),
                        }
                } else {
                    match deleted {
                    Ok(Response::Error { message }) => ui.set_memory_status(message.into()),
                    Ok(_) => ui.set_memory_status("Unexpected memory response".into()),
                    Err(error) => {
                        ui.set_memory_status(format!("Memory unavailable: {error}").into())
                    }
                    }
                }
            });
        });
    if let Err(error) = spawn
        && let Some(ui) = window.upgrade()
    {
        ui.set_memory_busy(false);
        ui.set_memory_status(format!("Could not start memory deletion: {error}").into());
    }
}

fn correct_memory_row(
    window: slint::Weak<AssistantWindow>,
    generation: Arc<AtomicU64>,
    source_id: i64,
    expected_revision: i64,
    claim: String,
) {
    let Some(scope) = window.upgrade().and_then(|ui| projects::scope(&ui)) else {
        if let Some(ui) = window.upgrade() {
            ui.set_memory_status("Agent brain status is unavailable.".into());
        }
        return;
    };
    let request_id = generation.fetch_add(1, Ordering::Relaxed).wrapping_add(1);
    if let Some(ui) = window.upgrade() {
        ui.set_memory_busy(true);
        ui.set_memory_status("".into());
    }
    let result_window = window.clone();
    let result_generation = generation.clone();
    let spawn = std::thread::Builder::new()
        .name("desktop-memory-correct".into())
        .spawn(move || {
            let corrected = crate::ipc::request_with_approval(
                &Request::MemoryCorrectScoped {
                    brain: scope.id.clone(),
                    epoch: scope.epoch,
                    source_id,
                    expected_revision,
                    claim,
                },
                &mut |_, _| Ok(false),
            );
            let refreshed = if matches!(corrected, Ok(Response::ScopedMemoryCorrected { .. })) {
                Some(crate::ipc::request_with_approval(
                    &Request::MemoryListScoped {
                        brain: scope.id.clone(),
                        epoch: scope.epoch,
                        before_id: None,
                    },
                    &mut |_, _| Ok(false),
                ))
            } else {
                None
            };
            let _ = result_window.upgrade_in_event_loop(move |ui| {
                if result_generation.load(Ordering::Relaxed) != request_id
                    || !ui.get_memory_open()
                    || !projects::same_scope(&ui, &scope)
                {
                    return;
                }
                ui.set_memory_busy(false);
                match corrected {
                    Ok(Response::ScopedMemoryCorrected {
                        brain,
                        epoch,
                        id,
                        revision,
                        ..
                    }) if brain == scope.id && epoch == scope.epoch => {
                        ui.set_memory_selected_id("".into());
                        ui.set_memory_selected_revision("".into());
                        ui.set_memory_selected_kind("".into());
                        ui.set_memory_detail("".into());
                        ui.set_memory_claim("".into());
                        if let Some(Ok(Response::ScopedMemoryPage {
                            brain,
                            epoch,
                            entries,
                            next_before_id,
                        })) = refreshed
                            && brain == scope.id
                            && epoch == scope.epoch
                        {
                            ui.set_memory_rows(memory_rows(entries));
                            ui.set_memory_next_before(
                                next_before_id
                                    .map_or_else(String::new, |next| next.to_string())
                                    .into(),
                            );
                            ui.set_memory_status(
                                format!("Correction #{id} saved as revision {revision}.").into(),
                            );
                        } else {
                            ui.set_memory_status(
                                format!("Correction #{id} saved; refresh the list to inspect it.")
                                    .into(),
                            );
                        }
                    }
                    Ok(Response::Error { message }) => ui.set_memory_status(message.into()),
                    Ok(_) => ui.set_memory_status("Unexpected memory response".into()),
                    Err(error) => {
                        ui.set_memory_status(format!("Memory unavailable: {error}").into())
                    }
                }
            });
        });
    if let Err(error) = spawn
        && let Some(ui) = window.upgrade()
    {
        ui.set_memory_busy(false);
        ui.set_memory_status(format!("Could not start memory correction: {error}").into());
    }
}

/// A selected source row is only provenance for an explicit owner note. The
/// daemon still checks the project, epoch and source revision before storing.
fn record_learning_note(
    window: slint::Weak<AssistantWindow>,
    generation: Arc<AtomicU64>,
    source_id: i64,
    source_revision: i64,
    kind: crate::protocol::LearningKind,
    text: String,
) {
    let Some(scope) = window.upgrade().and_then(|ui| projects::scope(&ui)) else {
        return;
    };
    if !matches!(scope.id, BrainId::Project(_)) {
        return;
    }
    let request_id = generation.fetch_add(1, Ordering::Relaxed).wrapping_add(1);
    if let Some(ui) = window.upgrade() {
        ui.set_memory_busy(true);
        ui.set_memory_status("".into());
    }
    let result_window = window.clone();
    let result_generation = generation.clone();
    let spawn = std::thread::Builder::new()
        .name("desktop-learning-record".into())
        .spawn(move || {
            let recorded = crate::ipc::request_with_approval(
                &Request::LearningRecord {
                    brain: scope.id.clone(),
                    epoch: scope.epoch,
                    kind,
                    source_id,
                    source_revision,
                    text,
                },
                &mut |_, _| Ok(false),
            );
            let refreshed = if matches!(recorded, Ok(Response::LearningRecorded { .. })) {
                Some(crate::ipc::request_with_approval(
                    &Request::MemoryListScoped {
                        brain: scope.id.clone(),
                        epoch: scope.epoch,
                        before_id: None,
                    },
                    &mut |_, _| Ok(false),
                ))
            } else {
                None
            };
            let _ = result_window.upgrade_in_event_loop(move |ui| {
                if result_generation.load(Ordering::Relaxed) != request_id
                    || !ui.get_memory_open()
                    || !projects::same_scope(&ui, &scope)
                {
                    return;
                }
                ui.set_memory_busy(false);
                match recorded {
                    Ok(Response::LearningRecorded { brain, epoch, id })
                        if brain == scope.id && epoch == scope.epoch =>
                    {
                        ui.set_learning_note("".into());
                        ui.set_memory_status(
                            format!("Learning note #{id} saved in this project.").into(),
                        );
                        if let Some(Ok(Response::ScopedMemoryPage {
                            brain,
                            epoch,
                            entries,
                            next_before_id,
                        })) = refreshed
                            && brain == scope.id
                            && epoch == scope.epoch
                        {
                            ui.set_memory_rows(memory_rows(entries));
                            ui.set_memory_next_before(
                                next_before_id
                                    .map_or_else(String::new, |next| next.to_string())
                                    .into(),
                            );
                        }
                    }
                    Ok(Response::Error { message }) => ui.set_memory_status(message.into()),
                    Ok(_) => ui.set_memory_status("Unexpected learning response".into()),
                    Err(error) => {
                        ui.set_memory_status(format!("Learning note unavailable: {error}").into())
                    }
                }
            });
        });
    if let Err(error) = spawn
        && let Some(ui) = window.upgrade()
    {
        ui.set_memory_busy(false);
        ui.set_memory_status(format!("Could not start learning note: {error}").into());
    }
}

fn inspect_memory_row(window: slint::Weak<AssistantWindow>, generation: Arc<AtomicU64>, id: i64) {
    let Some(scope) = window.upgrade().and_then(|ui| projects::scope(&ui)) else {
        return;
    };
    let request_id = generation.fetch_add(1, Ordering::Relaxed).wrapping_add(1);
    let dormant = matches!(scope.id, BrainId::General)
        && window.upgrade().is_some_and(|ui| ui.get_memory_dormant());
    let result_window = window.clone();
    let _ = std::thread::Builder::new()
        .name("desktop-memory-inspect".into())
        .spawn(move || {
            let target = if dormant {
                MemoryTarget::Dormant
            } else {
                MemoryTarget::Active
            };
            let request = if dormant {
                Request::MemoryInspect { id, target }
            } else {
                Request::MemoryInspectScoped {
                    brain: scope.id.clone(),
                    epoch: scope.epoch,
                    id,
                }
            };
            let result = crate::ipc::request_with_approval(&request, &mut |_, _| Ok(false));
            let _ = result_window.upgrade_in_event_loop(move |ui| {
                if generation.load(Ordering::Relaxed) != request_id
                    || !ui.get_memory_open()
                    || ui.get_memory_selected_id().as_str().parse::<i64>() != Ok(id)
                    || ui.get_memory_dormant() != dormant
                    || !projects::same_scope(&ui, &scope)
                {
                    return;
                }
                match result {
                    Ok(Response::MemoryDetail { entry }) if dormant => ui.set_memory_detail(
                        format!(
                            "{} · {} · {} · {} · {}",
                            entry.kind,
                            entry.uncertainty,
                            entry.user_preview,
                            entry.storage_consent,
                            entry.provenance
                        )
                        .into(),
                    ),
                    Ok(Response::ScopedMemoryDetail {
                        brain,
                        epoch,
                        entry,
                    }) if brain == scope.id && epoch == scope.epoch => ui.set_memory_detail(
                        format!(
                            "{} · {} · {} · {} · {}",
                            entry.kind,
                            entry.uncertainty,
                            entry.user_preview,
                            entry.storage_consent,
                            entry.provenance
                        )
                        .into(),
                    ),
                    Ok(Response::Error { message }) => ui.set_memory_detail(message.into()),
                    _ => ui.set_memory_detail("Full provenance unavailable.".into()),
                }
            });
        });
}

fn memory_owner_control(
    window: slint::Weak<AssistantWindow>,
    generation: Arc<AtomicU64>,
    request: Request,
    expected_summary: String,
    prefix: bool,
    selected: Option<(i64, i64)>,
    dormant: bool,
) {
    let request_id = generation.fetch_add(1, Ordering::Relaxed).wrapping_add(1);
    if let Some(ui) = window.upgrade() {
        ui.set_memory_busy(true);
        ui.set_memory_status("".into());
    }
    let approval_window = window.clone();
    let approval_generation = generation.clone();
    let result_window = window.clone();
    let spawn = std::thread::Builder::new().name("desktop-memory-control".into()).spawn(move || {
        // Read a fresh epoch for reuse; a later grant change is rejected again
        // inside the daemon after its one-use approval.
        let request = match request {
            Request::MemoryReuse { id, expected_revision, .. } => {
                match crate::ipc::request_with_approval(&Request::ObservationStatus, &mut |_, _| Ok(false)) {
                    Ok(Response::ObservationStatus { status }) => Request::MemoryReuse { id, expected_revision, expected_epoch: status.epoch },
                    _ => {
                        let _ = result_window.upgrade_in_event_loop(move |ui| {
                            if generation.load(Ordering::Relaxed) == request_id { ui.set_memory_busy(false); ui.set_memory_status("Current grants unavailable.".into()); }
                        });
                        return;
                    }
                }
            }
            other => other,
        };
        let result = crate::ipc::request_with_approval(&request, &mut |_, summary| {
            if approval_generation.load(Ordering::Relaxed) != request_id { return Ok(false); }
            approve_visible_memory_action(&approval_window, summary, &expected_summary, prefix, selected, dormant)
        });
        let refreshed = if matches!(result, Ok(Response::MemoryCleared | Response::MemoryAllDeleted { .. } | Response::MemoryReused { .. })) {
            Some(crate::ipc::request_with_approval(
                &if dormant { Request::MemoryDormantList { before_id: None } } else { Request::MemoryList { before_id: None } },
                &mut |_, _| Ok(false)))
        } else { None };
        let _ = result_window.upgrade_in_event_loop(move |ui| {
            if generation.load(Ordering::Relaxed) != request_id || !ui.get_memory_open() || ui.get_memory_dormant() != dormant { return; }
            ui.set_memory_busy(false);
            match result {
                Ok(Response::MemoryCleared) => ui.set_memory_status("Working context cleared. Stored records can still answer an explicit topic request.".into()),
                Ok(Response::MemoryAllDeleted { .. }) => { ui.set_memory_status("All selected-store documents deleted; backups may retain bytes.".into()); ui.set_memory_detail("".into()); },
                Ok(Response::MemoryReused { id }) => ui.set_memory_status(format!("Selected uncertain observation #{id} for the current grants.").into()),
                Ok(Response::Error { message }) => ui.set_memory_status(message.into()),
                Ok(_) => ui.set_memory_status("Unexpected memory response".into()),
                Err(error) => ui.set_memory_status(format!("Memory unavailable: {error}").into()),
            }
            if let Some(Ok(Response::MemoryPage { entries, next_before_id })) = refreshed {
                ui.set_memory_rows(memory_rows(entries));
                ui.set_memory_next_before(next_before_id.map_or_else(String::new, |id| id.to_string()).into());
                ui.set_memory_selected_id("".into());
                ui.set_memory_selected_revision("".into());
                ui.set_memory_selected_kind("".into());
            }
        });
    });
    if let Err(error) = spawn
        && let Some(ui) = window.upgrade()
    {
        ui.set_memory_busy(false);
        ui.set_memory_status(format!("Could not start memory control: {error}").into());
    }
}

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

fn spawn_ask(work: impl FnOnce() + Send + 'static) -> io::Result<std::thread::JoinHandle<()>> {
    std::thread::Builder::new()
        .name("desktop-ask".into())
        .spawn(work)
}

fn should_apply_progress(active_id: u64, result_id: u64, state: &str, cancelled: bool) -> bool {
    !cancelled && should_apply_result(active_id, result_id, state)
}

/// Activity is client-only and must still belong to the displayed turn after
/// an asynchronous UI callback crosses a chat, brain or cancellation edge.
fn should_apply_activity(
    active_id: u64,
    result_id: u64,
    shown_turn_id: &str,
    state: &str,
    scope_matches: bool,
    cancelled: bool,
) -> bool {
    active_id == result_id
        && shown_turn_id == result_id.to_string()
        && scope_matches
        && !cancelled
        && matches!(state, "processing" | "approval")
}

fn should_acknowledge(
    active_id: u64,
    request_id: u64,
    state: &str,
    voice_state: &str,
    visible: bool,
) -> bool {
    visible && voice_state != "settling" && should_apply_result(active_id, request_id, state)
}

fn show_acknowledgement(
    ui: &AssistantWindow,
    generation: &AtomicU64,
    request_id: u64,
    acknowledgement: &acknowledgement::Acknowledgement,
    sender: &std::sync::Weak<mpsc::SyncSender<SpeechWork>>,
    provisional_pending: bool,
) {
    if provisional_pending
        || !should_acknowledge(
            generation.load(Ordering::Relaxed),
            request_id,
            &ui.get_inference_state(),
            &ui.get_voice_state(),
            ui.window().is_visible(),
        )
    {
        return;
    }
    if acknowledgement.announce(std::time::Instant::now()) {
        ui.set_request_progress(acknowledgement::TEXT.into());
        if let Some(sender) = sender.upgrade() {
            let _ = sender.try_send(SpeechWork::Acknowledge);
        }
    }
}

enum SpeechWork {
    Acknowledge,
    Answer(String),
}

fn speak_queued(
    receiver: mpsc::Receiver<SpeechWork>,
    config: crate::voice::VoiceConfig,
    speech_cancelled: Arc<AtomicBool>,
    window: slint::Weak<AssistantWindow>,
    active: Arc<Mutex<Option<VoiceTurn>>>,
    request_id: u64,
) -> io::Result<()> {
    let acknowledgement = active
        .lock()
        .unwrap()
        .as_ref()
        .filter(|turn| turn.request_id == request_id)
        .map(|turn| turn.acknowledgement.clone());
    drain_speech_queue(receiver, &speech_cancelled, |work, phrase_id| {
        let phrase = match work {
            SpeechWork::Acknowledge => {
                return acknowledgement
                    .as_ref()
                    .map_or(Ok(()), |ack| ack.speak(config.output_device()));
            }
            SpeechWork::Answer(phrase) => phrase,
        };
        let status_window = window.clone();
        let status_active = active.clone();
        let status_cancelled = speech_cancelled.clone();
        let _ = status_window.upgrade_in_event_loop(move |ui| {
            if !status_cancelled.load(Ordering::Acquire)
                && status_active
                    .lock()
                    .unwrap()
                    .as_ref()
                    .is_some_and(|turn| turn.request_id == request_id)
            {
                ui.set_voice_state("synthesizing".into());
                ui.set_voice_status("Preparing local speech...".into());
            }
        });
        let generated = if speech_cancelled.load(Ordering::Acquire) {
            Err(io::Error::new(io::ErrorKind::Interrupted, "Speech stopped"))
        } else {
            let started = std::time::Instant::now();
            let result = crate::speech_ipc::synthesize(request_id, phrase_id, &phrase);
            tracing::debug!(
                request_id,
                elapsed_ms = started.elapsed().as_millis(),
                "Pocket synthesis settled"
            );
            result
        };
        generated.and_then(|wav| {
            if speech_cancelled.load(Ordering::Acquire) {
                return Err(io::Error::new(io::ErrorKind::Interrupted, "Speech stopped"));
            }
            let status_window = window.clone();
            let status_active = active.clone();
            let status_cancelled = speech_cancelled.clone();
            let _ = status_window.upgrade_in_event_loop(move |ui| {
                if !status_cancelled.load(Ordering::Acquire)
                    && status_active
                        .lock()
                        .unwrap()
                        .as_ref()
                        .is_some_and(|turn| turn.request_id == request_id)
                {
                    ui.set_voice_state("speaking".into());
                    ui.set_voice_status("Speaking... press voice to stop.".into());
                }
            });
            tracing::debug!(request_id, "Voice playback started");
            voice_playback::play(&wav, config.output_device(), speech_cancelled.clone())
        })
    })
}

/// A bounded producer may drop audio when synthesis falls behind, but never
/// stalls the model stream or drops answer text. Cue failure is independent.
fn drain_speech_queue(
    receiver: mpsc::Receiver<SpeechWork>,
    cancelled: &AtomicBool,
    mut speak: impl FnMut(SpeechWork, u32) -> io::Result<()>,
) -> io::Result<()> {
    let mut first_error = None;
    let mut phrase_id = 0_u32;
    for work in receiver {
        if cancelled.load(Ordering::Acquire) || first_error.is_some() {
            continue;
        }
        let is_answer = matches!(work, SpeechWork::Answer(_));
        if is_answer {
            phrase_id = phrase_id.checked_add(1).ok_or_else(|| {
                io::Error::new(io::ErrorKind::InvalidInput, "Too many speech phrases")
            })?;
        }
        if let Err(error) = speak(work, phrase_id)
            && is_answer
        {
            first_error = Some(error);
        }
    }
    first_error.map_or(Ok(()), Err)
}

struct VoiceTurn {
    request_id: u64,
    cancelled: Arc<AtomicBool>,
    speech_cancelled: Arc<AtomicBool>,
    acknowledgement: Arc<acknowledgement::Acknowledgement>,
}

fn request_turn_cancel(turn_id: u64) -> io::Result<TurnState> {
    for _ in 0..25 {
        let response =
            crate::ipc::request_with_approval(&Request::CancelTurn { turn_id }, &mut |_, _| {
                Ok(false)
            })?;
        if let Response::TurnStatus {
            turn_id: returned,
            state,
        } = response
        {
            if returned != turn_id {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "Wrong cancellation turn ID",
                ));
            }
            if state != TurnState::Unknown {
                return Ok(state);
            }
        } else {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "Invalid cancellation reply",
            ));
        }
        std::thread::sleep(std::time::Duration::from_millis(200));
    }
    Ok(TurnState::Unknown)
}

fn wait_for_turn_settlement(turn_id: u64) -> bool {
    for _ in 0..130 {
        if let Ok(Response::TurnStatus {
            turn_id: returned,
            state: TurnState::Settled,
        }) = crate::ipc::request_with_approval(&Request::TurnStatus { turn_id }, &mut |_, _| {
            Ok(false)
        }) && returned == turn_id
        {
            return true;
        }
        std::thread::sleep(std::time::Duration::from_secs(1));
    }
    false
}

/// Cancel the current manual speech request without cancelling the answer.
/// A new click can start a fresh speech ID from the beginning of that answer.
fn cancel_answer_playback(answer: &AnswerSpeech) {
    if let Some(speech_id) = answer.stop_playback() {
        let _ = std::thread::Builder::new()
            .name("answer-speaker-cancel".into())
            .spawn(move || {
                let _ =
                    crate::speech_ipc::cancel(crate::protocol::SpeechKind::Synthesis, speech_id);
            });
    }
}

pub(crate) fn run() -> Result<(), Box<dyn std::error::Error>> {
    let window = AssistantWindow::new()?;
    let copy_window = window.as_weak();
    // X11 serves clipboard contents from the owning process, so retain the
    // handle after a copy instead of dropping it at the end of the callback.
    let clipboard = Rc::new(RefCell::new(None::<arboard::Clipboard>));
    window.on_copy_text(move |code| {
        let mut clipboard = clipboard.borrow_mut();
        if clipboard.is_none() {
            *clipboard = arboard::Clipboard::new().ok();
        }
        let copied = clipboard
            .as_mut()
            .is_some_and(|clipboard| clipboard.set_text(code.as_str()).is_ok());
        if let Some(ui) = copy_window.upgrade() {
            ui.set_status(
                if copied {
                    "Copied to clipboard"
                } else {
                    "Could not copy text"
                }
                .into(),
            );
        }
    });
    let generation = Arc::new(AtomicU64::new((std::process::id() as u64) << 32));
    let memory_generation = Arc::new(AtomicU64::new(0));
    let _project_status_timer =
        projects::wire(&window, generation.clone(), memory_generation.clone());
    let _chat_status_timer = chats::wire(&window);
    let pending = Arc::new(Mutex::new(None::<mpsc::Sender<bool>>));
    let voice_state = Arc::new(Mutex::new(VoiceState::new()));
    let voice_capture = Rc::new(RefCell::new(None::<(u64, Capture)>));
    let hotkey_origin: hotkey::HotkeyOrigin = Arc::new(Mutex::new(None));
    let pending_voice = Arc::new(AtomicU64::new(0));
    let voice_scope = Arc::new(Mutex::new(None::<(u64, projects::BrainScope)>));
    let queued_voice = Arc::new(Mutex::new(None::<(u64, String, projects::BrainScope)>));
    let active_voice = Arc::new(Mutex::new(None::<VoiceTurn>));
    let voice_config = crate::config::AgentPaths::new()
        .map_err(io::Error::other)
        .and_then(|paths| crate::config::AgentConfig::load(&paths))
        .map(|settings| settings.voice);
    let voice_config = match voice_config {
        Ok(config) if config.enabled() => {
            window.set_voice_available(true);
            Some(config)
        }
        Ok(_) => None,
        Err(error) => {
            window.set_voice_status(format!("Voice unavailable: {error}").into());
            None
        }
    };
    let voice_config = Rc::new(RefCell::new(voice_config));
    let answer_speech = Rc::new(RefCell::new(None::<(u64, Arc<AnswerSpeech>)>));
    let stop_answer = answer_speech.clone();
    window.on_stop_answer_speech(move || {
        if let Some((_, answer)) = stop_answer.borrow_mut().take() {
            cancel_answer_playback(&answer);
            answer.invalidate();
        }
    });
    let speaker_answer = answer_speech.clone();
    let speaker_config = voice_config.clone();
    let speaker_window = window.as_weak();
    let speaker_generation = generation.clone();
    window.on_speak_answer(move || {
        let Some((request_id, answer)) = speaker_answer.borrow().as_ref().cloned() else {
            return;
        };
        let Some(config) = speaker_config.borrow().clone() else {
            return;
        };
        let Some(ui) = speaker_window.upgrade() else {
            return;
        };
        if ui.get_answer_speaking() {
            cancel_answer_playback(&answer);
            ui.set_answer_speaking(false);
            return;
        }
        if !ui.get_answer_speak_ready() {
            return;
        }
        let Some((session, speech_id, cancelled)) = answer.start_playback() else {
            return;
        };
        ui.set_answer_speaking(true);
        let worker_window = speaker_window.clone();
        let worker_generation = speaker_generation.clone();
        let _ = std::thread::Builder::new()
            .name("answer-speaker".into())
            .spawn(move || {
                let mut offset = 0;
                let mut phrase_id = 0_u32;
                'read: while let Some(text) = answer.next(session, &mut offset) {
                    for phrase in speech_chunks(&text) {
                        if cancelled.load(Ordering::Acquire) {
                            break;
                        }
                        phrase_id += 1;
                        let result = crate::speech_ipc::synthesize(speech_id, phrase_id, &phrase)
                            .and_then(|wav| {
                                voice_playback::play(
                                    &wav,
                                    config.output_device(),
                                    cancelled.clone(),
                                )
                            });
                        if let Err(error) = result {
                            if !cancelled.load(Ordering::Acquire) {
                                let _ = worker_window.upgrade_in_event_loop(move |ui| {
                                    ui.set_voice_status(
                                        format!("Could not read answer aloud: {error}").into(),
                                    );
                                });
                            }
                            break 'read;
                        }
                    }
                }
                let current = answer.finish_playback(session);
                let _ = worker_window.upgrade_in_event_loop(move |ui| {
                    if current && worker_generation.load(Ordering::Relaxed) == request_id {
                        ui.set_answer_speaking(false);
                    }
                });
            });
    });
    let hotkey_guard = Rc::new(RefCell::new(None::<hotkey::HotkeyGuard>));
    settings::install(
        &window,
        voice_config.clone(),
        hotkey_guard.clone(),
        hotkey_origin.clone(),
    );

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
    let close_pending = pending.clone();
    let close_voice_state = voice_state.clone();
    let close_voice_capture = voice_capture.clone();
    let close_queued_voice = queued_voice.clone();
    let close_pending_voice = pending_voice.clone();
    let close_voice_scope = voice_scope.clone();
    let close_active_voice = active_voice.clone();
    window.on_close_window(move || {
        let transcribing = {
            let mut state = close_voice_state.lock().unwrap();
            let id = state.current_transcription();
            state.cancel();
            id
        };
        if let Some(id) = transcribing {
            let _ = std::thread::Builder::new()
                .name("speech-close-transcribe".into())
                .spawn(move || {
                    let _ =
                        crate::speech_ipc::cancel(crate::protocol::SpeechKind::Transcription, id);
                });
        }
        close_queued_voice.lock().unwrap().take();
        close_pending_voice.store(0, Ordering::Release);
        close_voice_scope.lock().unwrap().take();
        if let Some(turn) = close_active_voice.lock().unwrap().as_ref() {
            turn.cancelled.store(true, Ordering::Release);
            turn.speech_cancelled.store(true, Ordering::Release);
            turn.acknowledgement.stop();
            let turn_id = turn.request_id;
            let _ = std::thread::Builder::new()
                .name("speech-close-synthesis".into())
                .spawn(move || {
                    let _ =
                        crate::speech_ipc::cancel(crate::protocol::SpeechKind::Synthesis, turn_id);
                });
            let _ = std::thread::Builder::new()
                .name("voice-close-cancel".into())
                .spawn(move || request_turn_cancel(turn_id));
        }
        if let Some((_, capture)) = close_voice_capture.borrow_mut().take() {
            let _ = std::thread::Builder::new()
                .name("voice-close".into())
                .spawn(move || capture.cancel());
        }
        if let Some(sender) = close_pending.lock().ok().and_then(|mut p| p.take()) {
            let _ = sender.send(false);
        }
        if let Some(ui) = close_window.upgrade()
            && let Err(error) = ui.window().hide()
        {
            eprintln!("Could not close desktop window: {error}");
        }
        if let Some(ui) = close_window.upgrade() {
            ui.invoke_project_cancel();
            ui.set_request_progress("".into());
            ui.set_provisional_reply("".into());
            ui.set_memory_open(false);
            ui.set_settings_open(false);
            ui.set_projects_open(false);
            ui.set_memory_confirming(false);
            ui.set_voice_state(
                if ui.get_inference_state() == "processing"
                    || ui.get_inference_state() == "approval"
                {
                    "settling".into()
                } else {
                    "idle".into()
                },
            );
        }
    });

    let press_window = window.as_weak();
    let press_state = voice_state.clone();
    let press_capture = voice_capture.clone();
    let press_config = voice_config.clone();
    let press_active_voice = active_voice.clone();
    let press_queued_voice = queued_voice.clone();
    let press_voice_scope = voice_scope.clone();
    let press_hotkey_origin = hotkey_origin.clone();
    window.on_voice_press(move || {
        let hotkey_press = press_hotkey_origin.lock().unwrap().clone();
        if hotkey_press
            .as_ref()
            .is_some_and(|press| press.is_released())
        {
            return;
        }
        let config = press_config.borrow();
        let Some(config) = config.as_ref() else {
            return;
        };
        let Some(ui) = press_window.upgrade() else {
            return;
        };
        if ui.get_voice_muted() {
            ui.invoke_focus_input();
            return;
        }
        let interrupted = match press_active_voice.lock().unwrap().as_ref() {
            Some(turn) if !turn.cancelled.load(Ordering::Acquire) => return,
            Some(_) => true,
            None => false,
        };
        if !interrupted
            && matches!(
                ui.get_inference_state().as_str(),
                "processing" | "approval" | "settling"
            )
        {
            return;
        }
        let Some(id) = press_state.lock().unwrap().press() else {
            return;
        };
        let Some(scope) = projects::scope(&ui) else {
            press_state.lock().unwrap().cancel();
            ui.set_voice_status("Agent brain status is unavailable; voice was not started.".into());
            return;
        };
        *press_voice_scope.lock().unwrap() = Some((id, scope));
        press_queued_voice.lock().unwrap().take();
        ui.set_voice_preview("".into());
        ui.set_voice_state("starting".into());
        ui.set_voice_status("Starting microphone... speak when the beep ends.".into());
        let capture_window = press_window.clone();
        let capture_state = press_state.clone();
        match Capture::start(
            config.input_device(),
            config.output_device(),
            move |event| {
                let state = capture_state.clone();
                let _ = capture_window.upgrade_in_event_loop(move |ui| match event {
                    CaptureEvent::Ready if state.lock().unwrap().ready(id) => {
                        ui.set_voice_state("listening".into());
                        ui.set_voice_status("".into());
                    }
                    CaptureEvent::Finished => {
                        let state = state.lock().unwrap();
                        let current =
                            state.is(id, Phase::Starting) || state.is(id, Phase::Listening);
                        drop(state);
                        if current {
                            ui.invoke_voice_release();
                        }
                    }
                    _ => {}
                });
            },
        ) {
            Ok(capture) => {
                if let Some(press) = hotkey_press {
                    press.attach_latch(capture.latch());
                }
                *press_capture.borrow_mut() = Some((id, capture));
            }
            Err(error) => {
                press_state.lock().unwrap().fail(id);
                ui.set_voice_state("error".into());
                ui.set_voice_status(format!("Microphone unavailable: {error}").into());
            }
        }
    });

    let release_window = window.as_weak();
    let release_state = voice_state.clone();
    let release_capture = voice_capture.clone();
    let release_pending_voice = pending_voice.clone();
    let release_queued_voice = queued_voice.clone();
    let release_voice_scope = voice_scope.clone();
    window.on_voice_release(move || {
        let Some((id, capture)) = release_capture.borrow_mut().take() else {
            return;
        };
        let captured_scope = release_voice_scope.lock().unwrap().take()
            .filter(|(utterance, _)| *utterance == id).map(|(_, scope)| scope);
        let Some(captured_scope) = captured_scope else { capture.cancel(); return; };
        capture.release();
        if !release_state.lock().unwrap().release(id) {
            capture.cancel();
            return;
        }
        let Some(ui) = release_window.upgrade() else {
            capture.cancel();
            return;
        };
        ui.set_voice_state("transcribing".into());
        let worker_window = release_window.clone();
        let worker_state = release_state.clone();
        let worker_pending_voice = release_pending_voice.clone();
        let worker_queued_voice = release_queued_voice.clone();
        let spawn = std::thread::Builder::new()
            .name("voice-transcribe".into())
            .spawn(move || {
                let released = std::time::Instant::now();
                let result = capture.stop().and_then(|wav| {
                    tracing::debug!(
                        utterance_id = id,
                        elapsed_ms = released.elapsed().as_millis(),
                        "Voice capture finalized"
                    );
                    let started = std::time::Instant::now();
                    let result = crate::speech_ipc::transcribe(id, &wav);
                    tracing::debug!(
                        utterance_id = id,
                        elapsed_ms = started.elapsed().as_millis(),
                        "Moonshine transcription settled"
                    );
                    result
                });
                let scope_is_current = matches!(
                    crate::ipc::request_with_approval(&Request::BrainStatus, &mut |_, _| Ok(false)),
                    Ok(Response::BrainStatus { brain, epoch, .. })
                        if brain == captured_scope.id && epoch == captured_scope.epoch
                );
                let _ = worker_window.upgrade_in_event_loop(move |ui| {
                    if !worker_state.lock().unwrap().complete(id, result.is_ok()) {
                        return;
                    }
                    match result {
                        Ok(text) => {
                            if !scope_is_current || !projects::same_scope(&ui, &captured_scope) {
                                ui.set_voice_preview(text.into());
                                ui.set_voice_status("Project changed during transcription; transcript was not sent.".into());
                                ui.set_voice_state("preview".into());
                                return;
                            }
                            if matches!(
                                ui.get_inference_state().as_str(),
                                "processing" | "approval" | "settling"
                            ) {
                                *worker_queued_voice.lock().unwrap() = Some((id, text.clone(), captured_scope));
                                ui.set_voice_preview(text.into());
                                ui.set_voice_status(
                                    "Transcript ready; waiting for the previous turn to settle."
                                        .into(),
                                );
                                ui.set_voice_state("preview".into());
                            } else {
                                worker_pending_voice.store(id, Ordering::Release);
                                ui.set_voice_preview("".into());
                                ui.invoke_submit(text.into());
                            }
                        }
                        Err(error) => {
                            ui.set_voice_status(
                                format!("Voice transcription failed: {error}").into(),
                            );
                            ui.set_voice_state("error".into());
                        }
                    }
                });
            });
        if let Err(error) = spawn {
            release_state.lock().unwrap().fail(id);
            ui.set_voice_state("error".into());
            ui.set_voice_status(format!("Could not start transcription: {error}").into());
        }
    });

    let cancel_window = window.as_weak();
    let cancel_state = voice_state.clone();
    let cancel_capture = voice_capture.clone();
    let cancel_queued_voice = queued_voice.clone();
    let cancel_pending_voice = pending_voice.clone();
    let cancel_voice_scope = voice_scope.clone();
    let cancel_active_voice = active_voice.clone();
    let cancel_pending = pending.clone();
    window.on_voice_cancel(move || {
        let transcribing = {
            let mut state = cancel_state.lock().unwrap();
            let id = state.current_transcription();
            state.cancel();
            id
        };
        if let Some(id) = transcribing {
            let _ = std::thread::Builder::new()
                .name("speech-transcribe-cancel".into())
                .spawn(move || { let _ = crate::speech_ipc::cancel(crate::protocol::SpeechKind::Transcription, id); });
        }
        cancel_queued_voice.lock().unwrap().take();
        cancel_pending_voice.store(0, Ordering::Release);
        cancel_voice_scope.lock().unwrap().take();
        if let Some((_, capture)) = cancel_capture.borrow_mut().take() {
            let _ = std::thread::Builder::new()
                .name("voice-cancel".into())
                .spawn(move || capture.cancel());
        }
        let active = cancel_active_voice.lock().unwrap();
        if let Some(turn) = active.as_ref() {
            turn.cancelled.store(true, Ordering::Release);
            turn.speech_cancelled.store(true, Ordering::Release);
            turn.acknowledgement.stop();
            let speech_id = turn.request_id;
            let _ = std::thread::Builder::new()
                .name("speech-synthesis-cancel".into())
                .spawn(move || { let _ = crate::speech_ipc::cancel(crate::protocol::SpeechKind::Synthesis, speech_id); });
            if let Some(ui) = cancel_window.upgrade() {
            ui.set_request_progress("".into());
            ui.set_provisional_reply("".into());
                let provider_active = ui.get_inference_state() == "processing"
                    || ui.get_inference_state() == "approval";
                if provider_active {
                    let turn_id = turn.request_id;
                    let status_window = cancel_window.clone();
                    let _ = std::thread::Builder::new()
                        .name("voice-turn-cancel".into())
                        .spawn(move || {
                            let result = request_turn_cancel(turn_id);
                            if !matches!(result, Ok(TurnState::CancelRequested | TurnState::Settled)) {
                                let _ = status_window.upgrade_in_event_loop(move |ui| {
                                    ui.set_voice_status("Cancellation requested locally; provider status is uncertain until settlement.".into());
                                });
                            }
                        });
                } else if ui.get_inference_state() == "settling" {
                    let turn_id = turn.request_id;
                    let status_window = cancel_window.clone();
                    let status_active = cancel_active_voice.clone();
                    let _ = std::thread::Builder::new()
                        .name("voice-turn-reconcile".into())
                        .spawn(move || {
                            let response = crate::ipc::request_with_approval(
                                &Request::TurnStatus { turn_id }, &mut |_, _| Ok(false));
                            let _ = status_window.upgrade_in_event_loop(move |ui| {
                                if matches!(response, Ok(Response::TurnStatus { turn_id: returned, state: TurnState::Settled }) if returned == turn_id) {
                                    let mut active = status_active.lock().unwrap();
                                    if active.as_ref().is_some_and(|turn| turn.request_id == turn_id) {
                                        active.take();
                                        ui.set_inference_state("error".into());
                                        ui.set_voice_state("idle".into());
                                        ui.set_voice_status("Agent settled; response was unavailable. Ready for another turn.".into());
                                    }
                                } else {
                                    ui.set_voice_status("Agent turn is still active or status is unknown. Try again after it settles.".into());
                                }
                            });
                        });
                }
                if ui.get_inference_state() == "approval"
                    && let Some(sender) = cancel_pending.lock().ok().and_then(|mut p| p.take())
                {
                    let _ = sender.send(false);
                    ui.set_approval_summary("".into());
                    ui.set_inference_state("processing".into());
                }
                if !provider_active && ui.get_inference_state() == "success" {
                    drop(active);
                    cancel_active_voice.lock().unwrap().take();
                    ui.set_voice_state("idle".into());
                    ui.set_voice_status("Local speech stopped; completed answer remains visible.".into());
                    return;
                }
                if ui.get_inference_state() == "processing"
                    || ui.get_inference_state() == "approval"
                {
                    ui.set_voice_state("settling".into());
                    ui.set_voice_status(
                        "Listening stopped; agent request is still running until it settles."
                            .into(),
                    );
                } else {
                    ui.set_voice_state("settling".into());
                    ui.set_voice_status("Stopping local speech; answer remains visible.".into());
                }
            }
            return;
        }
        drop(active);
        if let Some(ui) = cancel_window.upgrade() {
            ui.set_request_progress("".into());
            ui.set_provisional_reply("".into());
            ui.set_voice_state("idle".into());
            ui.set_voice_status(
                "Voice capture stopped; any in-flight transcription is ignored.".into(),
            );
        }
    });

    let mute_window = window.as_weak();
    let mute_active_voice = active_voice.clone();
    window.on_toggle_voice_mute(move || {
        let Some(ui) = mute_window.upgrade() else {
            return;
        };
        let muted = !ui.get_voice_muted();
        ui.set_voice_muted(muted);
        if !muted {
            if ui.get_voice_state() != "settling" {
                ui.set_voice_status("".into());
            }
            return;
        }
        if matches!(
            ui.get_voice_state().as_str(),
            "starting" | "listening" | "transcribing"
        ) {
            ui.invoke_voice_cancel();
            ui.set_voice_status("Voice muted; text responses only.".into());
        } else if let Some(turn) = mute_active_voice.lock().unwrap().as_ref() {
            turn.speech_cancelled.store(true, Ordering::Release);
            turn.acknowledgement.stop();
            let id = turn.request_id;
            let _ = std::thread::Builder::new()
                .name("speech-mute-cancel".into())
                .spawn(move || {
                    let _ = crate::speech_ipc::cancel(crate::protocol::SpeechKind::Synthesis, id);
                });
            let settling = ui.get_inference_state() == "settling";
            ui.set_voice_state(
                if settling {
                    "settling"
                } else if ui.get_inference_state() == "processing" {
                    "thinking"
                } else {
                    "idle"
                }
                .into(),
            );
            ui.set_voice_status(
                if settling {
                    "Voice muted; provider settlement is still unverified."
                } else {
                    "Voice muted; answer remains in the transcript."
                }
                .into(),
            );
        } else {
            ui.set_voice_status("Voice muted; text responses only.".into());
        }
    });

    let weak_window = window.as_weak();

    let list_window = window.as_weak();
    let list_generation = memory_generation.clone();
    window.on_load_memory(move || {
        load_memory_page(list_window.clone(), list_generation.clone(), None, None);
    });
    let more_window = window.as_weak();
    let more_generation = memory_generation.clone();
    window.on_more_memory(move || {
        if let Some(ui) = more_window.upgrade()
            && let Ok(id) = ui.get_memory_next_before().to_string().parse::<i64>()
        {
            load_memory_page(more_window.clone(), more_generation.clone(), Some(id), None);
        }
    });
    let search_window = window.as_weak();
    let search_generation = memory_generation.clone();
    window.on_search_memory(move || {
        if let Some(ui) = search_window.upgrade() {
            let query = ui.get_memory_query().to_string();
            load_memory_page(
                search_window.clone(),
                search_generation.clone(),
                None,
                Some(query),
            );
        }
    });
    let correct_window = window.as_weak();
    let correct_generation = memory_generation.clone();
    window.on_correct_memory(move || {
        if let Some(ui) = correct_window.upgrade()
            && ui.get_inference_state() != "processing"
            && ui.get_inference_state() != "approval"
            && let (Ok(source_id), Ok(expected_revision)) = (
                ui.get_memory_selected_id().to_string().parse::<i64>(),
                ui.get_memory_selected_revision().to_string().parse::<i64>(),
            )
        {
            correct_memory_row(
                correct_window.clone(),
                correct_generation.clone(),
                source_id,
                expected_revision,
                ui.get_memory_claim().to_string(),
            );
        }
    });
    let learning_window = window.as_weak();
    let learning_generation = memory_generation.clone();
    window.on_record_learning(move || {
        if let Some(ui) = learning_window.upgrade()
            && matches!(projects::scope(&ui), Some(scope) if matches!(scope.id, BrainId::Project(_)))
            && matches!(ui.get_memory_selected_kind().as_str(), "exchange" | "correction")
            && let (Ok(source_id), Ok(source_revision)) = (
                ui.get_memory_selected_id().to_string().parse::<i64>(),
                ui.get_memory_selected_revision().to_string().parse::<i64>(),
            )
        {
            let kind = match ui.get_learning_kind().as_str() {
                "Objective" => crate::protocol::LearningKind::Objective,
                "Exercise" => crate::protocol::LearningKind::Exercise,
                "Hint" => crate::protocol::LearningKind::Hint,
                "Attempt" => crate::protocol::LearningKind::Attempt,
                "Unresolved" => crate::protocol::LearningKind::Unresolved,
                "Preference" => crate::protocol::LearningKind::Preference,
                "Checkpoint" => crate::protocol::LearningKind::Checkpoint,
                _ => return,
            };
            record_learning_note(
                learning_window.clone(),
                learning_generation.clone(),
                source_id,
                source_revision,
                kind,
                ui.get_learning_note().to_string(),
            );
        }
    });
    let delete_window = window.as_weak();
    let delete_generation = memory_generation.clone();
    window.on_delete_memory(move || {
        if let Some(ui) = delete_window.upgrade()
            && ui.get_inference_state() != "processing"
            && ui.get_inference_state() != "approval"
            && let (Ok(id), Ok(revision)) = (
                ui.get_memory_selected_id().to_string().parse::<i64>(),
                ui.get_memory_selected_revision().to_string().parse::<i64>(),
            )
        {
            delete_memory_row(
                delete_window.clone(),
                delete_generation.clone(),
                id,
                revision,
            );
        }
    });

    let inspect_window = window.as_weak();
    let inspect_generation = memory_generation.clone();
    window.on_inspect_memory(move || {
        if let Some(ui) = inspect_window.upgrade()
            && let Ok(id) = ui.get_memory_selected_id().to_string().parse::<i64>()
        {
            inspect_memory_row(inspect_window.clone(), inspect_generation.clone(), id);
        }
    });
    let clear_window = window.as_weak();
    let clear_generation = memory_generation.clone();
    window.on_clear_memory(move || {
        if clear_window.upgrade().is_some_and(|ui| !ui.get_memory_dormant()) {
            memory_owner_control(clear_window.clone(), clear_generation.clone(), Request::MemoryClear,
                "Clear active working context; stored documents remain available for explicit topic recall".into(), false, None, false);
        }
    });
    let all_window = window.as_weak();
    let all_generation = memory_generation.clone();
    window.on_delete_all_memory(move || {
        if let Some(ui) = all_window.upgrade() {
            let dormant = ui.get_memory_dormant();
            let target = if dormant {
                MemoryTarget::Dormant
            } else {
                MemoryTarget::Active
            };
            let expected = if dormant {
                "Delete all dormant memory.db documents and indexes"
            } else {
                "Delete all active context documents and indexes"
            };
            memory_owner_control(
                all_window.clone(),
                all_generation.clone(),
                Request::MemoryDeleteAll { target },
                expected.into(),
                false,
                None,
                dormant,
            );
        }
    });
    let reuse_window = window.as_weak();
    let reuse_generation = memory_generation.clone();
    window.on_reuse_memory(move || {
        if let Some(ui) = reuse_window.upgrade()
            && !ui.get_memory_dormant()
            && ui.get_memory_selected_kind() == "observation"
            && let (Ok(id), Ok(revision)) = (
                ui.get_memory_selected_id().to_string().parse::<i64>(),
                ui.get_memory_selected_revision().to_string().parse::<i64>(),
            )
        {
            memory_owner_control(
                reuse_window.clone(),
                reuse_generation.clone(),
                Request::MemoryReuse {
                    id,
                    expected_revision: revision,
                    expected_epoch: 0,
                },
                format!("Select prior uncertain observation #{id} r{revision}; Captured "),
                true,
                Some((id, revision)),
                false,
            );
        }
    });

    let approve_pending = pending.clone();
    let approve_window = window.as_weak();
    window.on_approve_action(move || {
        if let Some(sender) = approve_pending.lock().ok().and_then(|mut p| p.take()) {
            let _ = sender.send(true);
        }
        if let Some(ui) = approve_window.upgrade() {
            ui.set_approval_summary("".into());
            ui.set_inference_state("processing".into());
        }
    });
    let deny_pending = pending.clone();
    let deny_window = window.as_weak();
    window.on_deny_action(move || {
        if let Some(sender) = deny_pending.lock().ok().and_then(|mut p| p.take()) {
            let _ = sender.send(false);
        }
        if let Some(ui) = deny_window.upgrade() {
            ui.set_approval_summary("".into());
            ui.set_inference_state("processing".into());
        }
    });

    let submit_pending_voice = pending_voice.clone();
    let submit_queued_voice = queued_voice.clone();
    let submit_active_voice = active_voice.clone();
    let submit_voice_state = voice_state.clone();
    let submit_voice_config = voice_config.clone();
    let submit_answer_speech = answer_speech.clone();
    window.on_submit(move |prompt| {
        let prompt = prompt.to_string();
        if prompt.trim().is_empty() {
            return;
        }
        let Some(ui) = weak_window.upgrade() else {
            return;
        };
        if matches!(ui.get_inference_state().as_str(), "processing" | "approval" | "settling") {
            return;
        }
        let Some(scope) = projects::scope(&ui) else {
            ui.set_status("Agent brain status is unavailable; wait for reconnection.".into());
            return;
        };
        let voice_id = submit_pending_voice.swap(0, Ordering::AcqRel);
        let voice_id = if ui.get_voice_muted() { 0 } else { voice_id };
        submit_queued_voice.lock().unwrap().take();
        if voice_id == 0 && matches!(ui.get_voice_state().as_str(), "listening" | "transcribing") {
            ui.invoke_voice_cancel();
        }
        if let Some(previous) = submit_active_voice.lock().unwrap().take() {
            previous.cancelled.store(true, Ordering::Release);
            previous.speech_cancelled.store(true, Ordering::Release);
            previous.acknowledgement.stop();
            let id = previous.request_id;
            let _ = std::thread::Builder::new()
                .name("speech-replaced-cancel".into())
                .spawn(move || {
                    let _ = crate::speech_ipc::cancel(crate::protocol::SpeechKind::Synthesis, id);
                });
        }
        let read_path = ui.get_read_path().to_string();
        let write_path = ui.get_write_path().to_string();
        let image_path = ui.get_image_path().to_string();
        let selected_model = ui.get_selected_model().to_string();
        let configured_model = ui.get_configured_model().to_string();
        let private = ui.get_private_next();
        let references = if ui.get_chat_reference_id().is_empty() {
            Vec::new()
        } else {
            let (Ok(exchange_id), Ok(revision)) = (
                ui.get_chat_reference_id().parse::<i64>(),
                ui.get_chat_reference_revision().parse::<i64>(),
            ) else {
                ui.set_status("Selected chat reference is stale; choose the turn again.".into());
                return;
            };
            vec![crate::protocol::ChatTurnRef {
                chat_id: ui.get_chat_reference_chat_id().to_string(),
                exchange_id,
                revision,
            }]
        };
        if private && !references.is_empty() {
            ui.set_status("A private chat cannot attach a saved turn.".into());
            return;
        }
        let model_override = !private && !selected_model.trim().is_empty() && selected_model != configured_model;
        if matches!(scope.id, BrainId::Project(_))
            && (!read_path.is_empty() || !write_path.is_empty() || !image_path.is_empty())
        {
            ui.set_status("Project reads use the confirmed folder grant; exact file and image selections are unavailable here.".into());
            return;
        }
        if private && !image_path.is_empty() {
            ui.set_status("Image selections are available for normal turns only.".into());
            return;
        }
        let turn_key = if private {
            None
        } else {
            match fresh_turn_key() {
                Ok(key) => Some(key),
                Err(error) => {
                    ui.set_status(format!("Cannot start this turn: {error}").into());
                    return;
                }
            }
        };
        ui.set_chat_reference_id("".into());
        ui.set_chat_reference_chat_id("".into());
        ui.set_chat_reference_revision("".into());
        ui.set_read_path("".into());
        ui.set_write_path("".into());
        ui.set_image_path("".into());
        ui.set_attachment_name("".into());
        let request_id = generation.fetch_add(2, Ordering::Relaxed).wrapping_add(2);
        let started = Instant::now();
        if let Some((_, previous)) = submit_answer_speech.borrow_mut().take() {
            cancel_answer_playback(&previous);
            previous.invalidate();
        }
        let current_answer_speech = Arc::new(AnswerSpeech::new());
        *submit_answer_speech.borrow_mut() = Some((request_id, current_answer_speech.clone()));
        let mentor_provisional = crate::inference::provisional::ENABLED
            && matches!(scope.id, BrainId::Project(_));
        let provisional_pending = Arc::new(AtomicBool::new(mentor_provisional));
        if voice_id != 0 {
            *submit_active_voice.lock().unwrap() = Some(VoiceTurn {
                request_id,
                cancelled: Arc::new(AtomicBool::new(false)),
                speech_cancelled: Arc::new(AtomicBool::new(false)),
                acknowledgement: Arc::new(acknowledgement::Acknowledgement::new(request_id - 1)),
            });
            ui.set_voice_state("thinking".into());
        } else {
            submit_voice_state.lock().unwrap().cancel();
            ui.set_voice_state("idle".into());
        }
        chats::retain_visible_turn(&ui);
        if private && !ui.get_private_chat_active() {
            // The first private turn starts a separate RAM conversation.
            ui.set_transcript_rows(ModelRc::new(VecModel::<TranscriptTurnRow>::from(Vec::new())));
        }
        ui.set_voice_preview("".into());
        ui.set_current_turn_id(request_id.to_string().into());
        ui.set_current_turn_key(turn_key.clone().unwrap_or_default().into());
        ui.set_current_turn_time(utc_now().into());
        ui.set_current_work_expanded(true);
        ui.set_current_work_elapsed("".into());
        ui.set_current_work_details("".into());
        ui.set_user_message(prompt.clone().into());
        ui.set_reply("".into());
        ui.set_provisional_reply("".into());
        ui.set_answer_blocks(ModelRc::new(VecModel::<AnswerBlock>::from(Vec::new())));
        ui.set_answer_speak_ready(false);
        ui.set_answer_speaking(false);
        ui.set_status("".into());
        ui.set_memory_open(false);
        ui.set_memory_confirming(false);
        ui.set_inference_state("processing".into());

        let worker_window = weak_window.clone();
        let result_generation = generation.clone();
        let worker_pending = pending.clone();
        let result_active_voice = submit_active_voice.clone();
        let result_queued_voice = submit_queued_voice.clone();
        let result_pending_voice = submit_pending_voice.clone();
        let result_voice_state = submit_voice_state.clone();
        let result_voice_config = submit_voice_config.borrow().clone();
        let result_answer_speech = current_answer_speech.clone();
        let (speech_sender, speech_receiver) = mpsc::sync_channel::<SpeechWork>(2);
        let speech_sender = Arc::new(speech_sender);
        // The timer holds only a weak sender, so it cannot keep a completed
        // answer's speech worker waiting for a cue that never becomes due.
        let timer_sender = Arc::downgrade(&speech_sender);
        let worker_timer_sender = timer_sender.clone();
        let worker_pending_provisional = Arc::clone(&provisional_pending);
        let timer_acknowledgement = submit_active_voice.lock().unwrap().as_ref()
            .filter(|turn| turn.request_id == request_id)
            .map(|turn| turn.acknowledgement.clone());
        let spawn = spawn_ask(move || {
                let is_voice = voice_id != 0;
                // Stream every visible answer; the desktop groups model tokens
                // into sentence-sized updates before it changes the window.
                let stream_request = true;
                let read_path = (!read_path.trim().is_empty()).then_some(read_path);
                let write_path = (!write_path.trim().is_empty()).then_some(write_path);
                let image_path = (!image_path.trim().is_empty()).then_some(image_path);
                let model = model_override.then_some(selected_model);
                // Bind the first-party text and finalized voice paths to the
                // daemon's currently published chat before sending either
                // kind of Ask. A concurrent switch makes the scoped request
                // stale instead of silently moving it to the new chat.
                let chat_scope = if private {
                    Ok(None)
                } else {
                    match crate::ipc::request_with_approval(&Request::ChatStatus, &mut |_, _| Ok(false)) {
                        Ok(Response::ChatStatus { brain, brain_epoch, chat, chat_epoch, .. })
                            if brain == scope.id && brain_epoch == scope.epoch =>
                                Ok(Some(crate::protocol::ChatRef { id: chat.id, epoch: chat_epoch })),
                        Ok(Response::Error { message }) => Err(io::Error::other(message)),
                        Ok(_) => Err(io::Error::new(io::ErrorKind::Interrupted, "Selected brain changed before chat admission")),
                        Err(error) => Err(error),
                    }
                };
                let chat = chat_scope.as_ref().ok().cloned().flatten();
                let request = if stream_request {
                    Request::ScopedAskStream {
                        brain: scope.id.clone(),
                        epoch: scope.epoch,
                        chat: chat.clone(), turn_key: turn_key.clone(), references: references.clone(),
                        turn_id: request_id,
                        prompt,
                        read_path,
                        write_path,
                        model,
                        image_path,
                        private,
                    }
                } else {
                    Request::ScopedAsk {
                        brain: scope.id.clone(),
                        epoch: scope.epoch,
                        chat, turn_key, references,
                        prompt,
                        read_path,
                        write_path,
                        model,
                        image_path,
                        private,
                    }
                };
                let cancelled = result_active_voice
                    .lock()
                    .unwrap()
                    .as_ref()
                    .filter(|turn| turn.request_id == request_id)
                    .map(|turn| turn.cancelled.clone());
                let speech_cancelled = result_active_voice
                    .lock()
                    .unwrap()
                    .as_ref()
                    .filter(|turn| turn.request_id == request_id)
                    .map(|turn| turn.speech_cancelled.clone());
                let speech_worker = if let (Some(config), Some(speech_cancelled)) =
                    (result_voice_config, speech_cancelled.clone())
                {
                    let speech_window = worker_window.clone();
                    let speech_active = result_active_voice.clone();
                    std::thread::Builder::new()
                        .name("voice-phrases".into())
                        .spawn(move || {
                            speak_queued(
                                speech_receiver,
                                config,
                                speech_cancelled,
                                speech_window,
                                speech_active,
                                request_id,
                            )
                        }).ok()
                } else {
                    None
                };
                let acknowledgement = result_active_voice
                    .lock().unwrap().as_ref()
                    .filter(|turn| turn.request_id == request_id)
                    .map(|turn| turn.acknowledgement.clone());
                let approval_window = worker_window.clone();
                let mut approve = |_: &str, summary: &str| {
                    if let Some(ack) = &acknowledgement { ack.stop(); }
                    if cancelled.as_ref().is_some_and(|flag| flag.load(Ordering::Acquire)) {
                        return Ok(false);
                    }
                    let approval_generation = result_generation.clone();
                    let approval_cancelled = cancelled.clone();
                    let (sender, receiver) = mpsc::channel();
                    *worker_pending
                        .lock()
                        .map_err(|_| io::Error::other("Approval state poisoned"))? = Some(sender);
                    let summary = summary.to_owned();
                    approval_window
                        .upgrade_in_event_loop(move |ui| {
                            if !should_apply_progress(approval_generation.load(Ordering::Relaxed), request_id,
                                &ui.get_inference_state(), approval_cancelled.as_ref().is_some_and(|flag| flag.load(Ordering::Acquire))) { return; }
                            ui.set_request_progress("Waiting for your approval.".into());
                            ui.set_approval_summary(summary.into());
                            ui.set_inference_state("approval".into());
                        })
                        .map_err(io::Error::other)?;
                    let approved = receiver
                        .recv_timeout(std::time::Duration::from_secs(55))
                        .unwrap_or(false);
                    worker_pending
                        .lock()
                        .map_err(|_| io::Error::other("Approval state poisoned"))?
                        .take();
                    let approval_generation = result_generation.clone();
                    let approval_cancelled = cancelled.clone();
                    let _ = approval_window.upgrade_in_event_loop(move |ui| {
                        if approval_generation.load(Ordering::Relaxed) != request_id { return; }
                        if !approval_cancelled.as_ref().is_some_and(|flag| flag.load(Ordering::Acquire)) {
                            ui.set_request_progress("Waiting for the agent response...".into());
                        }
                        ui.set_approval_summary("".into());
                        ui.set_inference_state("processing".into());
                    });
                    Ok(approved)
                };
                let mut phrases = Phrases::default();
                let mut provisional = String::new();
                let mut answer_chunks = AnswerChunks::default();
                let mut queued_any = false;
                let mut speech_skipped = false;
                let progress_window = worker_window.clone();
                let progress_generation = result_generation.clone();
                let result = if let Err(error) = chat_scope {
                    Err(error)
                } else if stream_request {
                    crate::ipc::request_stream_with_provisional(&request, &mut approve, &mut |delta| {
                        if cancelled
                            .as_ref()
                            .is_some_and(|flag| flag.load(Ordering::Acquire))
                        {
                            return Ok(());
                        }
                        if let Some(ack) = &acknowledgement { ack.stop(); }
                        if is_voice {
                            for phrase in phrases.push(delta) {
                                let sent = speech_sender.try_send(SpeechWork::Answer(phrase)).is_ok();
                                queued_any |= sent;
                                speech_skipped |= !sent;
                            }
                        }
                        for chunk in answer_chunks.push(delta) {
                            provisional.push_str(&chunk);
                            let visible = provisional.clone();
                            let speak_ready = sentence_count(&visible) >= 4
                                && !result_answer_speech.is_invalidated();
                            result_answer_speech.publish(&visible, false);
                            let generation = progress_generation.clone();
                            let progress_cancelled = cancelled.clone();
                            let _ = progress_window.upgrade_in_event_loop(move |ui| {
                                if should_apply_progress(
                                    generation.load(Ordering::Relaxed),
                                    request_id,
                                    &ui.get_inference_state(),
                                    progress_cancelled.as_ref().is_some_and(|flag| flag.load(Ordering::Acquire)),
                                ) {
                                    ui.set_request_progress("Receiving answer text...".into());
                                    ui.set_answer_blocks(render_answer(&visible));
                                    ui.set_provisional_reply(visible.into());
                                    ui.set_answer_speak_ready(speak_ready);
                                }
                            });
                        }
                        Ok(())
                    }, &mut |_thought| {
                        worker_pending_provisional.store(false, Ordering::Release);
                        let status_window = worker_window.clone();
                        let status_generation = result_generation.clone();
                        let status_scope = scope.clone();
                        let status_ack = acknowledgement.clone();
                        let status_sender = worker_timer_sender.clone();
                        let _ = status_window.upgrade_in_event_loop(move |ui| {
                            if !should_apply_result(status_generation.load(Ordering::Relaxed), request_id,
                                &ui.get_inference_state()) || !projects::same_scope(&ui, &status_scope)
                                || !ui.window().is_visible() { return; }
                            // A provisional model message is never UI work or speech.
                            // The ordinary timed cue may still acknowledge the turn.
                            if let Some(ack) = &status_ack {
                                show_acknowledgement(&ui, &status_generation, request_id,
                                    ack, &status_sender, false);
                            }
                        });
                        Ok(())
                    }, &mut |activity| {
                        let activity_window = worker_window.clone();
                        let activity_generation = result_generation.clone();
                        let activity_scope = scope.clone();
                        let activity_cancelled = cancelled.clone();
                        let _ = activity_window.upgrade_in_event_loop(move |ui| {
                            if should_apply_activity(
                                activity_generation.load(Ordering::Relaxed),
                                request_id,
                                ui.get_current_turn_id().as_str(),
                                ui.get_inference_state().as_str(),
                                projects::same_scope(&ui, &activity_scope),
                                activity_cancelled.as_ref().is_some_and(|flag| flag.load(Ordering::Acquire)),
                            ) {
                                chats::append_activity(&ui, activity);
                            }
                        });
                        Ok(())
                    })
                } else {
                    crate::ipc::request_with_approval(&request, &mut approve)
                };
                if let Some(ack) = &acknowledgement { ack.stop(); }
                let uncertain = is_voice && result.is_err() && !wait_for_turn_settlement(request_id);
                let (state, text) = answer(result);
                if state == "success" {
                    result_answer_speech.publish(&text, true);
                } else {
                    result_answer_speech.invalidate();
                }
                let final_speak_ready = state == "success"
                    && !text.trim().is_empty()
                    && !result_answer_speech.is_invalidated();
                if is_voice
                    && state != "success"
                    && let Some(flag) = &cancelled
                {
                    flag.store(true, Ordering::Release);
                }
                if is_voice
                    && state == "success"
                    && !cancelled
                        .as_ref()
                        .is_some_and(|flag| flag.load(Ordering::Acquire))
                {
                    for phrase in phrases.finish(&text) {
                        let sent = speech_sender.try_send(SpeechWork::Answer(phrase)).is_ok();
                        queued_any |= sent;
                        speech_skipped |= !sent;
                    }
                }
                drop(speech_sender);
                let final_generation = result_generation.clone();
                let final_scope = scope.clone();
                let measured = elapsed_label(started.elapsed());
                if let Err(error) = worker_window.upgrade_in_event_loop(move |ui| {
                    if should_apply_result(
                        final_generation.load(Ordering::Relaxed),
                        request_id,
                        &ui.get_inference_state(),
                    ) && projects::same_scope(&ui, &final_scope)
                        && ui.get_current_turn_id().as_str() == request_id.to_string() {
                        ui.set_request_progress("".into());
                        ui.set_provisional_reply("".into());
                        ui.set_answer_blocks(render_answer(&text));
                        ui.set_reply(text.into());
                        ui.set_answer_speak_ready(final_speak_ready);
                        if state == "success" && !uncertain {
                            ui.set_current_work_elapsed(measured.into());
                            ui.set_current_work_expanded(false);
                        }
                        ui.set_inference_state(if uncertain { "settling" } else { state }.into());
                    }
                }) {
                    eprintln!("Could not update desktop window: {error}");
                }
                let speech_result = match speech_worker {
                    Some(worker) => worker
                        .join()
                        .unwrap_or_else(|_| Err(io::Error::other("Speech worker panicked"))),
                    None if is_voice => Err(io::Error::other("Speech worker unavailable")),
                    None => Ok(()),
                };
                if is_voice {
                    let status_generation = result_generation.clone();
                    let _ = worker_window.upgrade_in_event_loop(move |ui| {
                        if status_generation.load(Ordering::Relaxed) != request_id {
                            return;
                        }
                        let mut active = result_active_voice.lock().unwrap();
                        if !active
                            .as_ref()
                            .is_some_and(|turn| turn.request_id == request_id)
                        {
                            return;
                        }
                        if uncertain {
                            if !result_voice_state.lock().unwrap().has_newer_capture(voice_id) {
                                ui.set_voice_state("settling".into());
                                ui.set_voice_status("Provider settlement is unverified. Press voice to check again; no new request is admitted here.".into());
                            }
                            return;
                        }
                        active.take();
                        let newer_capture = result_voice_state.lock().unwrap().has_newer_capture(voice_id);
                        if !newer_capture {
                            if state != "success" {
                                ui.set_voice_state("error".into());
                                ui.set_voice_status(
                                    "Voice request failed; text remains available.".into(),
                                );
                            } else if cancelled
                                .as_ref()
                                .is_some_and(|flag| flag.load(Ordering::Acquire))
                            {
                                ui.set_voice_state("idle".into());
                                ui.set_voice_status(
                                    "Local speech stopped; answer remains visible.".into(),
                                );
                            } else if speech_cancelled
                                .as_ref()
                                .is_some_and(|flag| flag.load(Ordering::Acquire))
                            {
                                ui.set_voice_state("idle".into());
                                ui.set_voice_status("Voice muted; answer remains in the transcript.".into());
                            } else if let Err(error) = speech_result {
                                ui.set_voice_state("error".into());
                                ui.set_voice_status(
                                    format!("Could not play local speech: {error}").into(),
                                );
                            } else {
                                ui.set_voice_state("idle".into());
                                ui.set_voice_status(
                                    if speech_skipped {
                                        "Some speech was skipped; full answer is visible."
                                    } else if queued_any {
                                        "Spoken answer complete."
                                    } else {
                                        "Text answer complete; no speakable phrase."
                                    }
                                    .into(),
                                );
                            }
                        }
                        drop(active);
                        let queued = result_queued_voice.lock().unwrap().take();
                        if let Some((id, text, scope)) = queued {
                            let is_preview = result_voice_state.lock().unwrap().is(id, Phase::Preview);
                            if is_preview && projects::same_scope(&ui, &scope) {
                                result_pending_voice.store(id, Ordering::Release);
                                ui.set_voice_preview("".into());
                                ui.invoke_submit(text.into());
                            } else if is_preview {
                                ui.set_voice_preview(text.into());
                                ui.set_voice_status("Project changed; queued transcript was not sent.".into());
                            }
                        }
                    });
                }
            });
        if spawn.is_ok() && let Some(acknowledgement) = timer_acknowledgement {
            let timer_window = weak_window.clone();
            let timer_generation = generation.clone();
            let timer_pending = Arc::clone(&provisional_pending);
            let fallback_window = timer_window.clone();
            let fallback_generation = timer_generation.clone();
            let fallback_ack = acknowledgement.clone();
            let fallback_sender = timer_sender.clone();
            slint::Timer::single_shot(acknowledgement.remaining(), move || {
                let Some(ui) = timer_window.upgrade() else {
                    acknowledgement.stop();
                    return;
                };
                show_acknowledgement(&ui, &timer_generation, request_id, &acknowledgement,
                    &timer_sender, timer_pending.load(Ordering::Acquire));
            });
            if mentor_provisional {
                slint::Timer::single_shot(crate::inference::provisional::DEADLINE
                    + std::time::Duration::from_millis(100), move || {
                    provisional_pending.store(false, Ordering::Release);
                    if let Some(ui) = fallback_window.upgrade() {
                        show_acknowledgement(&ui, &fallback_generation, request_id,
                            &fallback_ack, &fallback_sender, false);
                    } else {
                        fallback_ack.stop();
                    }
                });
            }
        }
        if let Err(error) = spawn {
            if voice_id != 0 {
                submit_active_voice.lock().unwrap().take();
                ui.set_voice_state("error".into());
            }
            ui.set_inference_state("error".into());
            ui.set_request_progress("".into());
            ui.set_provisional_reply("".into());
            let message = format!("Could not start request: {error}");
            ui.set_answer_blocks(render_answer(&message));
            ui.set_reply(message.into());
        }
    });

    *hotkey_guard.borrow_mut() = if let Some(binding) = voice_config
        .borrow()
        .as_ref()
        .and_then(|config| config.hotkey())
    {
        match hotkey::start(binding, window.as_weak(), hotkey_origin) {
            Ok(guard) => Some(guard),
            Err(error) => {
                eprintln!("Voice hotkey unavailable: {error}");
                window.set_voice_status(format!("Voice hotkey unavailable: {error}").into());
                None
            }
        }
    } else {
        None
    };
    window.show()?;
    refresh_models(window.as_weak());
    // LM Studio can load or unload a model while this window remains open.
    let model_timer = slint::Timer::default();
    let model_window = window.as_weak();
    model_timer.start(
        slint::TimerMode::Repeated,
        Duration::from_secs(10),
        move || {
            refresh_models(model_window.clone());
        },
    );
    let picker_window = window.as_weak();
    window.on_pick_attachment(move || {
        let Some(ui) = picker_window.upgrade() else {
            return;
        };
        if ui.get_picking_attachment() {
            return;
        }
        ui.set_picking_attachment(true);
        let result_window = picker_window.clone();
        let spawn = std::thread::Builder::new()
            .name("desktop-file-picker".into())
            .spawn(move || {
                let picked = rfd::FileDialog::new().pick_file();
                let _ = result_window.upgrade_in_event_loop(move |ui| {
                    ui.set_picking_attachment(false);
                    let Some(path) = picked else {
                        return;
                    };
                    let valid = std::fs::symlink_metadata(&path)
                        .is_ok_and(|metadata| metadata.file_type().is_file());
                    if !valid {
                        ui.set_status("Choose a regular file, not a link or folder.".into());
                        return;
                    }
                    let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
                        ui.set_status("File name is not valid UTF-8.".into());
                        return;
                    };
                    let Some(selected) = path.to_str() else {
                        ui.set_status("File path is not valid UTF-8.".into());
                        return;
                    };
                    if picked_image(&path) {
                        ui.set_image_path(selected.into());
                        ui.set_read_path("".into());
                    } else {
                        ui.set_read_path(selected.into());
                        ui.set_image_path("".into());
                    }
                    ui.set_attachment_name(name.into());
                    ui.set_status("".into());
                });
            });
        if let Err(error) = spawn {
            ui.set_picking_attachment(false);
            ui.set_status(format!("Could not open file picker: {error}").into());
        }
    });
    let clear_window = window.as_weak();
    window.on_clear_attachment(move || {
        if let Some(ui) = clear_window.upgrade() {
            ui.set_read_path("".into());
            ui.set_image_path("".into());
            ui.set_attachment_name("".into());
        }
    });
    let mini_size = window.window().size();
    let mode_window = window.as_weak();
    window.on_toggle_window_mode(move || {
        let Some(ui) = mode_window.upgrade() else {
            return;
        };
        let extended = !ui.get_window_extended();
        let geometry = if extended {
            x11_position::extended_geometry(mini_size.width, mini_size.height)
        } else {
            x11_position::initial_position(mini_size.width, mini_size.height)
                .map(|position| (position, mini_size.height))
        };
        match geometry {
            Ok((position, height)) => {
                ui.set_window_height(height as f32 / ui.window().scale_factor());
                ui.window()
                    .set_size(slint::PhysicalSize::new(mini_size.width, height));
                ui.window().set_position(position);
                ui.set_window_extended(extended);
            }
            Err(error) => ui.set_status(format!("Could not change window size: {error}").into()),
        }
    });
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
    let event_loop_result = slint::run_event_loop_until_quit();
    model_timer.stop();
    if let Some(turn) = active_voice.lock().unwrap().as_ref() {
        turn.cancelled.store(true, Ordering::Release);
        turn.speech_cancelled.store(true, Ordering::Release);
        turn.acknowledgement.stop();
    }
    event_loop_result?;
    window.hide()?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{
        answer, elapsed_label, should_acknowledge, should_apply_activity, should_apply_progress,
        should_apply_result, spawn_ask, utc_now,
    };
    use crate::protocol::Response;
    use std::io;
    use std::time::Duration;

    #[test]
    fn turn_timing_uses_explicit_utc_and_monotonic_elapsed_formats() {
        let now = utc_now();
        assert!(now == "Time unavailable" || (now.len() == 20 && now.ends_with('Z')));
        assert_eq!(elapsed_label(Duration::from_millis(2400)), "2.4s");
        assert_eq!(elapsed_label(Duration::from_secs(65)), "1m 05s");
    }

    #[test]
    #[ignore = "requires disposable X11 display"]
    fn slint_turn_disclosure_never_labels_unsettled_states_finished() {
        let ui = super::AssistantWindow::new().unwrap();
        for (state, label) in [
            ("processing", "Working"),
            ("approval", "Awaiting approval"),
            ("settling", "Settling"),
            ("error", "Failed"),
            ("success", "Finished"),
        ] {
            ui.set_inference_state(state.into());
            assert_eq!(ui.get_current_work_status().as_str(), label);
        }
        ui.set_inference_state("processing".into());
        ui.set_voice_state("settling".into());
        assert_eq!(ui.get_current_work_status().as_str(), "Settling");
    }

    #[test]
    fn late_results_cannot_replace_a_new_request() {
        assert!(should_apply_result(2, 2, "processing"));
        assert!(!should_apply_result(2, 1, "processing"));
        assert!(!should_apply_result(2, 2, "success"));
    }

    #[test]
    fn ask_worker_starts_after_ui_setup_and_stale_progress_is_rejected() {
        use std::sync::{Arc, Mutex};
        let events = Arc::new(Mutex::new(Vec::new()));
        let worker_events = events.clone();
        events.lock().unwrap().push("UI setup");
        spawn_ask(move || {
            let mut events = worker_events.lock().unwrap();
            assert_eq!(*events, ["UI setup"]);
            events.push("provider output");
        })
        .unwrap()
        .join()
        .unwrap();
        assert_eq!(*events.lock().unwrap(), ["UI setup", "provider output"]);
        assert!(should_apply_progress(2, 2, "processing", false));
        assert!(!should_apply_progress(2, 1, "processing", false));
        assert!(!should_apply_progress(2, 2, "processing", true));
        assert!(!should_apply_progress(2, 2, "approval", false));
        assert!(!should_apply_progress(2, 2, "success", false));
        assert!(!should_apply_progress(2, 2, "error", false));
    }

    #[test]
    fn activity_rejects_wrong_turn_scope_cancelled_and_finished_callbacks() {
        assert!(should_apply_activity(8, 8, "8", "processing", true, false));
        assert!(should_apply_activity(8, 8, "8", "approval", true, false));
        assert!(!should_apply_activity(8, 7, "8", "processing", true, false));
        assert!(!should_apply_activity(8, 8, "7", "processing", true, false));
        assert!(!should_apply_activity(
            8,
            8,
            "8",
            "processing",
            false,
            false
        ));
        assert!(!should_apply_activity(8, 8, "8", "processing", true, true));
        assert!(!should_apply_activity(8, 8, "8", "success", true, false));
        assert!(!should_apply_activity(8, 8, "8", "settling", true, false));
    }

    #[test]
    fn delayed_cue_requires_the_visible_active_processing_turn() {
        assert!(should_acknowledge(2, 2, "processing", "thinking", true));
        for state in ["approval", "error", "settling", "success", "idle"] {
            assert!(!should_acknowledge(2, 2, state, "thinking", true));
        }
        assert!(!should_acknowledge(2, 2, "processing", "settling", true));
        assert!(!should_acknowledge(2, 1, "processing", "thinking", true));
        assert!(!should_acknowledge(2, 2, "processing", "thinking", false));
    }

    #[test]
    fn cue_failure_does_not_poison_bounded_answer_queue() {
        use super::{SpeechWork, drain_speech_queue};
        use std::sync::{atomic::AtomicBool, mpsc};
        let (sender, receiver) = mpsc::sync_channel(2);
        sender.try_send(SpeechWork::Acknowledge).unwrap();
        sender.try_send(SpeechWork::Answer("Four.".into())).unwrap();
        drop(sender);
        let mut events = Vec::new();
        drain_speech_queue(receiver, &AtomicBool::new(false), |work, id| match work {
            SpeechWork::Acknowledge => {
                events.push("cue failed");
                Err(io::Error::other("TTS unavailable"))
            }
            SpeechWork::Answer(text) => {
                assert_eq!((id, text.as_str()), (1, "Four."));
                events.push("answer played");
                Ok(())
            }
        })
        .unwrap();
        assert_eq!(events, ["cue failed", "answer played"]);
    }

    #[test]
    fn request_failures_return_to_an_error_state() {
        for result in [
            Err(io::Error::new(io::ErrorKind::TimedOut, "timeout")),
            Err(io::Error::new(io::ErrorKind::Interrupted, "cancelled")),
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
