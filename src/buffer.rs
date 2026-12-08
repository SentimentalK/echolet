#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TranscriptBuffer {
    text: String,
    segment_start: bool,
}

impl TranscriptBuffer {
    pub fn new() -> Self {
        Self {
            text: String::new(),
            segment_start: true,
        }
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn char_count(&self) -> usize {
        self.text.trim().chars().count()
    }

    pub fn is_empty(&self) -> bool {
        self.text.trim().is_empty()
    }

    pub fn apply_diff(&mut self, backspaces: usize, suffix: &str) {
        let backspaces = if self.segment_start { 0 } else { backspaces };

        if self.segment_start
            && !self.text.trim().is_empty()
            && suffix
                .chars()
                .next()
                .is_some_and(|c| c.is_ascii_alphanumeric())
            && self.text.chars().next_back().is_some_and(|c| c.is_ascii_alphanumeric())
        {
            self.text.push(' ');
        }

        let len = self.text.chars().count();
        let remove = backspaces.min(len);
        if remove > 0 {
            self.text = self.text.chars().take(len - remove).collect();
        }
        self.text.push_str(suffix);

        if !suffix.is_empty() {
            self.segment_start = false;
        }
    }

    pub fn end_segment(&mut self) {
        self.segment_start = true;
    }

    pub fn peek(&self) -> Option<String> {
        let trimmed = self.text.trim();
        if trimmed.is_empty() {
            None
        } else {
            Some(trimmed.to_string())
        }
    }

    pub fn clear(&mut self) {
        self.text.clear();
        self.segment_start = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn segment_boundary_blocks_backspaces_and_separates_ascii_words() {
        let mut buffer = TranscriptBuffer::new();
        buffer.apply_diff(0, "hello");
        buffer.end_segment();
        buffer.apply_diff(5, "world");
        assert_eq!(buffer.text(), "hello world");
    }

    #[test]
    fn trims_and_clears() {
        let mut buffer = TranscriptBuffer::new();
        buffer.apply_diff(0, "  hi  ");
        assert_eq!(buffer.char_count(), 2);
        assert_eq!(buffer.peek().as_deref(), Some("hi"));
        buffer.clear();
        assert!(buffer.is_empty());
        assert_eq!(buffer.peek(), None);
    }
}
