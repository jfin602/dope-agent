//! Presentation of model answers in the desktop window. The raw answer stays
//! unchanged for memory, speech, and IPC; only this visible copy is styled.

use super::AnswerBlock;
use slint::{ModelRc, StyledText, VecModel};
use std::sync::{
    Arc, Condvar, Mutex,
    atomic::{AtomicBool, AtomicU64, Ordering},
};

// Answer speech uses IDs outside normal turn IDs so a replay cannot inherit
// the cancellation or phrase order of an earlier playback.
static NEXT_SPEAKER_ID: AtomicU64 = AtomicU64::new(1 << 63);

/// The current answer shared by the stream and the optional, user-started
/// speech worker. Only complete visible chunks are published here.
pub(super) struct AnswerSpeech {
    state: Mutex<SpeechState>,
    changed: Condvar,
}

#[derive(Default)]
struct SpeechState {
    text: String,
    complete: bool,
    invalidated: bool,
    session: u64,
    speech_id: Option<u64>,
    cancelled: Option<Arc<AtomicBool>>,
}

fn end_playback(state: &mut SpeechState) -> Option<u64> {
    state.session = state.session.wrapping_add(1);
    if let Some(cancelled) = state.cancelled.take() {
        cancelled.store(true, Ordering::Release);
    }
    state.speech_id.take()
}

impl AnswerSpeech {
    pub(super) fn new() -> Self {
        Self {
            state: Mutex::new(SpeechState::default()),
            changed: Condvar::new(),
        }
    }

    pub(super) fn publish(&self, text: &str, complete: bool) {
        let mut state = self.state.lock().unwrap();
        if !text.starts_with(&state.text) {
            state.invalidated = true;
            end_playback(&mut state);
            self.changed.notify_all();
            return;
        }
        state.text.clear();
        state.text.push_str(text);
        state.complete = complete;
        self.changed.notify_all();
    }

    pub(super) fn start_playback(&self) -> Option<(u64, u64, Arc<AtomicBool>)> {
        let mut state = self.state.lock().unwrap();
        if state.invalidated {
            return None;
        }
        end_playback(&mut state);
        let speech_id = NEXT_SPEAKER_ID.fetch_add(1, Ordering::Relaxed);
        let cancelled = Arc::new(AtomicBool::new(false));
        state.speech_id = Some(speech_id);
        state.cancelled = Some(cancelled.clone());
        self.changed.notify_all();
        Some((state.session, speech_id, cancelled))
    }

    pub(super) fn stop_playback(&self) -> Option<u64> {
        let mut state = self.state.lock().unwrap();
        let speech_id = end_playback(&mut state);
        self.changed.notify_all();
        speech_id
    }

    pub(super) fn invalidate(&self) {
        let mut state = self.state.lock().unwrap();
        state.invalidated = true;
        end_playback(&mut state);
        self.changed.notify_all();
    }

    pub(super) fn is_invalidated(&self) -> bool {
        self.state.lock().unwrap().invalidated
    }

    pub(super) fn finish_playback(&self, session: u64) -> bool {
        let mut state = self.state.lock().unwrap();
        if state.session != session {
            return false;
        }
        state.cancelled.take();
        state.speech_id.take();
        true
    }

    /// Wait for text beyond the worker's offset. Completion releases a short
    /// final fragment that did not end with punctuation.
    pub(super) fn next(&self, session: u64, offset: &mut usize) -> Option<String> {
        let mut state = self.state.lock().unwrap();
        while !state.invalidated
            && state.session == session
            && state.text.len() == *offset
            && !state.complete
        {
            state = self.changed.wait(state).unwrap();
        }
        if state.invalidated || state.session != session || state.text.len() == *offset {
            return None;
        }
        let next = state.text[*offset..].to_owned();
        *offset = state.text.len();
        Some(next)
    }
}

pub(super) fn sentence_count(text: &str) -> usize {
    text.char_indices()
        .filter(|(index, character)| {
            matches!(character, '.' | '?' | '!')
                && text[index + character.len_utf8()..]
                    .chars()
                    .next()
                    .is_none_or(char::is_whitespace)
        })
        .count()
}

/// Strip common visible Markdown marks before sending short phrases to the
/// existing local speech worker. This is presentation only; the answer and
/// stored context keep their original Markdown.
pub(super) fn speech_chunks(text: &str) -> Vec<String> {
    let mut plain = String::new();
    for line in text.lines() {
        let line = line.trim().trim_start_matches('#').trim_start();
        let line = line
            .strip_prefix("- ")
            .or_else(|| line.strip_prefix("* "))
            .unwrap_or(line);
        if line.is_empty() || matches!(line, "---" | "***" | "___") {
            continue;
        }
        if !plain.is_empty() {
            plain.push(' ');
        }
        for character in line.chars() {
            if !matches!(character, '*' | '`' | '~') {
                plain.push(character);
            }
        }
    }
    let mut chunks = Vec::new();
    let mut current = String::new();
    for word in plain.split_whitespace() {
        if word.len() > 500 {
            continue;
        }
        if !current.is_empty() && current.len() + word.len() + 1 > 500 {
            chunks.push(std::mem::take(&mut current));
        }
        if !current.is_empty() {
            current.push(' ');
        }
        current.push_str(word);
    }
    if !current.is_empty() {
        chunks.push(current);
    }
    chunks
}

/// Split the visible answer into independently spaced paragraphs and code
/// panels. The model answer itself remains unchanged for memory and speech.
pub(super) fn render_answer(answer: &str) -> ModelRc<AnswerBlock> {
    ModelRc::new(VecModel::from(answer_blocks(answer)))
}

fn answer_blocks(answer: &str) -> Vec<AnswerBlock> {
    let mut blocks = Vec::new();
    let mut list = String::new();
    let mut code = String::new();
    let mut language = String::new();
    let mut fence = None;

    for line in answer.lines() {
        let trimmed = line.trim();
        if let Some(marker) = fence {
            if trimmed.len() >= 3 && trimmed.chars().all(|character| character == marker) {
                blocks.push(code_block(&code, &language));
                code.clear();
                language.clear();
                fence = None;
            } else {
                code.push_str(line);
                code.push('\n');
            }
            continue;
        }

        if let Some(marker) = trimmed.chars().next().filter(|ch| *ch == '`' || *ch == '~')
            && trimmed.chars().take_while(|ch| *ch == marker).count() >= 3
        {
            push_list(&mut blocks, &mut list);
            language = trimmed
                .trim_start_matches(marker)
                .split_whitespace()
                .next()
                .unwrap_or("Code")
                .chars()
                .take(24)
                .collect();
            fence = Some(marker);
            continue;
        }

        if trimmed.is_empty() || matches!(trimmed, "---" | "***" | "___") {
            push_list(&mut blocks, &mut list);
        } else if is_list_item(trimmed) {
            if !list.is_empty() {
                list.push('\n');
            }
            list.push_str(line);
        } else {
            push_list(&mut blocks, &mut list);
            blocks.push(text_block(line));
        }
    }

    push_list(&mut blocks, &mut list);
    if fence.is_some() {
        blocks.push(code_block(&code, &language));
    }
    blocks
}

fn push_list(blocks: &mut Vec<AnswerBlock>, list: &mut String) {
    if !list.is_empty() {
        blocks.push(text_block(list));
        list.clear();
    }
}

fn is_list_item(line: &str) -> bool {
    line.starts_with("- ")
        || line.starts_with("* ")
        || line.split_once(". ").is_some_and(|(number, _)| {
            !number.is_empty() && number.bytes().all(|byte| byte.is_ascii_digit())
        })
}

fn text_block(text: &str) -> AnswerBlock {
    let supported = pad_inline_code(&supported_markdown(text));
    AnswerBlock {
        is_code: false,
        text: StyledText::from_markdown(&supported)
            .unwrap_or_else(|_| StyledText::from_plain_text(text)),
        code: "".into(),
        language: "".into(),
    }
}

/// Add a small visual margin around inline code without changing the code
/// characters inside the backticks. Fenced code is handled separately.
fn pad_inline_code(text: &str) -> String {
    let mut padded = String::with_capacity(text.len());
    let mut remaining = text;
    while let Some(start) = remaining.find('`') {
        let prefix = &remaining[..start];
        let after_open = &remaining[start + 1..];
        if prefix.ends_with('\\') || after_open.starts_with('`') {
            padded.push_str(&remaining[..start + 1]);
            remaining = after_open;
            continue;
        }
        let Some(end) = after_open.find('`') else {
            break;
        };
        if end == 0 || after_open[..end].ends_with('\\') || after_open[end + 1..].starts_with('`') {
            padded.push_str(&remaining[..start + 1]);
            remaining = after_open;
            continue;
        }
        padded.push_str(prefix);
        padded.push('\u{2006}');
        padded.push('`');
        padded.push_str(&after_open[..end + 1]);
        padded.push('\u{2006}');
        remaining = &after_open[end + 1..];
    }
    padded.push_str(remaining);
    padded
}

fn code_block(code: &str, language: &str) -> AnswerBlock {
    AnswerBlock {
        is_code: true,
        text: StyledText::default(),
        code: code.into(),
        language: language.into(),
    }
}

fn supported_markdown(answer: &str) -> String {
    let mut supported = String::with_capacity(answer.len());
    for line in answer.lines() {
        let trimmed = line.trim_start();
        let hashes = trimmed.bytes().take_while(|byte| *byte == b'#').count();
        if (1..=6).contains(&hashes) && trimmed.as_bytes().get(hashes) == Some(&b' ') {
            let title = trimmed[hashes + 1..].trim();
            let title = title
                .strip_prefix("**")
                .and_then(|text| text.strip_suffix("**"))
                .unwrap_or(title);
            supported.push_str(&format!("**{title}**\n\n"));
        } else if matches!(trimmed, "---" | "***" | "___") {
            supported.push('\n');
        } else {
            supported.push_str(line);
            supported.push('\n');
        }
    }
    supported
}

/// Hold partial model tokens until a sentence or a complete Markdown line can
/// be shown. This keeps the visible stream from ending inside a word.
#[derive(Default)]
pub(super) struct AnswerChunks {
    pending: String,
}

impl AnswerChunks {
    pub(super) fn push(&mut self, delta: &str) -> Vec<String> {
        self.pending.push_str(delta);
        let mut ready = Vec::new();
        while let Some(end) = next_boundary(&self.pending) {
            ready.push(self.pending.drain(..end).collect());
        }
        ready
    }
}

fn next_boundary(text: &str) -> Option<usize> {
    for (offset, character) in text.char_indices() {
        let after = offset + character.len_utf8();
        if character == '\n' {
            let line = text[..offset]
                .rsplit('\n')
                .next()
                .unwrap_or("")
                .trim_start();
            if line.is_empty()
                || line.starts_with('#')
                || line.starts_with("- ")
                || line.starts_with("* ")
            {
                return Some(after);
            }
        }
        if !matches!(character, '.' | '?' | '!') {
            continue;
        }
        let rest = &text[after..];
        let whitespace = rest.bytes().take_while(u8::is_ascii_whitespace).count();
        if whitespace == 0 || whitespace == rest.len() {
            continue;
        }
        let word = text[..after].split_whitespace().next_back().unwrap_or("");
        if character == '.'
            && matches!(
                word.to_ascii_lowercase().as_str(),
                "e.g." | "i.e." | "mr." | "mrs." | "dr." | "vs." | "etc."
            )
        {
            continue;
        }
        return Some(after + whitespace);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chunks_wait_for_complete_sentences_and_markdown_lines() {
        let mut chunks = AnswerChunks::default();
        assert!(chunks.push("The ship uses README.").is_empty());
        assert_eq!(
            chunks.push("md for orientation. Next sen"),
            ["The ship uses README.md for orientation. "]
        );
        assert_eq!(
            chunks.push("tence starts here. More"),
            ["Next sentence starts here. "]
        );
        assert_eq!(
            chunks.push(" follows.\n### Status\n- Ready\n"),
            ["More follows.\n", "### Status\n", "- Ready\n"]
        );
    }

    #[test]
    fn markdown_renders_the_answer_shape_without_raw_headings() {
        let source = "### Core Technology\n* **Engine:** Godot 4.\n***\n";
        let supported = supported_markdown(source);
        assert_eq!(
            supported,
            "**Core Technology**\n\n* **Engine:** Godot 4.\n\n"
        );
        let blocks = answer_blocks(source);
        assert_eq!(blocks.len(), 2);
        assert_ne!(
            blocks[0].text,
            StyledText::from_plain_text("### Core Technology")
        );
    }

    #[test]
    fn paragraphs_lists_and_fenced_code_keep_their_shape() {
        let blocks = answer_blocks(
            "First paragraph.\nSecond paragraph with `x`.\n\n- One\n- Two\n```rust\nfn main() {\n    println!(\"hi\");\n}\n```\nAfter code.",
        );
        assert_eq!(blocks.len(), 5);
        assert!(!blocks[0].is_code);
        assert!(!blocks[1].is_code);
        assert!(!blocks[2].is_code);
        assert_eq!(blocks[3].language.as_str(), "rust");
        assert_eq!(
            blocks[3].code.as_str(),
            "fn main() {\n    println!(\"hi\");\n}\n"
        );
        assert!(!blocks[4].is_code);
    }

    #[test]
    fn inline_code_has_breathing_room_without_changing_its_text() {
        assert_eq!(
            pad_inline_code("Use `fuel` here."),
            "Use \u{2006}`fuel`\u{2006} here."
        );
        assert_eq!(
            pad_inline_code("An unmatched ` stays literal"),
            "An unmatched ` stays literal"
        );
    }

    #[test]
    fn speaker_waits_for_four_sentences_or_a_finished_short_answer() {
        assert_eq!(sentence_count("README.md One. Two. Three."), 3);
        assert_eq!(sentence_count("One. Two. Three. Four. "), 4);
        let answer = AnswerSpeech::new();
        answer.publish("One. Two. Three. Four. ", false);
        let (session, _, cancelled) = answer.start_playback().unwrap();
        let mut offset = 0;
        assert_eq!(
            answer.next(session, &mut offset).as_deref(),
            Some("One. Two. Three. Four. ")
        );
        answer.stop_playback();
        assert!(cancelled.load(Ordering::Acquire));
        assert!(!answer.finish_playback(session));
        let (replay, _, replay_cancelled) = answer.start_playback().unwrap();
        offset = 0;
        assert_eq!(
            answer.next(replay, &mut offset).as_deref(),
            Some("One. Two. Three. Four. ")
        );
        assert!(!replay_cancelled.load(Ordering::Acquire));
        answer.publish("One. Two. Three. Four. Last bit", true);
        assert_eq!(
            answer.next(replay, &mut offset).as_deref(),
            Some("Last bit")
        );
        assert!(answer.next(replay, &mut offset).is_none());
        assert_eq!(
            speech_chunks("### Heading\n- **Ready** now."),
            ["Heading Ready now."]
        );
    }
}
