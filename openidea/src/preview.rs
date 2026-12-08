//! The review preview of the tool window: a port of the "tool mode" of
//! `HtmlReviewBuilder.kt` (`HtmlReviewGenerator.generateForTools`).
//!
//! It is an `html` view body: a sandboxed frame whose links post a JSON
//! [`PreviewAction`] to the plugin (`openidea.postMessage`) instead of the
//! `command:args` URLs the IntelliJ tool window intercepts.

use crate::model::{ContextId, LineComment, LineContext, Review};
use crate::text::escape_html as esc;
use serde::{Deserialize, Serialize};

/// What a link of the preview asks the plugin to do.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "camelCase")]
pub enum PreviewAction {
    /// Turn a line comment into an example of a repeated comment.
    Repeated {
        id: String,
    },
    /// Turn every example of a repeated comment back into line comments.
    Unrepeated {
        id: String,
    },
    /// Turn one example back into a line comment.
    UnrepeatedOnce {
        id: String,
        example: ContextId,
    },
    Remove {
        id: String,
    },
    RemoveExample {
        id: String,
        example: ContextId,
    },
    Edit {
        id: String,
    },
    /// Open a file at a 1-based line.
    Goto {
        file: String,
        line: u32,
    },
}

/// `action` as the value of a link's `data-msg` attribute, which the page's
/// script posts to the plugin.
fn data_msg(action: &PreviewAction) -> String {
    esc(&serde_json::to_string(action).expect("actions serialise")).replace('\'', "&#39;")
}

fn link(label: &str, action: &PreviewAction) -> String {
    format!("[<a href='#' data-msg='{}'>{label}</a>]", data_msg(action))
}

/// A link to the code of `context`; `html` is its (escaped) content.
fn goto(html: &str, context: &LineContext, selected: bool) -> String {
    let message = data_msg(&PreviewAction::Goto { file: context.file_path.clone(), line: context.line_start });
    let class = if selected { " class='selected'" } else { "" };
    format!("<a href='#' data-msg='{message}'{class}>{html}</a>")
}

fn important(is_important: bool) -> &'static str {
    if is_important { "&nbsp;(!!)" } else { "" }
}

/// The preview of `review`, with `selected` (a comment id) highlighted and
/// scrolled into view.
pub fn build(project_name: &str, review: &Review, selected: Option<&str>) -> String {
    let mut body = format!("<h1>Revue : {}</h1>\n", esc(project_name));
    if review.is_empty() {
        body.push_str(
            "<p class='hint'>No comments yet. Use <b>Tools › Code Review</b> (or the editor's context menu) \
             to comment the selected lines.</p>\n",
        );
    }

    if !review.general_comments.is_empty() {
        body.push_str("<div id='general-comments'>\n<h2>Commentaires g&eacute;n&eacute;raux</h2>\n<ul>\n");
        for c in &review.general_comments {
            body.push_str(&format!(
                "<li>{} {} <span class='{}'>{}</span>{}</li>\n",
                link("Edit", &PreviewAction::Edit { id: c.id.clone() }),
                link("Delete", &PreviewAction::Remove { id: c.id.clone() }),
                if selected == Some(c.id.as_str()) { "selected" } else { "" },
                esc(&c.comment),
                important(c.is_important),
            ));
        }
        body.push_str("</ul>\n</div>\n");
    }

    if !review.repeated_comments.is_empty() {
        body.push_str("<div id='repeated-comments'>\n<h2>Commentaires r&eacute;currents</h2>\n<ul>\n");
        for r in &review.repeated_comments {
            let class = if selected == Some(r.id.as_str()) { "selected" } else { "" };
            body.push_str(&format!(
                "<li class='repeated-comment'>{} {} {} <span class='{class}'>{}</span>\n<ul>\n",
                link("Unrepeated", &PreviewAction::Unrepeated { id: r.id.clone() }),
                link("Edit", &PreviewAction::Edit { id: r.id.clone() }),
                link("Delete", &PreviewAction::Remove { id: r.id.clone() }),
                esc(&r.comment),
            ));
            let mut examples: Vec<&LineContext> = r.examples.iter().collect();
            examples.sort_by(|a, b| a.file_name().cmp(b.file_name()).then(a.line_start.cmp(&b.line_start)));
            for e in examples {
                let text = format!("{}:{}", esc(e.file_name()), e.line_range());
                body.push_str(&format!(
                    "<li>{} {} {}{}</li>\n",
                    link("Unrepeated", &PreviewAction::UnrepeatedOnce { id: r.id.clone(), example: e.id() }),
                    link("Delete", &PreviewAction::RemoveExample { id: r.id.clone(), example: e.id() }),
                    goto(&text, e, false),
                    important(r.is_important),
                ));
            }
            body.push_str("</ul>\n</li>\n");
        }
        body.push_str("</ul>\n</div>\n");
    }

    if !review.line_comments.is_empty() {
        body.push_str("<div id='file-reviews'>\n");
        let mut files: Vec<(&str, Vec<&LineComment>)> = Vec::new();
        for c in &review.line_comments {
            match files.iter_mut().find(|(name, _)| *name == c.context.file_name()) {
                Some((_, comments)) => comments.push(c),
                None => files.push((c.context.file_name(), vec![c])),
            }
        }
        for (name, mut comments) in files {
            comments.sort_by_key(|c| c.context.line_start);
            body.push_str(&format!("<div class='file-comments'>\n<h3>{}</h3>\n<ul>\n", esc(name)));
            for c in comments {
                body.push_str(&format!(
                    "<li>{} {} {} {}{}</li>\n",
                    link("Repeated", &PreviewAction::Repeated { id: c.id.clone() }),
                    link("Edit", &PreviewAction::Edit { id: c.id.clone() }),
                    link("Delete", &PreviewAction::Remove { id: c.id.clone() }),
                    goto(&esc(&c.comment), &c.context, selected == Some(c.id.as_str())),
                    important(c.is_important),
                ));
            }
            body.push_str("</ul>\n</div>\n");
        }
        body.push_str("</div>\n");
    }

    format!(
        "<!DOCTYPE html>\n<html>\n<head>\n<meta charset='UTF-8'>\n<style>{STYLE}</style>\n</head>\n<body>\n{body}<script>{SCRIPT}</script>\n</body>\n</html>"
    )
}

/// Follows the IDE theme through the frame's `--openidea-*` variables.
const STYLE: &str = r#"
body { color: var(--openidea-fg); font-family: var(--openidea-font-ui); font-size: var(--openidea-font-size); margin: 8px 12px; }
h1 { font-size: 1.25em; }
h2 { font-size: 1.1em; margin-top: 1.2em; }
h3 { color: var(--openidea-warning); font-size: 1.05em; font-weight: bold; margin-bottom: 0.3em; }
ul { margin: 0.2em 0 0.2em 0; padding-left: 25px; }
li { margin: 2px 0; }
a { color: var(--openidea-fg); text-decoration: none; }
a:hover { text-decoration: underline; }
.selected { background-color: rgba(255, 200, 0, 0.2); }
.hint { color: var(--openidea-fg-muted); font-style: italic; }
"#;

/// Sends the clicked link's message to the plugin; scrolls to the selection.
const SCRIPT: &str = r#"
document.addEventListener('click', function (event) {
  var link = event.target.closest('a[data-msg]');
  if (!link) { return; }
  event.preventDefault();
  openidea.postMessage(link.getAttribute('data-msg'));
});
var selected = document.querySelector('.selected');
if (selected) { selected.scrollIntoView({ block: 'center' }); }
"#;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::tests::{context, repeated};

    fn message_of(html: &str, label: &str) -> PreviewAction {
        let at = html.find(&format!(">{label}</a>")).unwrap();
        let start = html[..at].rfind("data-msg='").unwrap() + "data-msg='".len();
        let end = start + html[start..].find('\'').unwrap();
        let json = html[start..end].replace("&quot;", "\"").replace("&#39;", "'").replace("&amp;", "&");
        serde_json::from_str(&json).unwrap()
    }

    #[test]
    fn links_post_actions_the_plugin_understands() {
        let mut review = Review::new();
        review.repeated_comments.push(repeated("it's <dup>", true, vec![context("/src/it's.java", 3, 4)]));
        let id = review.repeated_comments[0].id.clone();

        let html = build("p", &review, Some(&id));

        assert_eq!(message_of(&html, "it's.java:3-4"), PreviewAction::Goto { file: "/src/it's.java".into(), line: 3 });
        assert_eq!(message_of(&html, "Unrepeated"), PreviewAction::Unrepeated { id });
        assert!(html.contains("<span class='selected'>it's &lt;dup&gt;</span>"));
        assert!(html.contains("&nbsp;(!!)"));
    }

    #[test]
    fn line_comments_link_to_their_line() {
        let mut review = Review::new();
        review.add_line_comment("Nom", false, context("/src/A.java", 7, 7));
        let id = review.line_comments[0].id.clone();

        let html = build("p", &review, None);

        assert_eq!(message_of(&html, "Nom"), PreviewAction::Goto { file: "/src/A.java".into(), line: 7 });
        assert_eq!(message_of(&html, "Repeated"), PreviewAction::Repeated { id });
    }

    #[test]
    fn empty_review_shows_a_hint() {
        assert!(build("p", &Review::new(), None).contains("No comments yet"));
    }
}
