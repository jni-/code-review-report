//! The comment dialogs: what each one is open for, what it shows, and what
//! the plugin and `web/dialog.js` say to each other.
//!
//! A dialog is a web page (`[[contributes.dialogs]]`). The page sends
//! [`PageMessage::Ready`] once loaded, the plugin answers with
//! [`DialogInit`], and the page sends [`PageMessage::Submit`] when the user
//! confirms, then closes itself. What the dialog was opened for
//! ([`Pending`]) is kept in plugin storage, not in memory: the IDE may drop an
//! idle plugin instance while the user is typing.

use crate::model::{LineContext, Review};
use serde::{Deserialize, Serialize};

/// The dialogs declared in `plugin.toml`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DialogId {
    Line,
    Repeated,
    General,
    Edit,
}

impl DialogId {
    pub const ALL: [DialogId; 4] = [DialogId::Line, DialogId::Repeated, DialogId::General, DialogId::Edit];

    /// The id in `plugin.toml`.
    pub fn as_str(self) -> &'static str {
        match self {
            DialogId::Line => "line-comment",
            DialogId::Repeated => "repeated-comment",
            DialogId::General => "general-comment",
            DialogId::Edit => "edit-comment",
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
    Line { context: LineContext },
    Repeated { context: LineContext },
    General,
    Edit { id: String },
}

impl Purpose {
    /// The dialog that asks for it.
    pub fn dialog(&self) -> DialogId {
        match self {
            Purpose::Line { .. } => DialogId::Line,
            Purpose::Repeated { .. } => DialogId::Repeated,
            Purpose::General => DialogId::General,
            Purpose::Edit { .. } => DialogId::Edit,
        }
    }
}

/// From the page to the plugin.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum PageMessage {
    Ready,
    Submit(Answer),
}

/// What the user confirmed: `choice` is the chosen row's `key` (repeated
/// comments); `text` and `important` the typed comment (the other dialogs).
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct Answer {
    pub text: String,
    pub important: bool,
    pub choice: Option<String>,
}

/// From the plugin to the page: what to show.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "type", rename = "init", rename_all = "camelCase")]
pub struct DialogInit {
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
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Mode {
    /// A one-line comment filtering the choices; a choice fills the comment.
    Line,
    /// The choices only: choosing one submits it.
    Choose,
    /// A multi-line comment, no choices.
    Text,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Choice {
    pub key: String,
    pub label: String,
}

impl DialogInit {
    fn new(mode: Mode, subtitle: String) -> Self {
        Self {
            mode,
            subtitle,
            text: String::new(),
            important: false,
            choices_title: String::new(),
            choices: Vec::new(),
        }
    }

    /// What the dialog for `purpose` shows, given the project's review and the
    /// predefined comments (asked for only by the line comment dialog). Fails
    /// when the comment to edit no longer exists.
    pub fn for_purpose(
        purpose: &Purpose,
        review: &Review,
        predefined: impl FnOnce() -> Vec<String>,
    ) -> Result<Self, String> {
        Ok(match purpose {
            Purpose::Line { context } => Self {
                choices_title: "Predefined comments".into(),
                choices: predefined().into_iter().map(|c| Choice { key: c.clone(), label: c }).collect(),
                ..Self::new(
                    Mode::Line,
                    format!("Adding line comment for {}:{}", context.file_name(), context.line_range()),
                )
            },
            Purpose::Repeated { context } => Self {
                choices_title: "Repeated comments".into(),
                choices: review
                    .repeated_comments
                    .iter()
                    .map(|r| Choice { key: r.id.clone(), label: r.comment.clone() })
                    .collect(),
                ..Self::new(
                    Mode::Choose,
                    format!("Add {}:{} to one of these repeated comments", context.file_name(), context.line_range()),
                )
            },
            Purpose::General => Self::new(Mode::Text, "Add a general comment".into()),
            Purpose::Edit { id } => {
                let comment = review.comment(id).ok_or("The comment was deleted.")?;
                Self {
                    text: comment.text,
                    important: comment.is_important,
                    ..Self::new(Mode::Text, "Edit the comment below".into())
                }
            }
        })
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string(self).expect("dialog init serialises")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::tests::{context, repeated};

    #[test]
    fn pending_state_round_trips_through_storage() {
        let pending =
            Pending { project_root: "/p".into(), purpose: Purpose::Line { context: context("/A.java", 1, 2) } };
        let json = serde_json::to_string(&pending).unwrap();
        assert_eq!(serde_json::from_str::<Pending>(&json).unwrap(), pending);
    }

    #[test]
    fn page_messages_parse() {
        assert_eq!(serde_json::from_str::<PageMessage>(r#"{"type":"ready"}"#).unwrap(), PageMessage::Ready);
        assert_eq!(
            serde_json::from_str::<PageMessage>(r#"{"type":"submit","text":"t","important":true}"#).unwrap(),
            PageMessage::Submit(Answer { text: "t".into(), important: true, choice: None })
        );
        assert_eq!(
            serde_json::from_str::<PageMessage>(r#"{"type":"submit","choice":"c"}"#).unwrap(),
            PageMessage::Submit(Answer { choice: Some("c".into()), ..Answer::default() })
        );
    }

    #[test]
    fn dialog_ids_match_their_views_and_purposes() {
        for id in DialogId::ALL {
            assert_eq!(DialogId::from_view(id.as_str()), Some(id));
        }
        assert_eq!(DialogId::from_view("preview"), None);
        assert_eq!(Purpose::Edit { id: "x".into() }.dialog(), DialogId::Edit);
    }

    #[test]
    fn each_purpose_shows_its_content() {
        let mut review = Review::new();
        review.repeated_comments.push(repeated("Duplication [G5]", false, vec![context("/B.java", 1, 1)]));
        review.add_general_comment("Bon travail", true);
        let ctx = context("/src/A.java", 3, 4);

        let line =
            DialogInit::for_purpose(&Purpose::Line { context: ctx.clone() }, &review, || vec!["Magic number".into()])
                .unwrap();
        assert_eq!((line.mode, line.subtitle.as_str()), (Mode::Line, "Adding line comment for A.java:3-4"));
        assert_eq!(line.choices, [Choice { key: "Magic number".into(), label: "Magic number".into() }]);

        let choose = DialogInit::for_purpose(&Purpose::Repeated { context: ctx }, &review, || unreachable!());
        let choose = choose.unwrap();
        assert_eq!(choose.mode, Mode::Choose);
        assert_eq!(choose.choices[0].key, review.repeated_comments[0].id);

        let edit = Purpose::Edit { id: review.general_comments[0].id.clone() };
        let edit = DialogInit::for_purpose(&edit, &review, || unreachable!()).unwrap();
        assert_eq!((edit.mode, edit.text.as_str(), edit.important), (Mode::Text, "Bon travail", true));

        let gone = Purpose::Edit { id: "gone".into() };
        assert!(DialogInit::for_purpose(&gone, &review, || unreachable!()).is_err());
    }

    #[test]
    fn init_is_tagged_for_the_page() {
        let json: serde_json::Value = serde_json::from_str(&DialogInit::new(Mode::Line, "s".into()).to_json()).unwrap();
        assert_eq!((json["type"].as_str(), json["mode"].as_str()), (Some("init"), Some("line")));
        assert!(json["choicesTitle"].is_string());
    }
}
