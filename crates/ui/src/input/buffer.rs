use std::ops::Range;
use unicode_segmentation::UnicodeSegmentation;

/// Offsets inside the editor are UTF-8 byte indices. Only the platform boundary uses UTF-16.
#[derive(Clone, Default)]
pub(super) struct Buffer {
    pub text: String,
    pub anchor: usize,
    pub caret: usize,
    pub marked: Option<Range<usize>>,
}

fn byte_at(text: &str, units: usize) -> usize {
    let mut consumed = 0;
    for (i, c) in text.char_indices() {
        if consumed >= units {
            return i;
        }
        consumed += c.len_utf16();
    }
    text.len()
}

impl Buffer {
    pub fn selection(&self) -> Range<usize> {
        self.anchor.min(self.caret)..self.anchor.max(self.caret)
    }

    pub fn units(&self, range: Range<usize>) -> Range<usize> {
        let start = self.text[..range.start].encode_utf16().count();
        start..start + self.text[range].encode_utf16().count()
    }

    pub fn bytes(&self, units: Range<usize>) -> Range<usize> {
        byte_at(&self.text, units.start)..byte_at(&self.text, units.end.max(units.start))
    }

    pub fn select(&mut self, caret: usize, extend: bool) {
        if !extend {
            self.anchor = caret;
        }
        self.caret = caret;
    }

    pub fn step(&mut self, right: bool, extend: bool) {
        let range = self.selection();
        let next = if !extend && !range.is_empty() {
            if right { range.end } else { range.start }
        } else if right {
            self.text
                .grapheme_indices(true)
                .map(|(i, _)| i)
                .find(|&i| i > self.caret)
                .unwrap_or(self.text.len())
        } else {
            self.text
                .grapheme_indices(true)
                .rev()
                .map(|(i, _)| i)
                .find(|&i| i < self.caret)
                .unwrap_or(0)
        };
        self.select(next, extend);
    }

    fn target(&self, range: Option<Range<usize>>) -> Range<usize> {
        range
            .map(|r| self.bytes(r))
            .or_else(|| self.marked.clone())
            .unwrap_or_else(|| self.selection())
    }

    /// Never silently truncate a submission or change a pasted URL.
    pub fn fits(&self, range: Option<Range<usize>>, value: &str, limit: usize) -> bool {
        let retained = self.text.len() - self.target(range).len();
        value.len() <= limit.saturating_sub(retained)
            && !value
                .chars()
                .any(|c| c.is_control() || matches!(c, '\u{2028}' | '\u{2029}'))
    }

    pub fn replace(
        &mut self,
        range: Option<Range<usize>>,
        value: &str,
        composing: bool,
        selected: Option<Range<usize>>,
    ) {
        let target = self.target(range);
        // Keep paste and native composition single-line and bounded.
        let available = 4096usize.saturating_sub(self.text.len() - target.len());
        let mut insert = String::new();
        for ch in value.chars().take(4096) {
            if insert.len() + ch.len_utf8() > available {
                break;
            }
            insert.push(if ch.is_control() { ' ' } else { ch });
        }
        let start = target.start;
        self.text.replace_range(target, &insert);
        let end = start + insert.len();
        self.marked = (composing && !insert.is_empty()).then_some(start..end);
        if let Some(range) = selected {
            // The IME's selection is relative to its new marked text.
            self.anchor = start + byte_at(&insert, range.start);
            self.caret = start + byte_at(&insert, range.end);
        } else {
            self.select(end, false);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_ranges_snap_to_scalar_boundaries_and_preserve_emoji() {
        let mut b = Buffer::default();
        b.replace(None, "A😀中文", false, None);
        assert_eq!(b.bytes(1..3), 1..5);
        assert_eq!(b.bytes(2..2), 5..5);
        assert_eq!(b.units(5..8), 3..4);
        b.replace(Some(3..5), "测试", false, None);
        assert_eq!(b.text, "A😀测试");
    }

    #[test]
    fn composing_after_surrogate_pair_only_updates_marked_text() {
        let mut b = Buffer::default();
        b.replace(None, "🌙", false, None);
        b.replace(None, "shou", true, Some(1..3));
        assert_eq!(&b.text[b.selection()], "ho");
        b.replace(None, "手机", true, Some(2..2));
        assert_eq!(&b.text[b.marked.clone().unwrap()], "手机");
        b.replace(None, "手记", false, None);
        assert_eq!(b.text, "🌙手记");
        assert!(b.marked.is_none());
    }

    #[test]
    fn paste_limit_accounts_for_replaced_utf16_ranges_and_marked_text() {
        let mut b = Buffer::default();
        b.replace(None, "你🙂", false, None);
        assert!(!b.fits(None, "a", 7));
        assert!(b.fits(Some(1..3), "好", 6));
        assert!(!b.fits(Some(1..3), "🙂", 6));
        assert!(!b.fits(None, "a\nb", 4096));
        b.replace(Some(1..3), "ni", true, None);
        assert!(b.fits(None, "你", 6));
        assert!(!b.fits(None, "🙂", 6));
        assert_eq!(b.text, "你ni");
    }

    #[test]
    fn backspace_consumes_a_full_grapheme() {
        let mut b = Buffer::default();
        b.replace(None, "A👨‍💻", false, None);
        b.step(false, true);
        b.replace(None, "", false, None);
        assert_eq!(b.text, "A");
    }
}
