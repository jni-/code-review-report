//! What the plugin asks of the IDE: the review file, editor markers and the
//! settings. Everything that calls `openidea_plugin::host` outside the plugin
//! entry points lives here, so the rest of the crate stays plain Rust.

use crate::context::absolute_path;
use crate::json::{self, REVIEW_FILE};
use crate::model::{CommentInfo, Review};
use openidea_plugin::language_features::GutterAction;
use openidea_plugin::{ActionableDecoration, CardAction, Error, LogLevel, Position, Project, Range, host};
use std::fmt::Display;

/// Commands declared in `plugin.toml`.
pub mod command {
    pub const ADD_LINE_COMMENT: &str = "add-line-comment";
    pub const ADD_REPEATED_COMMENT: &str = "add-repeated-comment";
    pub const ADD_GENERAL_COMMENT: &str = "add-general-comment";
    pub const GENERATE_REPORT: &str = "generate-report";
    pub const SHOW_REVIEW: &str = "show-review";
    /// Argument: a comment id. Highlights it in the review tool window.
    pub const SHOW_COMMENT: &str = "show-comment";
    /// Argument: a comment id.
    pub const EDIT_COMMENT: &str = "edit-comment";

    pub const ALL: [&str; 7] = [
        ADD_LINE_COMMENT,
        ADD_REPEATED_COMMENT,
        ADD_GENERAL_COMMENT,
        GENERATE_REPORT,
        SHOW_REVIEW,
        SHOW_COMMENT,
        EDIT_COMMENT,
    ];
}

/// The review tool window (`[[contributes.views]]`).
pub const REVIEW_VIEW: &str = "review";

/// The editor decoration set marking commented lines.
const DECORATION_SET: &str = "review-comments";

/// Gutter icons (`[[contributes.markerIcons]]`).
pub const MARKER_ICON: &str = "icons/marker.svg";
pub const EXAMPLE_MARKER_ICON: &str = "icons/marker-example.svg";

/// The setting listing the predefined comments.
const PREDEFINED_COMMENTS: &str = "predefinedComments";

/// Logs a failure the user can't act on now (the IDE's plugin log).
pub fn warn(what: &str, error: impl Display) {
    host::log(LogLevel::Warn, &format!("{what}: {error}"));
}

/// Reads `.review.json`; a missing file is a new, empty review.
pub fn load_review(project: &Project) -> Result<Review, Error> {
    let text = match project.read_file(REVIEW_FILE) {
        Ok(text) => text,
        Err(Error::NotFound(_)) => String::new(),
        Err(e) => return Err(e),
    };
    json::parse(&text).map_err(Error::Failed)
}

pub fn save_review(project: &Project, review: &Review) -> Result<(), Error> {
    project.write_file(REVIEW_FILE, &json::serialize(review))
}

/// The predefined comments of the settings (their default when unset).
pub fn predefined_comments() -> Vec<String> {
    let Some(json) = host::setting(PREDEFINED_COMMENTS) else { return default_predefined_comments() };
    serde_json::from_str(&json).unwrap_or_else(|e| {
        warn(&format!("ignoring the {PREDEFINED_COMMENTS} setting"), e);
        default_predefined_comments()
    })
}

/// The schema's default: the list the IntelliJ plugin ships with.
fn default_predefined_comments() -> Vec<String> {
    let schema: serde_json::Value =
        serde_json::from_str(include_str!("../settings.schema.json")).expect("settings.schema.json is valid JSON");
    serde_json::from_value(schema["properties"][PREDEFINED_COMMENTS]["default"].clone()).unwrap_or_default()
}

/// Whether a comment's lines are in a file of `line_count` lines: a review can
/// point past the end of a file that has since shrunk.
fn fits(comment: &CommentInfo, line_count: usize) -> bool {
    comment.context.line_start >= 1 && comment.context.line_end as usize <= line_count
}

/// Gutter icons for the comments of a file, one per line (the comments of a
/// line merged, as the IntelliJ gutter does); clicking one shows it in the
/// review tool window.
pub fn gutter_actions(review: &Review, relative_path: &str, text: &str) -> Vec<GutterAction> {
    let line_count = text.split('\n').count();
    let mut lines: Vec<(u32, Vec<CommentInfo>)> = Vec::new();
    for comment in review.comments_for_file(relative_path).into_iter().filter(|c| fits(c, line_count)) {
        let line = comment.context.line_start - 1;
        match lines.iter_mut().find(|(l, _)| *l == line) {
            Some((_, comments)) => comments.push(comment),
            None => lines.push((line, vec![comment])),
        }
    }
    lines
        .into_iter()
        .map(|(line, comments)| GutterAction {
            line,
            icon: Some(if comments.iter().all(|c| c.is_example) { EXAMPLE_MARKER_ICON } else { MARKER_ICON }.into()),
            tooltip: comments.iter().map(|c| c.comment).collect::<Vec<_>>().join("\n"),
            command: command::SHOW_COMMENT.to_string(),
            argument: Some(comments[0].id.to_string()),
        })
        .collect()
}

/// Decorations marking the commented lines of a file's `text`.
pub fn decorations(review: &Review, relative_path: &str, text: &str) -> Vec<ActionableDecoration> {
    let lines: Vec<&str> = text.split('\n').collect();
    let action = |label: &str, command: &str, id: &str| CardAction {
        icon: None,
        label: label.to_string(),
        tooltip: None,
        command: command.to_string(),
        argument: Some(id.to_string()),
    };
    review
        .comments_for_file(relative_path)
        .into_iter()
        .filter(|c| fits(c, lines.len()))
        .map(|c| {
            let last = c.context.line_end - 1;
            let end_column = lines[last as usize].trim_end_matches('\r').encode_utf16().count() as u32;
            let kind = if c.is_example { "Repeated comment" } else { "Review comment" };
            ActionableDecoration {
                range: Range {
                    start: Position { line: c.context.line_start - 1, character: 0 },
                    end: Position { line: last, character: end_column },
                },
                style: "info".to_string(),
                hover: Some(c.comment.to_string()),
                after: None,
                markdown_hover: Some(format!("**{kind}:** {}", markdown_escape(c.comment))),
                colors: None,
                actions: vec![
                    action("Show in review", command::SHOW_COMMENT, c.id),
                    action("Edit", command::EDIT_COMMENT, c.id),
                ],
            }
        })
        .collect()
}

fn markdown_escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if "\\`*_{}[]()#+-.!<>|".contains(c) {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// Removes every marker of this plugin, in every project.
pub fn clear_markers() {
    if let Err(e) = host::clear_decorations(DECORATION_SET) {
        warn("cannot clear the review markers", e);
    }
}

/// Marks the commented lines of every file of `review` and clears the files
/// in `previous` that have no comment anymore.
pub fn decorate(project: &Project, root: &str, review: &Review, previous: &[String]) {
    let files = review.commented_files();
    let set = |file: &str, items: &[ActionableDecoration]| {
        if let Err(e) = host::set_actionable_decorations(&absolute_path(root, file), DECORATION_SET, items) {
            warn(&format!("cannot mark the comments of {file}"), e);
        }
    };
    for stale in previous.iter().filter(|f| !files.contains(f)) {
        set(stale, &[]);
    }
    for file in &files {
        // A file that can't be read (deleted, renamed) keeps no markers.
        let items = project.read_file(file.trim_start_matches('/')).map(|text| decorations(review, file, &text));
        set(file, &items.unwrap_or_default());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::tests::{context, repeated};

    fn review() -> Review {
        let mut review = Review::new();
        review.add_line_comment("First", false, context("/A.java", 2, 3));
        review.repeated_comments.push(repeated("Second", false, vec![context("/A.java", 2, 2)]));
        review.repeated_comments.push(repeated("Example only", false, vec![context("/A.java", 4, 4)]));
        review.repeated_comments.push(repeated("Past the end", false, vec![context("/A.java", 9, 9)]));
        review
    }

    #[test]
    fn gutter_merges_comments_of_a_line_and_skips_stale_ones() {
        let review = review();
        let actions = gutter_actions(&review, "/A.java", "1\n2\n3\n4");

        assert_eq!(actions.len(), 2);
        assert_eq!(actions[0].line, 1);
        assert_eq!(actions[0].tooltip, "First\nSecond");
        assert_eq!(actions[0].icon.as_deref(), Some(MARKER_ICON));
        assert_eq!(actions[0].argument.as_ref(), Some(&review.line_comments[0].id));
        assert_eq!(actions[1].icon.as_deref(), Some(EXAMPLE_MARKER_ICON));
        assert!(gutter_actions(&review, "/B.java", "x").is_empty());
    }

    #[test]
    fn decorations_cover_whole_lines() {
        let items = decorations(&review(), "/A.java", "1\n22\nthrée\r\n4");

        assert_eq!(items.len(), 3);
        assert_eq!(items[0].range.start, Position { line: 1, character: 0 });
        assert_eq!(items[0].range.end, Position { line: 2, character: 5 });
        assert_eq!(items[0].markdown_hover.as_deref(), Some("**Review comment:** First"));
        assert_eq!(items[0].actions[1].command, command::EDIT_COMMENT);
    }

    #[test]
    fn default_comments_come_from_the_schema() {
        let comments = default_predefined_comments();
        assert_eq!(comments.first().map(String::as_str), Some("Commentaire inapproprié [C1]"));
    }

    #[test]
    fn markdown_is_escaped() {
        assert_eq!(markdown_escape("a*b [G5]"), "a\\*b \\[G5\\]");
    }
}
