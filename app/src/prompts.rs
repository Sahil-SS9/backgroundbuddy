//! The words sent to the language model, and tidying of what comes back.
//!
//! All three prompts ask for plain text only. The reply cleaning here is deliberately
//! conservative: it only removes wrappers a model is likely to add around the answer.

pub const CLEANUP_SYSTEM: &str = "You tidy up text a person just dictated into their computer. \
Fix punctuation, capitalisation, filler words and false starts, and keep the speaker's meaning \
and wording as close as possible. Do not add anything they did not say, do not answer questions \
they dictated, and do not add commentary. Return only the finished text.";

pub const REWRITE_SYSTEM: &str = "You rewrite the selected text the user gives you. Follow the \
instruction exactly and keep everything else the same. Return only the rewritten text, with no \
quotes, preamble or explanation.";

pub const ASK_SYSTEM: &str = "A person on their computer marks part of their screen and asks a \
question about it. Answer in a few short sentences, plainly and specifically about the marked \
area. If the picture is too unclear to tell, say so. Do not use tools.";

/// The user message for a rewrite request.
pub fn rewrite_prompt(selection: &str, instruction: &str) -> String {
    format!("Instruction: {instruction}\n\nSelected text:\n{selection}")
}

/// Removes common model wrappers: surrounding whitespace, matching quotes, code fences
/// and a leading label such as "Rewritten text:".
pub fn tidy_reply(reply: &str) -> String {
    let mut text = reply.trim();

    if let Some(inner) = text.strip_prefix("```") {
        // drop the fence line, then the closing fence
        let after = inner
            .split_once('\n')
            .map(|(_, rest)| rest)
            .unwrap_or(inner);
        if let Some(stripped) = after.trim_end().strip_suffix("```") {
            text = stripped.trim();
        }
    }

    for (open, close) in [('"', '"'), ('\u{201c}', '\u{201d}'), ('\'', '\'')] {
        if let Some(inner) = text.strip_prefix(open).and_then(|t| t.strip_suffix(close))
            && !inner.contains(open)
        {
            text = inner.trim();
        }
    }

    for label in ["Rewritten text:", "Cleaned text:", "Text:", "Answer:"] {
        if let Some(rest) = text.strip_prefix(label) {
            text = rest.trim();
        }
    }

    text.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rewrite_prompt_carries_both_parts() {
        let p = rewrite_prompt("teh cat sat", "fix spelling");
        assert!(p.contains("Instruction: fix spelling"));
        assert!(p.contains("Selected text:\nteh cat sat"));
    }

    #[test]
    fn tidy_reply_trims_and_unquotes() {
        assert_eq!(tidy_reply("  Hello there.  "), "Hello there.");
        assert_eq!(tidy_reply("\"Hello there.\""), "Hello there.");
        assert_eq!(tidy_reply("\u{201c}Hello there.\u{201d}"), "Hello there.");
        assert_eq!(tidy_reply("```\nHello there.\n```"), "Hello there.");
        assert_eq!(tidy_reply("```text\nHello there.\n```"), "Hello there.");
        assert_eq!(tidy_reply("Cleaned text: Hello there."), "Hello there.");
    }

    #[test]
    fn tidy_reply_leaves_real_quotes_alone() {
        assert_eq!(
            tidy_reply("He said \"hi\" and left."),
            "He said \"hi\" and left."
        );
        assert_eq!(
            tidy_reply("\"He said \"hi\" and left.\""),
            "\"He said \"hi\" and left.\""
        );
    }
}
