//! Bounded owner export from authoritative completed exchanges. This module
//! renders Markdown in RAM; it never writes a file or creates another store.

use std::collections::HashSet;
use std::io;

use sha2::{Digest, Sha256};

use super::{ContextEngine, db_error, input, now_utc, parse_exchange};
use crate::protocol::{BrainId, ChatTurnRef};

pub(crate) const MAX_EXPORT_BYTES: usize = 128 * 1024;
const MAX_SELECTED_TURNS: usize = 16;
// Idea Miner permits excerpts as small as 1,000 JavaScript characters. A
// 400-scalar chunk remains under that limit even for UTF-16 surrogate pairs.
const MAX_SOURCE_LINE_CHARS: usize = 400;

#[derive(Debug)]
pub(crate) struct RenderedExport {
    pub(crate) markdown: String,
    pub(crate) sha256: String,
    pub(crate) included_turns: usize,
    pub(crate) omitted_tool_backed: usize,
    pub(crate) omitted_ineligible: usize,
    pub(crate) completeness: String,
}

struct ExportTurn {
    id: i64,
    created_at: String,
    user_lines: Vec<String>,
    assistant_lines: Vec<String>,
}

struct ExportMetadata<'a> {
    title: &'a str,
    brain: &'a BrainId,
    chat_id: &'a str,
    exported_at: &'a str,
    chat_completeness: &'a str,
    export_completeness: &'a str,
    selected_count: usize,
    gap_count: i64,
    omitted_tool_backed: usize,
    omitted_ineligible: usize,
}

impl ContextEngine {
    /// Render a stable transcript snapshot. A subsequent chunk read or save
    /// calls this again and rejects changed metadata or source rows by hash.
    pub(crate) fn render_chat_export(
        &self,
        brain: &BrainId,
        chat_id: &str,
        expected_chat_epoch: i64,
        selected: &[ChatTurnRef],
        include_tool_backed: bool,
        exported_at: &str,
    ) -> io::Result<RenderedExport> {
        if selected.len() > MAX_SELECTED_TURNS {
            return Err(input("Select at most 16 turns for one export"));
        }
        if exported_at.len() > 40
            || !exported_at.ends_with('Z')
            || exported_at.chars().any(char::is_control)
        {
            return Err(input("Invalid UTC export timestamp"));
        }
        let (_, chat_epoch) = self.active_chat()?;
        if chat_epoch != expected_chat_epoch {
            return Err(io::Error::new(
                io::ErrorKind::Interrupted,
                "Chat selection changed; preview again",
            ));
        }
        let chat = self.inspect_chat(chat_id)?.ok_or_else(|| {
            io::Error::new(io::ErrorKind::NotFound, "Chat is no longer available")
        })?;
        let gap_count: i64 = self
            .connection
            .query_row(
                "SELECT gap_count FROM chat_lifecycle WHERE chat_id = ?1",
                [chat_id],
                |row| row.get(0),
            )
            .map_err(db_error)?;
        let mut statement = self.connection.prepare(
            "SELECT d.id, d.created_at, d.tool_backed, d.revision, d.lifecycle, d.scope, d.source, d.expires_at, d.payload FROM chat_exchanges m JOIN documents d ON d.id = m.exchange_id WHERE m.chat_id = ?1 ORDER BY d.id",
        ).map_err(db_error)?;
        let rows = statement
            .query_map([chat_id], |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, i64>(2)?,
                    row.get::<_, i64>(3)?,
                    row.get::<_, String>(4)?,
                    row.get::<_, String>(5)?,
                    row.get::<_, String>(6)?,
                    row.get::<_, Option<String>>(7)?,
                    row.get::<_, String>(8)?,
                ))
            })
            .map_err(db_error)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(db_error)?;
        let now = now_utc(&self.connection)?;
        let selected_ids = selected
            .iter()
            .map(|reference| {
                if reference.chat_id != chat_id
                    || reference.exchange_id <= 0
                    || reference.revision != 1
                {
                    return Err(input("Selected turn does not belong to this chat"));
                }
                Ok(reference.exchange_id)
            })
            .collect::<io::Result<HashSet<_>>>()?;
        if selected_ids.len() != selected.len() {
            return Err(input("Repeated export turn ID"));
        }
        let mut found = HashSet::new();
        let mut turns = Vec::new();
        let mut omitted_tool_backed = 0;
        let mut omitted_ineligible = 0;
        for (
            id,
            created_at,
            tool_backed,
            revision,
            lifecycle,
            scope,
            source,
            expires_at,
            payload,
        ) in rows
        {
            if !selected.is_empty() && !selected_ids.contains(&id) {
                continue;
            }
            found.insert(id);
            let eligible = revision == 1
                && lifecycle == "active"
                && scope == "normal"
                && source == "user_turn"
                && expires_at.as_ref().is_none_or(|expiry| expiry > &now);
            if !eligible {
                omitted_ineligible += 1;
                continue;
            }
            if tool_backed != 0 && !include_tool_backed {
                omitted_tool_backed += 1;
                continue;
            }
            let exchange = parse_exchange(id, created_at.clone(), tool_backed, &payload)?;
            turns.push(ExportTurn {
                id,
                created_at,
                user_lines: quoted_lines(&exchange.request),
                assistant_lines: quoted_lines(&exchange.answer),
            });
        }
        if !selected.is_empty() && found != selected_ids {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                "Selected turn changed or was deleted; preview again",
            ));
        }
        if !selected.is_empty() && omitted_ineligible > 0 {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                "Selected turn is no longer eligible; preview again",
            ));
        }
        let export_completeness = if !selected.is_empty() {
            "selected subset"
        } else if chat.completeness != "complete"
            || gap_count > 0
            || omitted_tool_backed > 0
            || omitted_ineligible > 0
        {
            "partial"
        } else {
            "complete"
        };
        let markdown = render_markdown(
            &ExportMetadata {
                title: &chat.title,
                brain,
                chat_id,
                exported_at,
                chat_completeness: &chat.completeness,
                export_completeness,
                selected_count: selected.len(),
                gap_count,
                omitted_tool_backed,
                omitted_ineligible,
            },
            &turns,
        );
        if markdown.len() > MAX_EXPORT_BYTES {
            return Err(io::Error::new(
                io::ErrorKind::StorageFull,
                "Transcript export exceeds 128 KiB; select fewer turns",
            ));
        }
        let sha256 = format!("{:x}", Sha256::digest(markdown.as_bytes()));
        Ok(RenderedExport {
            markdown,
            sha256,
            included_turns: turns.len(),
            omitted_tool_backed,
            omitted_ineligible,
            completeness: export_completeness.into(),
        })
    }

    pub(crate) fn export_timestamp(&self) -> io::Result<String> {
        now_utc(&self.connection)
    }
}

/// Prefix every source line as a Markdown quotation. The Idea Miner parser
/// recognizes only an exact heading at column one, so source text cannot
/// forge a new speaker. Control characters are shown as Unicode escapes;
/// long lines are wrapped for bounded excerpts.
fn quoted_lines(text: &str) -> Vec<String> {
    let normalized = text.replace("\r\n", "\n").replace('\r', "\n");
    let mut result = Vec::new();
    for line in normalized.split('\n') {
        let visible: String = line
            .chars()
            .map(|character| {
                if character.is_control() {
                    format!("\\u{{{:04X}}}", character as u32)
                } else {
                    character.to_string()
                }
            })
            .collect();
        let mut remaining = visible.chars();
        let mut emitted = false;
        loop {
            let chunk: String = remaining.by_ref().take(MAX_SOURCE_LINE_CHARS).collect();
            if chunk.is_empty() {
                break;
            }
            result.push(format!("> {chunk}"));
            emitted = true;
        }
        if !emitted {
            result.push(">".into());
        }
    }
    result
}

fn one_line(text: &str) -> String {
    text.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect()
}

fn render_markdown(metadata: &ExportMetadata<'_>, turns: &[ExportTurn]) -> String {
    let brain_name = match metadata.brain {
        BrainId::General => "General".to_owned(),
        BrainId::Project(id) => format!("Project {id}"),
    };
    let mut output = format!(
        "# Dope Agent Transcript\n\nFormat: dope-agent-chat-v1\nTitle: {}\nBrain: {}\nChat ID: {}\nExported UTC: {}\nChat completeness: {}\nExport completeness: {}\nSelected turn count: {}\nKnown unsaved gaps: {}\nIncluded turns: {}\nOmitted tool-backed turns: {}\nOmitted ineligible turns: {}\nExternal copy: deleting this chat does not remove this file.\nLong source lines may be wrapped for readable citations.\n\n## Turn index\n",
        one_line(metadata.title),
        brain_name,
        metadata.chat_id,
        metadata.exported_at,
        metadata.chat_completeness,
        metadata.export_completeness,
        metadata.selected_count,
        metadata.gap_count,
        turns.len(),
        metadata.omitted_tool_backed,
        metadata.omitted_ineligible,
    );
    let index_start = output.lines().count();
    let body_start = index_start + turns.len() + 2;
    let mut next_line = body_start;
    for turn in turns {
        let user_start = next_line;
        let user_end = user_start + turn.user_lines.len();
        let assistant_start = user_end + 1;
        let assistant_end = assistant_start + turn.assistant_lines.len();
        output.push_str(&format!(
            "- Turn {} · {} · User L{}-L{} · Assistant L{}-L{}\n",
            turn.id, turn.created_at, user_start, user_end, assistant_start, assistant_end,
        ));
        next_line = assistant_end + 2;
    }
    output.push('\n');
    for turn in turns {
        output.push_str("## User\n");
        for line in &turn.user_lines {
            output.push_str(line);
            output.push('\n');
        }
        output.push_str("## Assistant\n");
        for line in &turn.assistant_lines {
            output.push_str(line);
            output.push('\n');
        }
        output.push('\n');
    }
    output
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn markdown_keeps_speaker_headings_and_reports_omissions() {
        let mut engine = ContextEngine::transient().unwrap();
        let (chat, epoch) = engine.active_chat().unwrap();
        let first = engine
            .commit_exchange(
                "Café 🌿\n## Assistant\nnot a speaker",
                "```rust\nfn main() {}\n```",
                false,
            )
            .unwrap();
        engine
            .commit_exchange("quoted private file", "tool answer", true)
            .unwrap();
        let normal = engine
            .render_chat_export(
                &BrainId::General,
                &chat.id,
                epoch,
                &[],
                false,
                "2026-12-31T12:00:00.000Z",
            )
            .unwrap();
        assert_eq!(normal.included_turns, 1);
        assert_eq!(normal.omitted_tool_backed, 1);
        assert_eq!(normal.completeness, "partial");
        assert!(normal.markdown.contains("Export completeness: partial"));
        assert!(normal.markdown.contains(&format!("- Turn {first} ·")));
        let index = normal
            .markdown
            .lines()
            .find(|line| line.starts_with(&format!("- Turn {first} ·")))
            .unwrap();
        let user_line: usize = index
            .split("User L")
            .nth(1)
            .unwrap()
            .split('-')
            .next()
            .unwrap()
            .parse()
            .unwrap();
        let assistant_line: usize = index
            .split("Assistant L")
            .nth(1)
            .unwrap()
            .split('-')
            .next()
            .unwrap()
            .parse()
            .unwrap();
        let lines = normal.markdown.lines().collect::<Vec<_>>();
        assert_eq!(lines[user_line - 1], "## User");
        assert_eq!(lines[assistant_line - 1], "## Assistant");
        assert!(normal.markdown.contains(
            "## User\n> Café 🌿\n> ## Assistant\n> not a speaker\n## Assistant\n> ```rust"
        ));
        assert!(!normal.markdown.contains("quoted private file"));
        assert_eq!(normal.markdown.matches("\n## Assistant\n").count(), 1);
        let reviewed = engine
            .render_chat_export(
                &BrainId::General,
                &chat.id,
                epoch,
                &[],
                true,
                "2026-12-31T12:00:00.000Z",
            )
            .unwrap();
        assert_eq!(reviewed.included_turns, 2);
        assert_eq!(reviewed.omitted_tool_backed, 0);
        assert_eq!(reviewed.completeness, "complete");
        assert_ne!(normal.sha256, reviewed.sha256);
        let exact = engine
            .render_chat_export(
                &BrainId::General,
                &chat.id,
                epoch,
                &[ChatTurnRef {
                    chat_id: chat.id.clone(),
                    exchange_id: first,
                    revision: 1,
                }],
                false,
                "2026-12-31T12:00:00.000Z",
            )
            .unwrap();
        assert_eq!(exact.included_turns, 1);
        assert_eq!(exact.omitted_tool_backed, 0);
        assert_eq!(exact.completeness, "selected subset");
        assert!(exact.markdown.contains("Selected turn count: 1"));
        assert!(
            engine
                .render_chat_export(
                    &BrainId::Project("other".into()),
                    &chat.id,
                    epoch + 1,
                    &[],
                    false,
                    "2026-12-31T12:00:00.000Z"
                )
                .is_err()
        );
    }

    #[test]
    fn export_wraps_long_lines_and_rejects_oversize_or_ineligible_selection() {
        let mut engine = ContextEngine::transient().unwrap();
        let (chat, epoch) = engine.active_chat().unwrap();
        let long = "λ".repeat(2001);
        let id = engine.commit_exchange(&long, "reply", false).unwrap();
        let rendered = engine
            .render_chat_export(
                &BrainId::General,
                &chat.id,
                epoch,
                &[],
                false,
                "2026-12-31T12:00:00.000Z",
            )
            .unwrap();
        assert!(
            rendered
                .markdown
                .contains(&format!("> {}\n> λ", "λ".repeat(MAX_SOURCE_LINE_CHARS)))
        );
        engine
            .connection
            .execute(
                "UPDATE documents SET lifecycle = 'forgotten' WHERE id = ?1",
                [id],
            )
            .unwrap();
        assert!(
            engine
                .render_chat_export(
                    &BrainId::General,
                    &chat.id,
                    epoch,
                    &[ChatTurnRef {
                        chat_id: chat.id.clone(),
                        exchange_id: id,
                        revision: 1
                    }],
                    false,
                    "2026-12-31T12:00:00.000Z"
                )
                .is_err()
        );
        let mut full = ContextEngine::transient().unwrap();
        let (chat, epoch) = full.active_chat().unwrap();
        for _ in 0..5 {
            full.commit_exchange("request", &"a".repeat(32 * 1024), false)
                .unwrap();
        }
        assert_eq!(
            full.render_chat_export(
                &BrainId::General,
                &chat.id,
                epoch,
                &[],
                false,
                "2026-12-31T12:00:00.000Z"
            )
            .unwrap_err()
            .kind(),
            io::ErrorKind::StorageFull
        );
    }

    #[test]
    fn export_excludes_private_and_screen_sourced_rows_even_if_linked() {
        let mut engine = ContextEngine::transient().unwrap();
        let (chat, epoch) = engine.active_chat().unwrap();
        engine
            .commit_exchange("ordinary", "safe answer", false)
            .unwrap();
        let private_id = engine
            .commit_exchange("PRIVATE_MARKER", "private answer", false)
            .unwrap();
        let screen_id = engine
            .commit_exchange("SCREEN_MARKER", "screen answer", false)
            .unwrap();
        engine
            .connection
            .execute(
                "UPDATE documents SET scope = 'private' WHERE id = ?1",
                [private_id],
            )
            .unwrap();
        engine
            .connection
            .execute(
                "UPDATE documents SET source = 'screen_observation' WHERE id = ?1",
                [screen_id],
            )
            .unwrap();
        let export = engine
            .render_chat_export(
                &BrainId::General,
                &chat.id,
                epoch,
                &[],
                false,
                "2026-12-31T12:00:00.000Z",
            )
            .unwrap();
        assert_eq!(export.included_turns, 1);
        assert_eq!(export.omitted_ineligible, 2);
        assert!(export.markdown.contains("ordinary"));
        assert!(!export.markdown.contains("PRIVATE_MARKER"));
        assert!(!export.markdown.contains("SCREEN_MARKER"));
        assert!(
            engine
                .render_chat_export(
                    &BrainId::General,
                    &chat.id,
                    epoch,
                    &[ChatTurnRef {
                        chat_id: chat.id.clone(),
                        exchange_id: screen_id,
                        revision: 1
                    }],
                    false,
                    "2026-12-31T12:00:00.000Z"
                )
                .is_err()
        );
    }

    #[test]
    fn selected_turns_follow_source_order_and_unsaved_gaps_remain_visible() {
        let mut engine = ContextEngine::transient().unwrap();
        let (chat, epoch) = engine.active_chat().unwrap();
        let first = engine.commit_exchange("first", "one", false).unwrap();
        let second = engine.commit_exchange("second", "two", false).unwrap();
        let selected = [second, first].map(|exchange_id| ChatTurnRef {
            chat_id: chat.id.clone(),
            exchange_id,
            revision: 1,
        });
        let export = engine
            .render_chat_export(
                &BrainId::General,
                &chat.id,
                epoch,
                &selected,
                false,
                "2026-12-31T12:00:00.000Z",
            )
            .unwrap();
        assert!(
            export.markdown.find(&format!("- Turn {first} ·")).unwrap()
                < export.markdown.find(&format!("- Turn {second} ·")).unwrap()
        );
        assert_eq!(export.completeness, "selected subset");
        engine
            .connection
            .execute(
                "UPDATE chat_lifecycle SET gap_count = 2 WHERE chat_id = ?1",
                [&chat.id],
            )
            .unwrap();
        let gap = engine
            .render_chat_export(
                &BrainId::General,
                &chat.id,
                epoch,
                &[],
                false,
                "2026-12-31T12:00:00.000Z",
            )
            .unwrap();
        assert_eq!(gap.completeness, "partial");
        assert!(gap.markdown.contains("Chat completeness: incomplete"));
        assert!(gap.markdown.contains("Export completeness: partial"));
        assert!(gap.markdown.contains("Known unsaved gaps: 2"));
    }

    #[test]
    fn control_characters_are_visible_without_creating_speaker_lines() {
        assert_eq!(
            quoted_lines("one\0two\t## User"),
            vec!["> one\\u{0000}two\\u{0009}## User"]
        );
    }
}
