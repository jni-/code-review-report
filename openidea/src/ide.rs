//! What the plugin asks of the IDE: the review file, editor markers and the
//! settings. Everything that calls `openidea_plugin::host` outside the plugin
//! entry points lives here, so the rest of the crate stays plain Rust.

use crate::context::absolute_path;
use crate::json::{self, REVIEW_FILE};
use crate::model::{CommentInfo, IdGenerator, Review, UuidGenerator};
use openidea_plugin::host;
use openidea_plugin::language_features::GutterAction;
use openidea_plugin::{ActionableDecoration, CardAction, Error, Position, Project, Range};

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
}

/// The review tool window (`[[contributes.views]]`).
pub const REVIEW_VIEW: &str = "review";

/// The editor decoration set marking commented lines.
const DECORATION_SET: &str = "review-comments";

/// Gutter icons (`[[contributes.markerIcons]]`).
const MARKER_ICON: &str = "icons/marker.svg";
const EXAMPLE_MARKER_ICON: &str = "icons/marker-example.svg";

/// The setting listing the predefined comments.
const PREDEFINED_COMMENTS: &str = "predefinedComments";

/// The project's root directory.
pub fn root_of(project: &Project) -> Result<String, Error> {
    project.root()
}

/// The project's name, as the report shows it: its folder's name.
pub fn project_name(root: &str) -> String {
    root.trim_end_matches(['/', '\\']).rsplit(['/', '\\']).next().unwrap_or(root).to_string()
}

/// Reads `.review.json`; a missing file is a new, empty review.
pub fn load_review(project: &Project) -> Result<Review, Error> {
    let text = match project.read_file(REVIEW_FILE) {
        Ok(text) => text,
        Err(Error::NotFound(_)) => String::new(),
        Err(e) => return Err(e),
    };
    json::parse(&text, || UuidGenerator.next_id()).map_err(Error::Failed)
}

pub fn save_review(project: &Project, review: &Review) -> Result<(), Error> {
    project.write_file(REVIEW_FILE, &json::serialize(review))
}

/// The predefined comments of the settings (their default when unset).
pub fn predefined_comments() -> Vec<String> {
    host::setting(PREDEFINED_COMMENTS)
        .and_then(|json| serde_json::from_str(&json).ok())
        .unwrap_or_else(default_predefined_comments)
}

/// The schema's default: the list the IntelliJ plugin ships with.
fn default_predefined_comments() -> Vec<String> {
    let schema: serde_json::Value =
        serde_json::from_str(include_str!("../settings.schema.json")).expect("settings.schema.json is valid JSON");
    serde_json::from_value(schema["properties"][PREDEFINED_COMMENTS]["default"].clone()).unwrap_or_default()
}

/// Comments sharing a line, merged as the IntelliJ gutter merges them.
struct LineMarker<'a> {
    line: u32,
    comments: Vec<&'a CommentInfo>,
}

fn markers(comments: &[CommentInfo], line_count: u32) -> Vec<LineMarker<'_>> {
    let mut markers: Vec<LineMarker> = Vec::new();
    // Stale reviews can point past the end of a file that has since shrunk.
    for comment in comments.iter().filter(|c| c.context.line_start >= 1 && c.context.line_end <= line_count) {
        let line = comment.context.line_start - 1;
        match markers.iter_mut().find(|m| m.line == line) {
            Some(marker) => marker.comments.push(comment),
            None => markers.push(LineMarker { line, comments: vec![comment] }),
        }
    }
    markers
}

fn line_count(text: &str) -> u32 {
    text.split('\n').count() as u32
}

/// Gutter icons for the comments of a file; clicking one shows it in the
/// review tool window.
pub fn gutter_actions(review: &Review, relative_path: &str, text: &str) -> Vec<GutterAction> {
    let comments = review.comments_for_file(relative_path);
    markers(&comments, line_count(text))
        .into_iter()
        .map(|marker| {
            let all_examples = marker.comments.iter().all(|c| c.is_example);
            GutterAction {
                line: marker.line,
                icon: Some(if all_examples { EXAMPLE_MARKER_ICON } else { MARKER_ICON }.to_string()),
                tooltip: marker.comments.iter().map(|c| c.comment.as_str()).collect::<Vec<_>>().join("\n"),
                command: command::SHOW_COMMENT.to_string(),
                argument: Some(marker.comments[0].id.clone()),
            }
        })
        .collect()
}

/// Decorations marking the commented lines of a file's `text`.
pub fn decorations(review: &Review, relative_path: &str, text: &str) -> Vec<ActionableDecoration> {
    let lines: Vec<&str> = text.split('\n').collect();
    let comments = review.comments_for_file(relative_path);
    comments
        .iter()
        .filter(|c| c.context.line_start >= 1 && c.context.line_end as usize <= lines.len())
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
                hover: Some(c.comment.clone()),
                after: None,
                markdown_hover: Some(format!("**{kind}:** {}", markdown_escape(&c.comment))),
                colors: None,
                actions: vec![
                    CardAction {
                        icon: None,
                        label: "Show in review".to_string(),
                        tooltip: None,
                        command: command::SHOW_COMMENT.to_string(),
                        argument: Some(c.id.clone()),
                    },
                    CardAction {
                        icon: None,
                        label: "Edit".to_string(),
                        tooltip: None,
                        command: command::EDIT_COMMENT.to_string(),
                        argument: Some(c.id.clone()),
                    },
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
    let _ = host::clear_decorations(DECORATION_SET);
}

/// Marks the commented lines of every file of `review` and clears the files
/// in `previous` that have no comment anymore.
pub fn decorate(project: &Project, root: &str, review: &Review, previous: &[String]) {
    let files = review.commented_files();
    for stale in previous.iter().filter(|f| !files.contains(f)) {
        let _ = host::set_actionable_decorations(&absolute_path(root, stale), DECORATION_SET, &[]);
    }
    for file in &files {
        // A file that can't be read (deleted, renamed) keeps no markers.
        let items = project.read_file(file.trim_start_matches('/')).map(|text| decorations(review, file, &text));
        let _ =
            host::set_actionable_decorations(&absolute_path(root, file), DECORATION_SET, &items.unwrap_or_default());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::LineComment;
    use crate::model::tests::{SequentialIds, context};

    fn review() -> Review {
        let mut ids = SequentialIds::default();
        let mut review = Review::new("r".into());
        review.add_line_comment(LineComment {
            id: "a".into(),
            comment: "First".into(),
            is_important: false,
            context: context("/A.java", 2, 3),
        });
        review.add_repeated_example(&mut ids, "Second", false, context("/A.java", 2, 2));
        review.add_repeated_example(&mut ids, "Example only", false, context("/A.java", 4, 4));
        review.add_repeated_example(&mut ids, "Past the end", false, context("/A.java", 9, 9));
        review
    }

    #[test]
    fn gutter_merges_comments_of_a_line_and_skips_stale_ones() {
        let actions = gutter_actions(&review(), "/A.java", "1\n2\n3\n4");

        assert_eq!(actions.len(), 2);
        assert_eq!(actions[0].line, 1);
        assert_eq!(actions[0].tooltip, "First\nSecond");
        assert_eq!(actions[0].icon.as_deref(), Some(MARKER_ICON));
        assert_eq!(actions[0].argument.as_deref(), Some("a"));
        assert_eq!(actions[1].icon.as_deref(), Some(EXAMPLE_MARKER_ICON));
        assert!(gutter_actions(&review(), "/B.java", "x").is_empty());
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
    fn project_names_are_folder_names() {
        assert_eq!(project_name("/home/me/tp1/"), "tp1");
        assert_eq!(project_name("C:\\cours\\tp2"), "tp2");
    }

    #[test]
    fn default_comments_come_from_the_schema() {
        let comments = default_predefined_comments();
        assert_eq!(comments.len(), 72);
        assert_eq!(comments[0], "Commentaire inapproprié [C1]");
    }

    #[test]
    fn markdown_is_escaped() {
        assert_eq!(markdown_escape("a*b [G5]"), "a\\*b \\[G5\\]");
    }
}
