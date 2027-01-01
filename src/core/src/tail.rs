//! The end of a long text, which says what went wrong.

/// The most that is kept of what a program printed, in bytes.
const MOST: usize = 4096;

/// The last 4 KiB of `text`, cut at a character.
pub(crate) fn tail(text: &str) -> &str {
    &text[text.ceil_char_boundary(text.len().saturating_sub(MOST))..]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_text_keeps_its_end_cut_at_a_character() {
        // The cut falls in the middle of an `é`, which is two bytes.
        let long = format!("{}!", "é".repeat(MOST));
        let end = tail(&long);

        assert_eq!(end.len(), MOST - 1);
        assert!(long.ends_with(end));
        assert_eq!(tail("short"), "short");
    }
}
