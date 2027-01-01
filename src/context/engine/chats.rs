//! Chat identity within one context-engine brain.
//!
//! Membership points to authoritative exchange documents. It never copies
//! request or answer text, so migration and later deletion have one source of
//! truth for payloads, provenance and search eligibility.

use std::io;

use rusqlite::{Connection, OptionalExtension, params};
use std::collections::HashSet;

use super::{
    CHAT_SCHEMA, ContextEngine, ExchangeDocument, LIFECYCLE_PREVIOUS_VERSION, RecallEvidence,
    TURN_KEY_PREVIOUS_VERSION, VERSION, db_error, input, invalid, parse_exchange,
};

const MAX_CHATS: i64 = 64;
const MAX_TITLE_BYTES: usize = 256;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ChatInfo {
    pub(crate) id: String,
    pub(crate) title: String,
    pub(crate) created_at: String,
    pub(crate) updated_at: String,
    pub(crate) archived: bool,
    pub(crate) use_saved_memory: bool,
    pub(crate) completeness: String,
}

impl From<ChatInfo> for crate::protocol::ChatSummary {
    fn from(chat: ChatInfo) -> Self {
        Self {
            id: chat.id,
            title: chat.title,
            created_at: chat.created_at,
            updated_at: chat.updated_at,
            archived: chat.archived,
            use_saved_memory: chat.use_saved_memory,
            completeness: chat.completeness,
        }
    }
}

impl ContextEngine {
    pub(crate) fn active_working_cutoff(&self) -> io::Result<i64> {
        self.connection.query_row(
            "SELECT l.working_cutoff FROM chat_state s JOIN chat_lifecycle l ON l.chat_id = s.active_chat_id WHERE s.id = 1",
            [], |row| row.get(0),
        ).map_err(db_error)
    }

    /// Mark a capacity failure without retaining the answer or request. The
    /// caller separately makes the unsaved result visible to the owner.
    pub(crate) fn record_unsaved_gap(&mut self, chat_id: &str, chat_epoch: i64) -> io::Result<()> {
        self.ensure_private()?;
        let next_authority = self
            .authority_epoch
            .checked_add(1)
            .ok_or_else(|| io::Error::other("Context epoch exhausted"))?;
        let transaction = self.connection.transaction().map_err(db_error)?;
        let (active_id, epoch): (String, i64) = transaction
            .query_row(
                "SELECT active_chat_id, epoch FROM chat_state WHERE id = 1",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .map_err(db_error)?;
        if active_id != chat_id || epoch != chat_epoch {
            return Err(io::Error::new(
                io::ErrorKind::Interrupted,
                "Chat changed before unsaved gap could be recorded",
            ));
        }
        transaction.execute(
            "UPDATE chat_lifecycle SET gap_count = gap_count + 1 WHERE chat_id = ?1 AND gap_count < 1000000",
            [chat_id],
        ).map_err(db_error)?;
        transaction.commit().map_err(db_error)?;
        self.authority_epoch = next_authority;
        Ok(())
    }

    /// Reset only this chat's implicit raw history. Transcript rows and
    /// separately controlled saved knowledge remain intact.
    pub(crate) fn clear_active_chat_context(
        &mut self,
        chat_id: &str,
        expected_epoch: i64,
    ) -> io::Result<i64> {
        self.ensure_private()?;
        let next_authority = self
            .authority_epoch
            .checked_add(1)
            .ok_or_else(|| io::Error::other("Context epoch exhausted"))?;
        let transaction = self.connection.transaction().map_err(db_error)?;
        let (active_id, epoch): (String, i64) = transaction
            .query_row(
                "SELECT active_chat_id, epoch FROM chat_state WHERE id = 1",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .map_err(db_error)?;
        if active_id != chat_id || epoch != expected_epoch {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "Chat selection changed; refresh and retry",
            ));
        }
        let cutoff: i64 = transaction
            .query_row(
                "SELECT coalesce(max(exchange_id), 0) FROM chat_exchanges WHERE chat_id = ?1",
                [chat_id],
                |row| row.get(0),
            )
            .map_err(db_error)?;
        transaction
            .execute(
                "UPDATE chat_lifecycle SET working_cutoff = ?1 WHERE chat_id = ?2",
                params![cutoff, chat_id],
            )
            .map_err(db_error)?;
        let next_epoch = epoch
            .checked_add(1)
            .ok_or_else(|| io::Error::other("Chat epoch exhausted"))?;
        transaction
            .execute(
                "UPDATE chat_state SET epoch = ?1 WHERE id = 1",
                [next_epoch],
            )
            .map_err(db_error)?;
        transaction.commit().map_err(db_error)?;
        self.authority_epoch = next_authority;
        Ok(next_epoch)
    }

    /// Delete the selected chat and all descendants of its exchange sources
    /// in one transaction. A replacement is chosen or created first so the
    /// active state never points at a deleted row, even during rollback.
    pub(crate) fn delete_active_chat(
        &mut self,
        chat_id: &str,
        expected_epoch: i64,
    ) -> io::Result<()> {
        self.ensure_private()?;
        let next_authority = self
            .authority_epoch
            .checked_add(1)
            .ok_or_else(|| io::Error::other("Context epoch exhausted"))?;
        let transaction = self.connection.transaction().map_err(db_error)?;
        let (active_id, epoch): (String, i64) = transaction
            .query_row(
                "SELECT active_chat_id, epoch FROM chat_state WHERE id = 1",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .map_err(db_error)?;
        if active_id != chat_id || epoch != expected_epoch {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "Active chat changed; refresh before deleting",
            ));
        }
        let replacement: Option<String> = transaction.query_row(
            "SELECT id FROM chats WHERE id != ?1 ORDER BY archived, updated_at DESC, id LIMIT 1",
            [chat_id], |row| row.get(0),
        ).optional().map_err(db_error)?;
        let replacement = if let Some(id) = replacement {
            id
        } else {
            let id: String = transaction
                .query_row("SELECT lower(hex(randomblob(16)))", [], |row| row.get(0))
                .map_err(db_error)?;
            transaction.execute("INSERT INTO chats(id, title, completeness) VALUES (?1, 'New chat', 'complete')", [&id]).map_err(db_error)?;
            transaction
                .execute("INSERT INTO chat_lifecycle(chat_id) VALUES (?1)", [&id])
                .map_err(db_error)?;
            id
        };
        let next_epoch = epoch
            .checked_add(1)
            .ok_or_else(|| io::Error::other("Chat epoch exhausted"))?;
        transaction
            .execute(
                "UPDATE chat_state SET active_chat_id = ?1, epoch = ?2 WHERE id = 1",
                params![replacement, next_epoch],
            )
            .map_err(db_error)?;
        let mut statement = transaction
            .prepare(
                "SELECT exchange_id FROM chat_exchanges WHERE chat_id = ?1 ORDER BY exchange_id",
            )
            .map_err(db_error)?;
        let ids = statement
            .query_map([chat_id], |row| row.get::<_, i64>(0))
            .map_err(db_error)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(db_error)?;
        drop(statement);
        for id in ids {
            super::delete_subtree(&transaction, id)?;
        }
        transaction
            .execute("DELETE FROM chats WHERE id = ?1", [chat_id])
            .map_err(db_error)?;
        transaction.commit().map_err(db_error)?;
        self.authority_epoch = next_authority;
        Ok(())
    }

    /// Archive changes list prominence only; neither transcript nor prompt
    /// eligibility is affected.
    pub(crate) fn archive_active_chat(
        &mut self,
        chat_id: &str,
        expected_epoch: i64,
        archived: bool,
    ) -> io::Result<i64> {
        self.ensure_private()?;
        let next_authority = self
            .authority_epoch
            .checked_add(1)
            .ok_or_else(|| io::Error::other("Context epoch exhausted"))?;
        let transaction = self.connection.transaction().map_err(db_error)?;
        let (active_id, epoch): (String, i64) = transaction
            .query_row(
                "SELECT active_chat_id, epoch FROM chat_state WHERE id = 1",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .map_err(db_error)?;
        if active_id != chat_id || epoch != expected_epoch {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "Chat selection changed; refresh and retry",
            ));
        }
        transaction
            .execute(
                "UPDATE chats SET archived = ?1 WHERE id = ?2",
                params![i64::from(archived), chat_id],
            )
            .map_err(db_error)?;
        let next_epoch = epoch
            .checked_add(1)
            .ok_or_else(|| io::Error::other("Chat epoch exhausted"))?;
        transaction
            .execute(
                "UPDATE chat_state SET epoch = ?1 WHERE id = 1",
                [next_epoch],
            )
            .map_err(db_error)?;
        transaction.commit().map_err(db_error)?;
        self.authority_epoch = next_authority;
        Ok(next_epoch)
    }

    /// Bounded per-brain usage and the selected chat's gap count. SQLite
    /// payload bytes are logical content, not on-disk page consumption.
    pub(crate) fn transcript_usage(&self) -> io::Result<crate::protocol::ChatUsage> {
        let retained_turns: i64 = self.connection.query_row(
            "SELECT count(*) FROM documents WHERE kind = 'exchange' AND scope = 'normal' AND source = 'user_turn'",
            [], |row| row.get(0),
        ).map_err(db_error)?;
        let payload_bytes: i64 = self
            .connection
            .query_row(
                "SELECT coalesce(sum(length(CAST(payload AS BLOB))), 0) FROM documents",
                [],
                |row| row.get(0),
            )
            .map_err(db_error)?;
        let active_chat_unsaved_gaps: i64 = self.connection.query_row(
            "SELECT l.gap_count FROM chat_state s JOIN chat_lifecycle l ON l.chat_id = s.active_chat_id WHERE s.id = 1",
            [], |row| row.get(0),
        ).map_err(db_error)?;
        Ok(crate::protocol::ChatUsage {
            retained_turns,
            turn_limit: self.transcript_turn_limit,
            payload_bytes,
            payload_limit_bytes: super::MAX_TOTAL_PAYLOAD_BYTES,
            active_chat_unsaved_gaps,
        })
    }

    /// Copy only explicitly selected, completed, non-tool turns from another
    /// chat in this same engine. No durable link is written. The caller runs
    /// this again while assembling the prompt, so deletion or expiry between
    /// admission and snapshot construction fails visibly.
    pub(crate) fn selected_chat_turns(
        &self,
        references: &[crate::protocol::ChatTurnRef],
    ) -> io::Result<Vec<RecallEvidence>> {
        if references.len() > 4 {
            return Err(input("Select at most four other-chat turns"));
        }
        let (active_chat, _) = self.active_chat_policy()?;
        let mut seen = HashSet::new();
        let mut evidence = Vec::with_capacity(references.len());
        for reference in references {
            if reference.exchange_id <= 0
                || reference.revision != 1
                || reference.chat_id == active_chat
                || !seen.insert(reference.exchange_id)
            {
                return Err(input("Invalid or repeated other-chat turn selection"));
            }
            let row = self.connection.query_row(
                "SELECT d.created_at, d.tool_backed, d.payload FROM chat_exchanges m JOIN documents d ON d.id = m.exchange_id JOIN chats c ON c.id = m.chat_id WHERE m.exchange_id = ?1 AND m.chat_id = ?2 AND d.kind = 'exchange' AND d.scope = 'normal' AND d.source = 'user_turn' AND d.revision = ?3 AND d.lifecycle = 'active' AND d.tool_backed = 0 AND (d.expires_at IS NULL OR (strftime('%Y-%m-%dT%H:%M:%fZ', d.expires_at) = d.expires_at AND d.expires_at > strftime('%Y-%m-%dT%H:%M:%fZ', 'now')))",
                params![reference.exchange_id, reference.chat_id, reference.revision],
                |row| Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?, row.get::<_, String>(2)?)),
            ).optional().map_err(db_error)?;
            let Some((created_at, tool_backed, payload)) = row else {
                return Err(io::Error::new(
                    io::ErrorKind::NotFound,
                    "Selected other-chat turn is no longer eligible; refresh the selection",
                ));
            };
            let turn = parse_exchange(
                reference.exchange_id,
                created_at.clone(),
                tool_backed,
                &payload,
            )?;
            evidence.push(RecallEvidence {
                id: turn.id,
                revision: 1,
                created_at,
                request: format!(
                    "Selected other-chat turn {}. User excerpt: {} Assistant excerpt: {}",
                    reference.chat_id,
                    bounded_excerpt(&turn.request),
                    bounded_excerpt(&turn.answer),
                ),
                tool_backed: false,
                source: "explicit_other_chat_turn",
                source_id: None,
                source_revision: None,
                sources: Vec::new(),
                kind: "exchange",
                uncertainty: "unverified",
                scope: "one_request".into(),
                source_reference: None,
                screen_roots: Vec::new(),
            });
        }
        Ok(evidence)
    }

    /// Return the selected chat's saved-memory choice from the same SQLite
    /// authority that owns its exchange membership.
    pub(crate) fn active_chat_policy(&self) -> io::Result<(String, bool)> {
        self.connection
            .query_row(
                "SELECT c.id, c.use_saved_memory FROM chat_state s JOIN chats c ON c.id = s.active_chat_id WHERE s.id = 1",
                [],
                |row| Ok((row.get(0)?, row.get::<_, i64>(1)? != 0)),
            )
            .map_err(db_error)
    }

    /// Change the active chat's memory choice and invalidate snapshots made
    /// under the older policy. The owner-facing IPC is added with controls.
    pub(crate) fn set_active_saved_memory(
        &mut self,
        expected_chat_epoch: i64,
        enabled: bool,
    ) -> io::Result<i64> {
        self.ensure_private()?;
        let next_authority = self
            .authority_epoch
            .checked_add(1)
            .ok_or_else(|| io::Error::other("Context epoch exhausted"))?;
        let transaction = self.connection.transaction().map_err(db_error)?;
        let (id, epoch): (String, i64) = transaction
            .query_row(
                "SELECT active_chat_id, epoch FROM chat_state WHERE id = 1",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .map_err(db_error)?;
        if epoch != expected_chat_epoch {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "Chat selection changed; refresh and retry",
            ));
        }
        transaction
            .execute(
                "UPDATE chats SET use_saved_memory = ?1 WHERE id = ?2",
                params![i64::from(enabled), id],
            )
            .map_err(db_error)?;
        let next_epoch = epoch
            .checked_add(1)
            .ok_or_else(|| io::Error::other("Chat epoch exhausted"))?;
        transaction
            .execute(
                "UPDATE chat_state SET epoch = ?1 WHERE id = 1",
                [next_epoch],
            )
            .map_err(db_error)?;
        transaction.commit().map_err(db_error)?;
        self.authority_epoch = next_authority;
        Ok(next_epoch)
    }

    /// Direct exchange provenance for a queued maintenance source. Corrections
    /// and observations are brain scoped and have no transcript membership.
    pub(crate) fn source_chat_id(&self, exchange_id: i64) -> io::Result<Option<String>> {
        self.connection
            .query_row(
                "SELECT chat_id FROM chat_exchanges WHERE exchange_id = ?1",
                [exchange_id],
                |row| row.get(0),
            )
            .optional()
            .map_err(db_error)
    }

    /// Recover the exact committed pair for a request whose reply may have
    /// been lost after SQLite committed. The caller verifies both chat and
    /// request before replaying; a key never authorizes a new operation.
    pub(crate) fn committed_turn(
        &self,
        key: &str,
    ) -> io::Result<Option<(String, ExchangeDocument)>> {
        if !valid_turn_key(key) {
            return Err(input("Invalid turn key"));
        }
        self.connection.query_row(
            "SELECT m.chat_id, d.id, d.created_at, d.tool_backed, d.payload FROM chat_exchanges m JOIN documents d ON d.id = m.exchange_id WHERE m.turn_key = ?1",
            [key],
            |row| Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?, row.get::<_, String>(2)?, row.get::<_, i64>(3)?, row.get::<_, String>(4)?)),
        ).optional().map_err(db_error)?
        .map(|(chat_id, id, created_at, tool_backed, payload)| {
            Ok((chat_id, parse_exchange(id, created_at, tool_backed, &payload)?))
        }).transpose()
    }

    /// Return the selected chat and its database epoch. The router will add
    /// its brain identity before a client can use this as a request lease.
    pub(crate) fn active_chat(&self) -> io::Result<(ChatInfo, i64)> {
        self.connection
            .query_row(
                "SELECT c.id, c.title, c.created_at, c.updated_at, c.archived, c.use_saved_memory, CASE WHEN l.gap_count > 0 THEN 'incomplete' ELSE c.completeness END, s.epoch FROM chat_state s JOIN chats c ON c.id = s.active_chat_id JOIN chat_lifecycle l ON l.chat_id = c.id WHERE s.id = 1",
                [],
                |row| Ok((chat_row(row)?, row.get(7)?)),
            )
            .map_err(db_error)
    }

    /// Bound owner-facing metadata reads even if a store is malformed.
    pub(crate) fn list_chats(&self) -> io::Result<Vec<ChatInfo>> {
        let mut statement = self.connection.prepare(
            "SELECT c.id, c.title, c.created_at, c.updated_at, c.archived, c.use_saved_memory, CASE WHEN l.gap_count > 0 THEN 'incomplete' ELSE c.completeness END FROM chats c JOIN chat_lifecycle l ON l.chat_id = c.id ORDER BY c.archived, c.updated_at DESC, c.id LIMIT 65",
        ).map_err(db_error)?;
        let chats = statement
            .query_map([], chat_row)
            .map_err(db_error)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(db_error)?;
        if chats.len() as i64 > MAX_CHATS {
            return Err(invalid("Chat count exceeds the limit"));
        }
        Ok(chats)
    }

    /// A cursor pages the bounded chat list in its visible order. Search
    /// matches titles or eligible transcript text only within this engine.
    pub(crate) fn chat_page(
        &self,
        after_id: Option<&str>,
        query: Option<&str>,
    ) -> io::Result<(Vec<ChatInfo>, Option<String>)> {
        let query = query.unwrap_or("").trim();
        if query.len() > 128 {
            return Err(input("Chat search is limited to 128 bytes"));
        }
        let mut matches = Vec::new();
        for chat in self.list_chats()? {
            let title_match = chat.title.to_lowercase().contains(&query.to_lowercase());
            let transcript_match = if query.is_empty() || title_match {
                false
            } else {
                self.connection
                    .query_row(
                        "SELECT EXISTS(SELECT 1 FROM chat_exchanges m JOIN documents d ON d.id = m.exchange_id WHERE m.chat_id = ?1 AND d.kind = 'exchange' AND d.scope = 'normal' AND d.source = 'user_turn' AND d.revision = 1 AND d.lifecycle = 'active' AND d.tool_backed = 0 AND (d.expires_at IS NULL OR d.expires_at > strftime('%Y-%m-%dT%H:%M:%fZ', 'now')) AND (instr(lower(json_extract(d.payload, '$.request')), lower(?2)) > 0 OR instr(lower(json_extract(d.payload, '$.answer')), lower(?2)) > 0))",
                        params![chat.id, query],
                        |row| row.get::<_, i64>(0),
                    )
                    .map_err(db_error)? != 0
            };
            if query.is_empty() || title_match || transcript_match {
                matches.push(chat);
            }
        }
        let start = match after_id {
            None => 0,
            Some(id) => {
                matches
                    .iter()
                    .position(|chat| chat.id == id)
                    .ok_or_else(|| input("Chat page cursor is stale; refresh the list"))?
                    + 1
            }
        };
        let end = (start + 4).min(matches.len());
        let next = (end < matches.len()).then(|| matches[end - 1].id.clone());
        Ok((matches[start..end].to_vec(), next))
    }

    /// Display previews and exact reference IDs for completed turns. The
    /// caller can select a non-tool row for one request; Ask rechecks it.
    pub(crate) fn chat_turn_page(
        &self,
        chat_id: &str,
        before_id: Option<i64>,
    ) -> io::Result<(Vec<crate::protocol::ChatTurnSummary>, Option<i64>)> {
        if self.inspect_chat(chat_id)?.is_none() {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                "Chat is not in this brain",
            ));
        }
        let before = before_id.unwrap_or(i64::MAX);
        if before <= 0 {
            return Err(input("Invalid turn page cursor"));
        }
        let mut statement = self.connection.prepare(
            "SELECT d.id, d.created_at, d.tool_backed, d.payload, m.turn_key FROM chat_exchanges m JOIN documents d ON d.id = m.exchange_id WHERE m.chat_id = ?1 AND d.id < ?2 AND d.kind = 'exchange' AND d.scope = 'normal' AND d.source = 'user_turn' AND d.revision = 1 AND d.lifecycle = 'active' AND (d.expires_at IS NULL OR d.expires_at > strftime('%Y-%m-%dT%H:%M:%fZ', 'now')) ORDER BY d.id DESC LIMIT 5",
        ).map_err(db_error)?;
        let rows = statement
            .query_map(params![chat_id, before], |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, i64>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, Option<String>>(4)?,
                ))
            })
            .map_err(db_error)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(db_error)?;
        let next = (rows.len() > 4).then(|| rows[3].0);
        let mut entries = Vec::new();
        for (id, created_at, tool_backed, payload, turn_key) in rows.into_iter().take(4) {
            let turn = parse_exchange(id, created_at.clone(), tool_backed, &payload)?;
            entries.push(crate::protocol::ChatTurnSummary {
                chat_id: chat_id.to_owned(),
                exchange_id: id,
                revision: 1,
                turn_key,
                created_at,
                user_preview: turn_preview(&turn.request),
                answer_preview: turn_preview(&turn.answer),
                tool_backed: tool_backed != 0,
            });
        }
        Ok((entries, next))
    }

    /// Read one complete eligible turn from this brain. IPC sends it in small
    /// chunks so long answers never exceed the owner socket's frame limit.
    pub(crate) fn chat_turn_text(
        &self,
        chat_id: &str,
        exchange_id: i64,
        revision: i64,
    ) -> io::Result<(String, String)> {
        if exchange_id <= 0
            || revision != 1
            || self.active_chat()?.0.id != chat_id
            || self.inspect_chat(chat_id)?.is_none()
        {
            return Err(input("Transcript turn is unavailable"));
        }
        let row = self.connection.query_row(
            "SELECT d.created_at, d.tool_backed, d.payload FROM chat_exchanges m JOIN documents d ON d.id = m.exchange_id WHERE m.chat_id = ?1 AND d.id = ?2 AND d.kind = 'exchange' AND d.scope = 'normal' AND d.source = 'user_turn' AND d.revision = ?3 AND d.lifecycle = 'active' AND (d.expires_at IS NULL OR d.expires_at > strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))",
            params![chat_id, exchange_id, revision],
            |row| Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?, row.get::<_, String>(2)?)),
        ).optional().map_err(db_error)?.ok_or_else(|| input("Transcript turn is unavailable"))?;
        let turn = parse_exchange(exchange_id, row.0, row.1, &row.2)?;
        Ok((turn.request, turn.answer))
    }

    /// Rename only the selected chat. Incrementing the chat epoch makes an
    /// older owner control and an already assembled prompt visibly stale.
    pub(crate) fn rename_active_chat(
        &mut self,
        chat_id: &str,
        expected_epoch: i64,
        title: &str,
    ) -> io::Result<()> {
        validate_title(title)?;
        self.ensure_private()?;
        let next_authority = self
            .authority_epoch
            .checked_add(1)
            .ok_or_else(|| io::Error::other("Context epoch exhausted"))?;
        let transaction = self.connection.transaction().map_err(db_error)?;
        let (active, epoch): (String, i64) = transaction
            .query_row(
                "SELECT active_chat_id, epoch FROM chat_state WHERE id = 1",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .map_err(db_error)?;
        if active != chat_id || epoch != expected_epoch {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "Chat selection changed; refresh and retry",
            ));
        }
        let next_epoch = epoch
            .checked_add(1)
            .ok_or_else(|| io::Error::other("Chat epoch exhausted"))?;
        transaction.execute(
            "UPDATE chats SET title = ?1, updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now') WHERE id = ?2",
            params![title, chat_id],
        ).map_err(db_error)?;
        transaction
            .execute(
                "UPDATE chat_state SET epoch = ?1 WHERE id = 1",
                [next_epoch],
            )
            .map_err(db_error)?;
        transaction.commit().map_err(db_error)?;
        self.authority_epoch = next_authority;
        Ok(())
    }

    /// Create metadata only; selection and turn admission remain separate
    /// owner operations, so a new chat never redirects an admitted request.
    pub(crate) fn create_chat(&mut self, title: &str) -> io::Result<ChatInfo> {
        validate_title(title)?;
        self.ensure_private()?;
        let transaction = self.connection.transaction().map_err(db_error)?;
        let count: i64 = transaction
            .query_row("SELECT count(*) FROM chats", [], |row| row.get(0))
            .map_err(db_error)?;
        if count >= MAX_CHATS {
            return Err(input("Chat limit reached"));
        }
        let id: String = transaction
            .query_row("SELECT lower(hex(randomblob(16)))", [], |row| row.get(0))
            .map_err(db_error)?;
        transaction
            .execute(
                "INSERT INTO chats(id, title, completeness) VALUES (?1, ?2, 'complete')",
                params![id, title],
            )
            .map_err(db_error)?;
        transaction
            .execute("INSERT INTO chat_lifecycle(chat_id) VALUES (?1)", [&id])
            .map_err(db_error)?;
        let info = transaction.query_row(
            "SELECT c.id, c.title, c.created_at, c.updated_at, c.archived, c.use_saved_memory, CASE WHEN l.gap_count > 0 THEN 'incomplete' ELSE c.completeness END FROM chats c JOIN chat_lifecycle l ON l.chat_id = c.id WHERE c.id = ?1",
            [&id],
            chat_row,
        ).map_err(db_error)?;
        transaction.commit().map_err(db_error)?;
        Ok(info)
    }

    pub(crate) fn inspect_chat(&self, id: &str) -> io::Result<Option<ChatInfo>> {
        self.connection.query_row(
            "SELECT c.id, c.title, c.created_at, c.updated_at, c.archived, c.use_saved_memory, CASE WHEN l.gap_count > 0 THEN 'incomplete' ELSE c.completeness END FROM chats c JOIN chat_lifecycle l ON l.chat_id = c.id WHERE c.id = ?1",
            [id],
            chat_row,
        ).optional().map_err(db_error)
    }

    /// Change only this brain's active chat. The router holds admission closed
    /// while this short transaction runs; the expected epoch rejects stale UI
    /// commands and invalidates older prompt snapshots after commit.
    pub(crate) fn select_chat(&mut self, id: &str, expected_epoch: i64) -> io::Result<i64> {
        self.ensure_private()?;
        let next_authority_epoch = self
            .authority_epoch
            .checked_add(1)
            .ok_or_else(|| io::Error::other("Context epoch exhausted"))?;
        let transaction = self.connection.transaction().map_err(db_error)?;
        let (current_id, current_epoch): (String, i64) = transaction
            .query_row(
                "SELECT active_chat_id, epoch FROM chat_state WHERE id = 1",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .map_err(db_error)?;
        if current_epoch != expected_epoch {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "Chat selection changed; refresh and retry",
            ));
        }
        if current_id == id {
            return Ok(current_epoch);
        }
        let exists: bool = transaction
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM chats WHERE id = ?1)",
                [id],
                |row| row.get(0),
            )
            .map_err(db_error)?;
        if !exists {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                "Chat is not in this brain",
            ));
        }
        let next_epoch = current_epoch
            .checked_add(1)
            .ok_or_else(|| io::Error::other("Chat epoch exhausted"))?;
        transaction
            .execute(
                "UPDATE chat_state SET active_chat_id = ?1, epoch = ?2 WHERE id = 1",
                params![id, next_epoch],
            )
            .map_err(db_error)?;
        transaction.commit().map_err(db_error)?;
        self.authority_epoch = next_authority_epoch;
        Ok(next_epoch)
    }
}

fn bounded_excerpt(text: &str) -> String {
    let mut chars = text.chars();
    let excerpt: String = chars.by_ref().take(512).collect();
    let excerpt = excerpt.replace(['\r', '\n'], " ");
    if chars.next().is_some() {
        format!("{excerpt}… [truncated]")
    } else {
        excerpt
    }
}

fn turn_preview(text: &str) -> String {
    let mut chars = text.chars();
    let excerpt: String = chars.by_ref().take(160).collect();
    let excerpt = excerpt.replace(['\r', '\n'], " ");
    if chars.next().is_some() {
        format!("{excerpt}…")
    } else {
        excerpt
    }
}

pub(crate) fn valid_turn_key(key: &str) -> bool {
    key.len() == 32
        && key
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

fn chat_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<ChatInfo> {
    Ok(ChatInfo {
        id: row.get(0)?,
        title: row.get(1)?,
        created_at: row.get(2)?,
        updated_at: row.get(3)?,
        archived: row.get::<_, i64>(4)? != 0,
        use_saved_memory: row.get::<_, i64>(5)? != 0,
        completeness: row.get(6)?,
    })
}

fn validate_title(title: &str) -> io::Result<()> {
    if title.trim().is_empty()
        || title.len() > MAX_TITLE_BYTES
        || title.chars().any(char::is_control)
    {
        return Err(input("Chat title must be 1-256 nonblank bytes"));
    }
    Ok(())
}

/// Called only inside schema creation or migration transactions. Existing
/// eligible exchanges are assigned once in ID order; absent old turns are not
/// invented. Their prior pruning cannot be proven, so the label stays honest.
pub(super) fn initialize_chat(connection: &Connection, migrated: bool) -> io::Result<()> {
    connection.execute_batch(CHAT_SCHEMA).map_err(db_error)?;
    let surviving_exchanges: i64 = connection.query_row(
        "SELECT count(*) FROM documents WHERE kind = 'exchange' AND scope = 'normal' AND source = 'user_turn' AND lifecycle IN ('active', 'superseded')",
        [], |row| row.get(0),
    ).map_err(db_error)?;
    let has_earlier_history = migrated && surviving_exchanges > 0;
    let id: String = connection
        .query_row("SELECT lower(hex(randomblob(16)))", [], |row| row.get(0))
        .map_err(db_error)?;
    let title = if has_earlier_history {
        "Earlier conversation"
    } else {
        "New chat"
    };
    let completeness = if has_earlier_history {
        "legacy_unknown"
    } else {
        "complete"
    };
    connection
        .execute(
            "INSERT INTO chats(id, title, completeness) VALUES (?1, ?2, ?3)",
            params![id, title, completeness],
        )
        .map_err(db_error)?;
    connection
        .execute(
            "INSERT INTO chat_state(id, active_chat_id, epoch) VALUES (1, ?1, 1)",
            [&id],
        )
        .map_err(db_error)?;
    if has_earlier_history {
        connection.execute(
            "INSERT INTO chat_exchanges(exchange_id, chat_id) SELECT id, ?1 FROM documents WHERE kind = 'exchange' AND scope = 'normal' AND source = 'user_turn' AND lifecycle IN ('active', 'superseded') ORDER BY id",
            [&id],
        ).map_err(db_error)?;
    }
    Ok(())
}

/// Validate every membership against the document kind and one-chat rule.
/// SQLite's foreign-key check covers missing parents; the equality check also
/// catches eligible exchanges silently left outside every transcript.
pub(super) fn validate_chats(connection: &Connection) -> io::Result<()> {
    let version = super::database_version(connection)?;
    if !matches!(
        version,
        TURN_KEY_PREVIOUS_VERSION | LIFECYCLE_PREVIOUS_VERSION | VERSION
    ) {
        return Err(invalid("Chat schema version mismatch"));
    }
    let count: i64 = connection
        .query_row("SELECT count(*) FROM chats", [], |row| row.get(0))
        .map_err(db_error)?;
    if !(1..=MAX_CHATS).contains(&count) {
        return Err(invalid("Invalid chat count"));
    }
    let state_count: i64 = connection.query_row(
        "SELECT count(*) FROM chat_state s JOIN chats c ON c.id = s.active_chat_id WHERE s.id = 1 AND s.epoch > 0",
        [], |row| row.get(0),
    ).map_err(db_error)?;
    let all_states: i64 = connection
        .query_row("SELECT count(*) FROM chat_state", [], |row| row.get(0))
        .map_err(db_error)?;
    if state_count != 1 || all_states != 1 {
        return Err(invalid("Invalid active chat state"));
    }
    let invalid_memberships: i64 = connection.query_row(
        "SELECT count(*) FROM chat_exchanges m LEFT JOIN documents d ON d.id = m.exchange_id LEFT JOIN chats c ON c.id = m.chat_id WHERE d.id IS NULL OR c.id IS NULL OR d.kind != 'exchange' OR d.scope != 'normal' OR d.source != 'user_turn' OR d.lifecycle NOT IN ('active', 'superseded')",
        [], |row| row.get(0),
    ).map_err(db_error)?;
    let missing: i64 = connection.query_row(
        "SELECT count(*) FROM documents d LEFT JOIN chat_exchanges m ON m.exchange_id = d.id WHERE d.kind = 'exchange' AND d.scope = 'normal' AND d.source = 'user_turn' AND d.lifecycle IN ('active', 'superseded') AND m.exchange_id IS NULL",
        [], |row| row.get(0),
    ).map_err(db_error)?;
    if invalid_memberships != 0 || missing != 0 {
        return Err(invalid("Invalid exchange-chat membership"));
    }
    if version >= LIFECYCLE_PREVIOUS_VERSION {
        let bad_keys: i64 = connection.query_row(
            "SELECT count(*) FROM chat_exchanges WHERE turn_key IS NOT NULL AND (length(turn_key) != 32 OR turn_key GLOB '*[^0-9a-f]*')",
            [], |row| row.get(0),
        ).map_err(db_error)?;
        if bad_keys != 0 {
            return Err(invalid("Invalid committed turn key"));
        }
    }
    if version == VERSION {
        let missing_lifecycle: i64 = connection.query_row(
            "SELECT count(*) FROM chats c LEFT JOIN chat_lifecycle l ON l.chat_id = c.id WHERE l.chat_id IS NULL",
            [], |row| row.get(0),
        ).map_err(db_error)?;
        let lifecycle_count: i64 = connection
            .query_row("SELECT count(*) FROM chat_lifecycle", [], |row| row.get(0))
            .map_err(db_error)?;
        if missing_lifecycle != 0 || lifecycle_count != count {
            return Err(invalid("Invalid chat lifecycle metadata"));
        }
    }
    let broken_fk: i64 = connection
        .query_row("SELECT count(*) FROM pragma_foreign_key_check", [], |row| {
            row.get(0)
        })
        .map_err(db_error)?;
    if broken_fk != 0 {
        return Err(invalid("Invalid chat foreign key"));
    }
    Ok(())
}
