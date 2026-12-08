//! Kotlin standard-library string helpers, reproduced exactly.
//!
//! The IntelliJ plugin builds its HTML with Kotlin raw strings and
//! `trimMargin()` / `trimIndent()`. Reproducing those functions (rather than
//! approximating them) keeps the reports of both plugins byte-identical,
//! including Kotlin's quirks: line separators are normalised to `\n`, and a
//! blank first or last line is dropped.

/// Kotlin's `String.lines()`: splits on `\r\n`, `\n` and `\r`.
pub fn kotlin_lines(s: &str) -> Vec<&str> {
    let mut lines = Vec::new();
    let bytes = s.as_bytes();
    let mut start = 0;
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'\n' => {
                lines.push(&s[start..i]);
                start = i + 1;
            }
            b'\r' => {
                lines.push(&s[start..i]);
                if bytes.get(i + 1) == Some(&b'\n') {
                    i += 1;
                }
                start = i + 1;
            }
            _ => {}
        }
        i += 1;
    }
    lines.push(&s[start..]);
    lines
}

/// Kotlin's `Char.isWhitespace()` on the JVM (`Character.isWhitespace ||
/// isSpaceChar`): Rust's, plus U+001C–U+001F, minus U+0085.
fn is_whitespace(c: char) -> bool {
    (c.is_whitespace() && c != '\u{85}') || ('\u{1c}'..='\u{1f}').contains(&c)
}

fn is_blank(line: &str) -> bool {
    line.chars().all(is_whitespace)
}

/// Kotlin's private `reindent`: drops a blank first/last line, applies `cut`
/// to the others (keeping the line as is when `cut` returns `None`).
fn reindent(s: &str, cut: impl Fn(&str) -> Option<String>) -> String {
    let lines = kotlin_lines(s);
    let last = lines.len() - 1;
    lines
        .iter()
        .enumerate()
        .filter_map(|(index, line)| {
            if (index == 0 || index == last) && is_blank(line) {
                None
            } else {
                Some(cut(line).unwrap_or_else(|| (*line).to_string()))
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Kotlin's `String.trimMargin()` with the default `|` prefix.
pub fn trim_margin(s: &str) -> String {
    reindent(s, |line| {
        let first = line.char_indices().find(|&(_, c)| !is_whitespace(c))?.0;
        line[first..].strip_prefix('|').map(str::to_string)
    })
}

/// Kotlin's `String.trimIndent()`.
pub fn trim_indent(s: &str) -> String {
    let indent_width = |line: &str| line.chars().position(|c| !is_whitespace(c)).unwrap_or(line.chars().count());
    let min_indent = kotlin_lines(s).into_iter().filter(|line| !is_blank(line)).map(indent_width).min().unwrap_or(0);
    reindent(s, |line| Some(line.chars().skip(min_indent).collect()))
}

/// The HTML escaping of the IntelliJ report (`esc` in `HtmlReviewBuilderV2`).
pub fn escape_html(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_split_on_every_separator() {
        assert_eq!(kotlin_lines("a\r\nb\nc\rd"), vec!["a", "b", "c", "d"]);
        assert_eq!(kotlin_lines("a\n"), vec!["a", ""]);
        assert_eq!(kotlin_lines(""), vec![""]);
    }

    #[test]
    fn trim_margin_matches_kotlin() {
        let s = "\n    |first\n    |  second\n    no margin\n    |\n    ";
        assert_eq!(trim_margin(s), "first\n  second\n    no margin\n");
    }

    #[test]
    fn trim_margin_keeps_blank_middle_lines() {
        assert_eq!(trim_margin("|a\n\n|b"), "a\n\nb");
    }

    #[test]
    fn trim_indent_matches_kotlin() {
        let s = "\n        if (x) {\n            y()\n\n        }\n    ";
        assert_eq!(trim_indent(s), "if (x) {\n    y()\n\n}");
    }

    #[test]
    fn trim_indent_drops_blank_first_line_of_snippet() {
        // The IntelliJ plugin's snippets inherit this behaviour.
        assert_eq!(trim_indent("   \n  a\n    b"), "a\n  b");
    }

    #[test]
    fn whitespace_is_kotlins() {
        // On the JVM, U+001C–U+001F are whitespace and U+0085 is not.
        assert_eq!(trim_indent("\u{1c}a\n\u{1c}b"), "a\nb");
        assert_eq!(trim_indent("\u{85}a\n\u{85}b"), "\u{85}a\n\u{85}b");
        assert_eq!(trim_margin("\u{1f}|a"), "a");
        assert_eq!(trim_margin("\u{85}|a"), "\u{85}|a");
    }

    #[test]
    fn escape_html_escapes_like_the_report() {
        assert_eq!(escape_html(r#"<a href="x">&'</a>"#), "&lt;a href=&quot;x&quot;&gt;&amp;'&lt;/a&gt;");
    }
}
