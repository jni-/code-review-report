//! Where a new line comment points: a port of `LineContextExtractor.kt`.

use crate::model::{LineContext, SNIPPET_RANGE_AROUND};
use crate::text::trim_indent;

/// The project-relative path `.review.json` stores (`/src/Foo.java`) for an
/// absolute file path, or `None` when the file is outside the project.
pub fn relative_path(root: &str, absolute: &str) -> Option<String> {
    let root = root.trim_end_matches(['/', '\\']);
    let rest = absolute.strip_prefix(root)?;
    if !(rest.starts_with('/') || rest.starts_with('\\')) {
        return None;
    }
    Some(rest.replace('\\', "/"))
}

/// The project's name, as the report shows it: its folder's name.
pub fn project_name(root: &str) -> &str {
    let root = root.trim_end_matches(['/', '\\']);
    root.rsplit_once(['/', '\\']).map_or(root, |(_, name)| name)
}

/// The absolute path of a project-relative path from `.review.json`.
pub fn absolute_path(root: &str, relative: &str) -> String {
    format!("{}/{}", root.trim_end_matches(['/', '\\']), relative.trim_start_matches('/'))
}

/// The context of a comment on the 0-based lines `first..=last` of a document:
/// 1-based lines, and a snippet of the lines around them, de-indented.
pub fn extract(file_path: &str, text: &str, first: u32, last: u32) -> LineContext {
    let lines: Vec<&str> = text.split('\n').map(|l| l.strip_suffix('\r').unwrap_or(l)).collect();
    let last_line = lines.len() as u32 - 1;
    let (first, last) = (first.min(last).min(last_line), first.max(last).min(last_line));
    let from = first.saturating_sub(SNIPPET_RANGE_AROUND);
    let to = last.saturating_add(SNIPPET_RANGE_AROUND).min(last_line);
    let snippet = lines[from as usize..=to as usize].join("\n");
    LineContext {
        file_path: file_path.to_string(),
        line_start: first + 1,
        line_end: last + 1,
        snippet: trim_indent(&snippet),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn numbered(count: u32) -> String {
        (1..=count).map(|n| format!("    line {n}")).collect::<Vec<_>>().join("\n")
    }

    #[test]
    fn relative_paths_keep_a_leading_slash() {
        assert_eq!(relative_path("/home/me/project", "/home/me/project/src/A.java").as_deref(), Some("/src/A.java"));
        assert_eq!(relative_path("/home/me/project/", "/home/me/project/A.java").as_deref(), Some("/A.java"));
        assert_eq!(relative_path("C:\\work\\p", "C:\\work\\p\\src\\A.java").as_deref(), Some("/src/A.java"));
        assert_eq!(relative_path("/home/me/project", "/home/me/project2/A.java"), None);
        assert_eq!(absolute_path("/home/me/project", "/src/A.java"), "/home/me/project/src/A.java");
    }

    #[test]
    fn project_names_are_folder_names() {
        assert_eq!(project_name("/home/me/tp1/"), "tp1");
        assert_eq!(project_name("C:\\cours\\tp2"), "tp2");
    }

    #[test]
    fn snippet_spans_ten_lines_around_the_selection() {
        let ctx = extract("/A.java", &numbered(40), 19, 20);

        assert_eq!((ctx.line_start, ctx.line_end), (20, 21));
        let lines: Vec<&str> = ctx.snippet.lines().collect();
        assert_eq!(lines.first(), Some(&"line 10"));
        assert_eq!(lines.last(), Some(&"line 31"));
    }

    #[test]
    fn snippet_is_clamped_to_the_document() {
        let ctx = extract("/A.java", &numbered(5), 4, 1);

        assert_eq!((ctx.line_start, ctx.line_end), (2, 5));
        assert_eq!(ctx.snippet, (1..=5).map(|n| format!("line {n}")).collect::<Vec<_>>().join("\n"));
    }

    #[test]
    fn selections_past_the_end_stay_in_the_document() {
        let ctx = extract("/A.java", "a\nb", 7, u32::MAX);
        assert_eq!((ctx.line_start, ctx.line_end), (2, 2));
        assert_eq!(ctx.snippet, "a\nb");
    }

    #[test]
    fn windows_line_endings_are_not_kept() {
        let ctx = extract("/A.java", "a\r\n  b\r\n", 0, 0);
        assert_eq!(ctx.snippet, "a\n  b");
    }
}
