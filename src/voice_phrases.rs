//! Conservative spoken subset of classified answer text; the canonical text stays separate.

#[derive(Default)]
pub(crate) struct Phrases {
    seen: String,
    pending: String,
    emitted: usize,
    disabled: bool,
}

fn speakable(text: &str) -> bool {
    let text = text.trim();
    !text.is_empty()
        && text.len() <= 2_000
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

impl Phrases {
    pub(crate) fn push(&mut self, delta: &str) -> Vec<String> {
        if self.disabled {
            return Vec::new();
        }
        if self.seen.len() + delta.len() > 6_000 {
            self.disabled = true;
            return Vec::new();
        }
        self.seen.push_str(delta);
        self.pending.push_str(delta);
        let mut ready = Vec::new();
        loop {
            let boundary = self.pending.char_indices().find_map(|(index, ch)| {
                if !matches!(ch, '.' | '!' | '?') {
                    return None;
                }
                let after = index + ch.len_utf8();
                self.pending[after..]
                    .chars()
                    .next()
                    .filter(|next| next.is_whitespace())
                    .map(|_| after)
            });
            let Some(boundary) = boundary else { break };
            let phrase = self.pending[..boundary].trim();
            if !speakable(phrase) || phrase.len() > 500 {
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

    pub(crate) fn finish(&self, answer: &str) -> Option<String> {
        if self.disabled {
            return None;
        }
        let tail = if self.seen == answer {
            self.pending.trim()
        } else if self.emitted == 0 {
            answer.trim()
        } else {
            return None;
        };
        speakable(tail).then(|| tail.to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::Phrases;

    #[test]
    fn complete_phrases_are_sequential_and_final_tail_is_not_replayed() {
        let mut phrases = Phrases::default();
        assert!(phrases.push("The cat is").is_empty());
        assert!(phrases.push(" here.").is_empty());
        assert_eq!(phrases.push(" It purrs."), vec!["The cat is here."]);
        assert_eq!(
            phrases.finish("The cat is here. It purrs."),
            Some("It purrs.".into())
        );
    }

    #[test]
    fn structured_or_diagnostic_text_is_not_spoken() {
        let mut phrases = Phrases::default();
        assert!(phrases.push("```rust\nlet x = 1;\n```").is_empty());
        assert_eq!(phrases.finish("```rust\nlet x = 1;\n```"), None);
        assert_eq!(
            Phrases::default().finish("Verified actions: opened website"),
            None
        );
        let mut list = Phrases::default();
        assert!(list.push("Here are facts:\n\n1. Cats purr. ").is_empty());
        assert_eq!(list.finish("Here are facts:\n\n1. Cats purr. "), None);
        assert_eq!(Phrases::default().finish("**Bold:** Cats purr."), None);
        let mut long = Phrases::default();
        assert!(long.push(&"x".repeat(6_001)).is_empty());
        assert_eq!(long.finish("x"), None);
    }
}
