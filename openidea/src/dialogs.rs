//! The comment dialogs: what the plugin and `web/dialog.html` say to each
//! other, and what a dialog is open for.
//!
//! A dialog is a web page (`[[contributes.dialogs]]`). The page sends
//! [`PageMessage::Ready`] once loaded, the plugin answers with
//! [`DialogInit`], and the page sends [`PageMessage::Submit`] when the user
//! confirms, then closes itself. What the dialog was opened for is kept in
//! plugin storage, not in memory: the IDE may drop an idle plugin instance
//! while the user is typing.

use crate::model::LineContext;
use serde::{Deserialize, Serialize};

/// The dialogs declared in `plugin.toml`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DialogId {
    LineComment,
    RepeatedComment,
    GeneralComment,
    EditComment,
}

impl DialogId {
    pub const ALL: [DialogId; 4] =
        [DialogId::LineComment, DialogId::RepeatedComment, DialogId::GeneralComment, DialogId::EditComment];

    /// The id in `plugin.toml`.
    pub fn as_str(self) -> &'static str {
        match self {
            DialogId::LineComment => "line-comment",
            DialogId::RepeatedComment => "repeated-comment",
            DialogId::GeneralComment => "general-comment",
            DialogId::EditComment => "edit-comment",
        }
    }

    pub fn from_view(view: &str) -> Option<DialogId> {
        Self::ALL.into_iter().find(|d| d.as_str() == view)
    }

    /// The plugin storage key of the dialog's pending state.
    pub fn storage_key(self) -> String {
        format!("dialog.{}", self.as_str())
    }
}

/// What an open dialog is for, with the project it belongs to.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pending {
    pub project_root: String,
    pub purpose: Purpose,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Purpose {
    LineComment { context: StoredContext },
    RepeatedComment { context: StoredContext },
    GeneralComment,
    EditComment { id: String },
}

/// A [`LineContext`] as kept in storage.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StoredContext {
    pub file_path: String,
    pub line_start: u32,
    pub line_end: u32,
    pub snippet: String,
}

impl From<&LineContext> for StoredContext {
    fn from(c: &LineContext) -> Self {
        Self {
            file_path: c.file_path.clone(),
            line_start: c.line_start,
            line_end: c.line_end,
            snippet: c.snippet.clone(),
        }
    }
}

impl From<StoredContext> for LineContext {
    fn from(c: StoredContext) -> Self {
        Self { file_path: c.file_path, line_start: c.line_start, line_end: c.line_end, snippet: c.snippet }
    }
}

/// From the page to the plugin.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum PageMessage {
    Ready,
    /// `choice` is the chosen row's `key` (repeated comments); `text` and
    /// `important` the typed comment (the other dialogs).
    Submit {
        #[serde(default)]
        text: String,
        #[serde(default)]
        important: bool,
        #[serde(default)]
        choice: Option<String>,
    },
}

/// From the plugin to the page: what to show.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DialogInit {
    #[serde(rename = "type")]
    pub kind: &'static str,
    pub mode: Mode,
    /// The line under the title (`Adding line comment for Foo.java:12`).
    pub subtitle: String,
    /// The comment typed so far (the edit dialog's current text).
    pub text: String,
    pub important: bool,
    /// The heading of the choices table.
    pub choices_title: String,
    pub choices: Vec<Choice>,
}

/// How the page behaves.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Mode {
    /// A one-line comment filtering the choices; a choice fills the comment.
    Line,
    /// The choices only: choosing one submits it.
    Choose,
    /// A multi-line comment, no choices.
    Text,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Choice {
    pub key: String,
    pub label: String,
}

impl DialogInit {
    pub fn new(mode: Mode, subtitle: String) -> Self {
        Self {
            kind: "init",
            mode,
            subtitle,
            text: String::new(),
            important: false,
            choices_title: String::new(),
            choices: Vec::new(),
        }
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string(self).expect("dialog init serialises")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pending_state_round_trips_through_storage() {
        let pending = Pending {
            project_root: "/p".into(),
            purpose: Purpose::LineComment {
                context: StoredContext { file_path: "/A.java".into(), line_start: 1, line_end: 2, snippet: "x".into() },
            },
        };
        let json = serde_json::to_string(&pending).unwrap();
        assert_eq!(serde_json::from_str::<Pending>(&json).unwrap(), pending);
    }

    #[test]
    fn page_messages_parse() {
        assert_eq!(serde_json::from_str::<PageMessage>(r#"{"type":"ready"}"#).unwrap(), PageMessage::Ready);
        assert_eq!(
            serde_json::from_str::<PageMessage>(r#"{"type":"submit","text":"t","important":true}"#).unwrap(),
            PageMessage::Submit { text: "t".into(), important: true, choice: None }
        );
    }

    #[test]
    fn dialog_ids_match_their_views() {
        for id in DialogId::ALL {
            assert_eq!(DialogId::from_view(id.as_str()), Some(id));
        }
        assert_eq!(DialogId::from_view("preview"), None);
    }

    #[test]
    fn init_is_tagged_for_the_page() {
        let json = DialogInit::new(Mode::Line, "s".into()).to_json();
        assert!(json.starts_with(r#"{"type":"init","mode":"line","#), "{json}");
    }
}
