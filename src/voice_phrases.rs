//! Speak classified answer text while keeping the canonical written answer separate.

#[derive(Default)]
pub(crate) struct Phrases {
    seen: String,
    pending: String,
    emitted: usize,
    disabled: bool,
}

const MAX_GROUP_BYTES: usize = 1_200;

fn speakable(text: &str) -> bool {
    let text = text.trim();
    !text.is_empty()
        && text.len() <= 500
        && !text.starts_with("Verified actions:")
        && !text.starts_with("Action outcomes:")
        && !text.starts_with("Agent request failed:")
        && !text.contains("<|")
        && !text.contains("```")
        && !text.contains("**")
        && !text.contains("__")
        && !text.lines().any(|line| {
            let line = line.trim_start();
            line.starts_with("# ")
                || line.starts_with("- ")
                || line.starts_with("* ")
                || line.split_once('.').is_some_and(|(number, _)| {
                    !number.is_empty()
                        && number.len() <= 2
                        && number.bytes().all(|byte| byte.is_ascii_digit())
                })
        })
        && !text
            .chars()
            .any(|ch| matches!(ch, '{' | '}' | '[' | ']' | '`'))
}

/// Render common prose formatting for speech, then split within Pocket's short phrase budget.
fn final_chunks(answer: &str) -> Vec<String> {
    if answer.trim().is_empty()
        || answer.trim_start().starts_with('[')
        || answer.starts_with("Verified actions:")
        || answer.starts_with("Action outcomes:")
        || answer.starts_with("Agent request failed:")
        || answer.contains("<|")
        || answer.contains("```")
        || answer.chars().any(|ch| matches!(ch, '{' | '}' | '`'))
    {
        return Vec::new();
    }
    let mut prose = String::new();
    for raw_line in answer.lines() {
        let line = raw_line.trim();
        let line = line
            .strip_prefix("# ")
            .or_else(|| line.strip_prefix("## "))
            .or_else(|| line.strip_prefix("### "))
            .unwrap_or(line);
        let line = line
            .strip_prefix("- ")
            .or_else(|| line.strip_prefix("* "))
            .unwrap_or(line);
        let line = line
            .split_once(". ")
            .filter(|(number, _)| {
                !number.is_empty()
                    && number.len() <= 2
                    && number.bytes().all(|byte| byte.is_ascii_digit())
            })
            .map_or(line, |(_, text)| text);
        let line = line.replace("**", "").replace("__", "");
        let line = line.trim();
        if !line.is_empty() {
            if !prose.is_empty() {
                prose.push(' ');
            }
            prose.push_str(line);
        }
    }
    let mut chunks = Vec::new();
    let mut chunk = String::new();
    for word in prose.split_whitespace() {
        if word.len() > 500 {
            return Vec::new();
        }
        if !chunk.is_empty() && chunk.len() + word.len() + 1 > 500 {
            chunks.push(std::mem::take(&mut chunk));
        }
        if !chunk.is_empty() {
            chunk.push(' ');
        }
        chunk.push_str(word);
    }
    if !chunk.is_empty() {
        chunks.push(chunk);
    }
    chunks
}

impl Phrases {
    pub(crate) fn push(&mut self, delta: &str) -> Vec<String> {
        if self.seen.len() + delta.len() > 32_768 {
            self.disabled = true;
            return Vec::new();
        }
        self.seen.push_str(delta);
        if self.disabled {
            return Vec::new();
        }
        self.pending.push_str(delta);
        let mut ready = Vec::new();
        loop {
            let boundaries: Vec<_> = self
                .pending
                .char_indices()
                .filter_map(|(index, ch)| {
                    if !matches!(ch, '.' | '!' | '?') {
                        return None;
                    }
                    let after = index + ch.len_utf8();
                    let next = self.pending[after..].chars().next();
                    // shortcut: chunk-end punctuation may split abbreviations; revisit if live replies mis-split.
                    (next.is_none_or(char::is_whitespace)
                        && !(ch == '.'
                            && next.is_none()
                            && self.pending[..index]
                                .chars()
                                .last()
                                .is_some_and(|c| c.is_ascii_digit())))
                    .then_some(after)
                })
                .collect();
            let Some(&first) = boundaries.first() else {
                break;
            };
            let boundary = if self.emitted == 0 {
                first
            } else if let Some(&second) = boundaries.get(1) {
                if second <= MAX_GROUP_BYTES {
                    second
                } else {
                    first
                }
            } else {
                break;
            };
            let phrase = self.pending[..boundary].trim();
            if !speakable(phrase) {
                self.disabled = true;
                return Vec::new();
            }
            ready.push(phrase.to_owned());
            self.pending.drain(..boundary);
            self.emitted += boundary;
        }
        if self.pending.len() > 2_000 {
            self.disabled = true;
        }
        ready
    }

    pub(crate) fn finish(&self, answer: &str) -> Vec<String> {
        // Resume after verified early speech; otherwise use the complete final
        // answer only when no provisional phrase has been spoken.
        let remaining = if self.seen == answer {
            &answer[self.emitted..]
        } else if self.emitted == 0 {
            answer
        } else {
            return Vec::new();
        };
        final_chunks(remaining)
    }
}

#[cfg(test)]
mod tests {
    use super::Phrases;

    #[test]
    fn complete_phrases_are_sequential_and_final_tail_is_not_replayed() {
        let mut phrases = Phrases::default();
        assert!(phrases.push("The cat is").is_empty());
        assert_eq!(phrases.push(" here."), vec!["The cat is here."]);
        assert!(phrases.push(" It purrs.").is_empty());
        assert_eq!(phrases.push(" It naps."), vec!["It purrs. It naps."]);
        assert_eq!(phrases.finish("The cat is here. It purrs. It naps."), None);
        assert!(phrases.push(" It wakes.").is_empty());
        assert_eq!(
            phrases.finish("The cat is here. It purrs."),
            vec!["It purrs."]
        );
    }

    #[test]
    fn split_decimal_is_not_spoken_as_a_sentence() {
        let mut phrases = Phrases::default();
        assert!(phrases.push("The value is 3.").is_empty());
        assert_eq!(phrases.push("14. Done."), vec!["The value is 3.14."]);
        assert_eq!(
            phrases.finish("The value is 3.14. Done."),
            Some("Done.".into())
        );
    }

    #[test]
    fn oversized_pair_falls_back_to_one_sentence() {
        let mut phrases = Phrases::default();
        assert_eq!(phrases.push("Start."), vec!["Start."]);
        let first = format!("{}.", "a".repeat(700));
        let second = format!(" {}.", "b".repeat(700));
        assert!(phrases.push(&first).is_empty());
        assert_eq!(phrases.push(&second), vec![first.clone()]);
        assert_eq!(
            phrases.finish(&format!("Start.{}{}", first, second)),
            Some(second.trim().into())
        );
    }

    #[test]
    fn longer_sentence_below_synthesis_limit_is_spoken() {
        let mut phrases = Phrases::default();
        let sentence = format!("{}.", "a".repeat(800));
        assert_eq!(phrases.push(&sentence), vec![sentence]);
    }

    #[test]
    fn two_sentences_above_old_group_limit_stay_together() {
        let mut phrases = Phrases::default();
        assert_eq!(phrases.push("Start."), vec!["Start."]);
        let first = format!("{}.", "a".repeat(350));
        let second = format!(" {}.", "b".repeat(350));
        assert!(phrases.push(&first).is_empty());
        assert_eq!(phrases.push(&second), vec![format!("{}{}", first, second)]);
    }

    #[test]
    fn structured_or_diagnostic_text_is_not_spoken() {
        let mut phrases = Phrases::default();
        assert!(phrases.push("```rust\nlet x = 1;\n```").is_empty());
        assert!(phrases.finish("```rust\nlet x = 1;\n```").is_empty());
        assert_eq!(
            Phrases::default().finish("Verified actions: opened website"),
            Vec::<String>::new()
        );
        assert!(Phrases::default().finish("[1, 2, 3]").is_empty());
        let mut list = Phrases::default();
        assert!(list.push("Here are facts:\n\n1. Cats purr. ").is_empty());
        assert_eq!(
            list.finish("Here are facts:\n\n1. Cats purr. "),
            vec!["Here are facts: Cats purr."]
        );
        assert_eq!(
            Phrases::default().finish("**Bold:** Cats purr."),
            vec!["Bold: Cats purr."]
        );
        let mut long = Phrases::default();
        assert!(long.push(&"x".repeat(6_001)).is_empty());
        assert_eq!(long.finish("x"), vec!["x"]);
    }

    #[test]
    fn formatted_final_answer_is_read_back_in_bounded_order() {
        let answer = format!(
            "## Summary\n- **First:** {}\n- Second: done.",
            "word ".repeat(150)
        );
        let chunks = Phrases::default().finish(&answer);
        assert!(chunks.len() > 1);
        assert!(chunks.iter().all(|chunk| chunk.len() <= 500));
        assert!(chunks.join(" ").starts_with("Summary First: word"));
        assert!(chunks.join(" ").ends_with("Second: done."));
    }

    #[test]
    fn final_formatting_after_an_early_phrase_does_not_repeat_it() {
        let mut phrases = Phrases::default();
        assert_eq!(phrases.push("First. "), vec!["First."]);
        assert!(phrases.push("**Second:** done.").is_empty());
        assert_eq!(
            phrases.finish("First. **Second:** done."),
            vec!["Second: done."]
        );
    }
}
