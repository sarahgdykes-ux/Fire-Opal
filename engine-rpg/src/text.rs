/// Breaks `text` into lines no wider than `max_width`, according to `measure`
/// (which returns the width of a string in whatever unit `max_width` uses, for
/// example `|s| font::measure_text(s, 2).0 as f32` for the built-in font).
///
/// - Lines break at spaces; an explicit `'\n'` always starts a new line, and a
///   blank line is kept as an empty string.
/// - A single word wider than `max_width` is split across lines rather than
///   overflowing. A character that alone is wider than `max_width` still gets
///   a line of its own, so the result always makes progress.
/// - Runs of spaces collapse to one and spaces at a break are dropped.
pub fn wrap_text(text: &str, max_width: f32, measure: impl Fn(&str) -> f32) -> Vec<String> {
    let mut lines = Vec::new();
    for paragraph in text.split('\n') {
        let mut line = String::new();
        for word in paragraph.split(' ').filter(|w| !w.is_empty()) {
            let candidate = if line.is_empty() { word.to_string() } else { format!("{line} {word}") };
            if measure(&candidate) <= max_width {
                line = candidate;
                continue;
            }
            if !line.is_empty() {
                lines.push(std::mem::take(&mut line));
            }
            if measure(word) <= max_width {
                line = word.to_string();
                continue;
            }
            // The word alone is too wide: fill lines with as many characters as fit.
            for ch in word.chars() {
                let mut next = line.clone();
                next.push(ch);
                if !line.is_empty() && measure(&next) > max_width {
                    lines.push(std::mem::take(&mut line));
                    line.push(ch);
                } else {
                    line = next;
                }
            }
        }
        lines.push(line);
    }
    lines
}

/// Total number of characters in `lines`, the amount a typewriter effect has
/// to reveal.
pub fn char_count(lines: &[String]) -> usize {
    lines.iter().map(|l| l.chars().count()).sum()
}

/// The first `count` characters of `lines`, keeping the line structure, so a
/// typewriter effect never makes words jump between lines as they appear.
/// Lines past the revealed part come back empty (so the line count is kept).
pub fn reveal(lines: &[String], count: usize) -> Vec<String> {
    let mut left = count;
    lines
        .iter()
        .map(|line| {
            let n = line.chars().count().min(left);
            left -= n;
            line.chars().take(n).collect()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 1 unit per character, like a monospace font.
    fn mono(s: &str) -> f32 {
        s.chars().count() as f32
    }

    fn wrap(text: &str, width: f32) -> Vec<String> {
        wrap_text(text, width, mono)
    }

    #[test]
    fn short_text_stays_on_one_line() {
        assert_eq!(wrap("hello world", 20.0), ["hello world"]);
        assert_eq!(wrap("exactly ten", 11.0), ["exactly ten"]);
    }

    #[test]
    fn breaks_at_spaces() {
        assert_eq!(wrap("the quick brown fox", 10.0), ["the quick", "brown fox"]);
        assert_eq!(wrap("aa bb cc dd", 5.0), ["aa bb", "cc dd"]);
    }

    #[test]
    fn explicit_newlines_and_blank_lines_are_kept() {
        assert_eq!(wrap("one\ntwo", 20.0), ["one", "two"]);
        assert_eq!(wrap("one\n\ntwo", 20.0), ["one", "", "two"]);
        assert_eq!(wrap("", 20.0), [""]);
    }

    #[test]
    fn extra_spaces_collapse_and_do_not_start_lines() {
        assert_eq!(wrap("  a   b  ", 20.0), ["a b"]);
        assert_eq!(wrap("aaaa bbbb", 4.0), ["aaaa", "bbbb"]);
    }

    #[test]
    fn long_words_are_split_not_overflowed() {
        assert_eq!(wrap("abcdefghij", 4.0), ["abcd", "efgh", "ij"]);
        assert_eq!(wrap("hi abcdefg", 4.0), ["hi", "abcd", "efg"]);
        for line in wrap("supercalifragilistic expialidocious", 7.0) {
            assert!(mono(&line) <= 7.0, "{line:?} is too wide");
        }
    }

    #[test]
    fn nothing_fits_still_terminates_with_one_char_per_line() {
        assert_eq!(wrap("abc", 0.0), ["a", "b", "c"]);
        assert_eq!(wrap("a b", f32::NAN), ["a", "b"]); // NaN comparisons are false: still finishes
    }

    #[test]
    fn works_with_non_ascii_and_proportional_widths() {
        let narrow_i = |s: &str| s.chars().map(|c| if c == 'i' { 1.0 } else { 3.0 }).sum::<f32>();
        assert_eq!(wrap_text("iiii iiii", 8.0, narrow_i), ["iiii", "iiii"]);
        assert_eq!(wrap("日本語 テスト", 3.0), ["日本語", "テスト"]);
    }

    #[test]
    fn no_text_is_lost() {
        let text = "It was the best of times, it was the worst of times";
        for width in [3.0, 7.0, 12.0, 30.0, 100.0] {
            let joined = wrap(text, width).join(" ");
            let squashed = |s: &str| s.split_whitespace().collect::<String>();
            assert_eq!(squashed(&joined), squashed(text), "width {width}");
        }
    }

    #[test]
    fn reveal_keeps_line_structure() {
        let lines = vec!["abc".to_string(), "de".to_string(), "".to_string(), "f".to_string()];
        assert_eq!(char_count(&lines), 6);
        assert_eq!(reveal(&lines, 0), ["", "", "", ""]);
        assert_eq!(reveal(&lines, 2), ["ab", "", "", ""]);
        assert_eq!(reveal(&lines, 4), ["abc", "d", "", ""]);
        assert_eq!(reveal(&lines, 99), ["abc", "de", "", "f"]);
    }

    #[test]
    fn reveal_counts_characters_not_bytes() {
        let lines = vec!["日本語".to_string()];
        assert_eq!(char_count(&lines), 3);
        assert_eq!(reveal(&lines, 2), ["日本"]);
    }
}
