//! Code Review Report for OpenIDEA.
//!
//! A port of the IntelliJ plugin of this repository (`../src`), sharing its
//! `.review.json` format and its HTML report. See `openidea/README.md` for
//! building, installing and the design notes.
//!
//! Plain Rust, tested without an IDE:
//! - `model`: the review and its operations (port of `app/model/*.kt`);
//! - `json`: `.review.json`, in the IntelliJ plugin's exact format;
//! - `context`: the selected lines and their snippet (`LineContextExtractor.kt`);
//! - `report`: the HTML report (`HtmlReviewBuilderV2.kt`), CSS/JS in `report/`;
//! - `preview`: the tool window's HTML (tool mode of `HtmlReviewBuilder.kt`);
//! - `dialogs`: what each dialog is for and shows, and its messages;
//! - `text`: Kotlin's `trimMargin`/`trimIndent`, reproduced exactly.
//!
//! The OpenIDEA side: `ide` (review file I/O, gutter icons, editor markers,
//! settings) and the plugin entry points below (commands, views, events,
//! gutter actions).

mod context;
mod dialogs;
pub mod ide;
pub mod json;
mod model;
mod preview;
mod report;
mod text;

#[cfg(test)]
mod intellij_parity;
#[cfg(test)]
mod manifest;

pub use model::Review;

use dialogs::{Answer, DialogId, DialogInit, PageMessage, Pending, Purpose};
use ide::{REVIEW_VIEW, command, warn};
use model::LineContext;
use openidea_plugin::language_features::{Document, GutterAction, LanguageFeatures};
use openidea_plugin::views::{Body, View, ViewEvent, Viewport, Views};
use openidea_plugin::{Context, Error, Event, EventKind, Invocation, Plugin, Project, host, register_plugin};
use preview::PreviewAction;
use std::collections::HashMap;

#[derive(Default)]
pub struct CodeReviewPlugin {
    /// The last review read or written, by project root: what the gutter,
    /// the editor markers and the tool window show.
    reviews: HashMap<String, Review>,
    /// The comment the tool window highlights.
    selected: Option<String>,
}

/// A project with its root.
fn with_root(project: Project) -> Option<(Project, String)> {
    let root = project.root().ok()?;
    Some((project, root))
}

/// The open project containing `path` (absolute), with its root.
fn project_at(path: &str) -> Option<(Project, String)> {
    host::project_of(path).and_then(with_root)
}

/// The project of an invocation, with its root.
fn project_of(ctx: &Invocation) -> Result<(Project, String), Error> {
    let project = ctx.project().ok_or_else(|| Error::Invalid("Open a project to review it.".into()))?;
    let root = project.root()?;
    Ok((project, root))
}

impl CodeReviewPlugin {
    /// The review of a project: the cached one, else read from disk.
    fn review(&mut self, project: &Project, root: &str) -> Result<&Review, Error> {
        if !self.reviews.contains_key(root) {
            self.reviews.insert(root.to_string(), ide::load_review(project)?);
        }
        Ok(&self.reviews[root])
    }

    /// Keeps `review` as the project's review and updates what shows it:
    /// editor markers (cleared on the files only the previous one marked) and
    /// the tool window.
    fn store(&mut self, project: &Project, root: &str, review: Review) {
        let previous = self.reviews.insert(root.to_string(), review).map(|r| r.commented_files()).unwrap_or_default();
        ide::decorate(project, root, &self.reviews[root], &previous);
        host::refresh_view(REVIEW_VIEW);
    }

    /// Reads the review from disk and shows it, unless it is what is shown
    /// (our own writes come back as file changes).
    fn reload(&mut self, project: &Project, root: &str) {
        match ide::load_review(project) {
            Ok(review) if self.reviews.get(root) != Some(&review) => self.store(project, root, review),
            Ok(_) => {}
            Err(e) => warn(&format!("cannot read the review of {root}"), e),
        }
    }

    /// Changes the review on disk: re-read first, so changes made elsewhere
    /// (another window, the IntelliJ plugin, git) are not overwritten.
    fn change(&mut self, project: &Project, root: &str, change: impl FnOnce(&mut Review)) -> Result<(), Error> {
        let mut review = ide::load_review(project)?;
        change(&mut review);
        ide::save_review(project, &review)?;
        self.store(project, root, review);
        Ok(())
    }

    /// The commented lines of the focused editor.
    fn selected_context(ctx: &Invocation, root: &str) -> Result<LineContext, Error> {
        let editor = ctx.editor().ok_or_else(|| Error::Invalid("Open a file to comment its lines.".into()))?;
        let path = editor.path();
        let relative = context::relative_path(root, &path)
            .ok_or_else(|| Error::Invalid(format!("{path} is not in the project.")))?;
        let document = editor.document()?;
        let selection = editor.selections()?.into_iter().next().unwrap_or_default();
        Ok(context::extract(&relative, &document.text, selection.start.line, selection.end.line))
    }

    /// What the dialog for `pending` shows.
    fn dialog_init(&mut self, project: &Project, pending: &Pending) -> Result<DialogInit, Error> {
        let review = self.review(project, &pending.project_root)?;
        DialogInit::for_purpose(&pending.purpose, review, ide::predefined_comments).map_err(Error::NotFound)
    }

    fn open_dialog(&mut self, project: &Project, root: String, purpose: Purpose) -> Result<(), Error> {
        let pending = Pending { project_root: root, purpose };
        let dialog = pending.purpose.dialog();
        // Checked first: a dialog that can't show its content does not open.
        let init = self.dialog_init(project, &pending)?;
        let state = serde_json::to_string(&pending).expect("pending dialogs serialise");
        host::storage::set(&dialog.storage_key(), &state)?;
        host::reveal_view(dialog.as_str())?;
        // A dialog that is already open does not load again, so it gets the new
        // content now. A page still loading misses it and asks with `ready`.
        let _ = host::post_view_message(dialog.as_str(), &init.to_json());
        Ok(())
    }

    /// What `dialog` is open for; `None` once it was submitted or closed.
    fn pending(dialog: DialogId) -> Result<Option<Pending>, Error> {
        let Some(state) = host::storage::get(&dialog.storage_key())? else { return Ok(None) };
        serde_json::from_str(&state).map(Some).map_err(|e| Error::Failed(format!("dialog state: {e}")))
    }

    /// The project a dialog was opened for.
    fn dialog_project(ctx: &Invocation, pending: &Pending) -> Result<Project, Error> {
        ctx.project()
            .filter(|p| p.root().is_ok_and(|root| root == pending.project_root))
            .or_else(|| host::project_of(&pending.project_root))
            .ok_or_else(|| Error::NotFound(format!("project {} is closed", pending.project_root)))
    }

    fn handle_dialog(&mut self, dialog: DialogId, event: ViewEvent, ctx: &Invocation) -> Result<(), Error> {
        if event.closed() {
            return host::storage::delete(&dialog.storage_key());
        }
        let ViewEvent::Message(message) = event else { return Ok(()) };
        let message: PageMessage =
            serde_json::from_str(&message).map_err(|e| Error::Invalid(format!("dialog message: {e}")))?;
        let Some(pending) = Self::pending(dialog)? else {
            return match message {
                PageMessage::Submit(answer) if !answer.text.trim().is_empty() => {
                    Err(Error::NotFound(format!("This dialog expired; your comment was not saved: {}", answer.text)))
                }
                _ => Ok(()),
            };
        };
        let project = Self::dialog_project(ctx, &pending)?;
        match message {
            PageMessage::Ready => {
                host::post_view_message(dialog.as_str(), &self.dialog_init(&project, &pending)?.to_json())
            }
            PageMessage::Submit(answer) => {
                host::storage::delete(&dialog.storage_key())?;
                self.submit(&project, &pending.project_root, pending.purpose, answer)
            }
        }
    }

    fn submit(&mut self, project: &Project, root: &str, purpose: Purpose, answer: Answer) -> Result<(), Error> {
        let Answer { text, important, choice } = answer;
        let blank = text.trim().is_empty();
        match purpose {
            Purpose::Line { context } if !blank => {
                self.change(project, root, |r| r.add_line_comment(&text, important, context))
            }
            Purpose::Repeated { context } => match choice {
                Some(id) => self.change(project, root, |r| r.add_example(&id, context)),
                None => Ok(()),
            },
            Purpose::General if !blank => self.change(project, root, |r| r.add_general_comment(&text, important)),
            Purpose::Edit { id } if !blank => self.change(project, root, |r| r.edit_comment(&id, &text, important)),
            _ => Ok(()),
        }
    }

    fn handle_preview(&mut self, action: PreviewAction, ctx: &Invocation) -> Result<(), Error> {
        let (project, root) = project_of(ctx)?;
        match action {
            PreviewAction::Repeated { id } => self.change(&project, &root, |r| r.make_comment_repeated(&id)),
            PreviewAction::Unrepeated { id } => self.change(&project, &root, |r| r.make_comment_unrepeated(&id)),
            PreviewAction::UnrepeatedOnce { id, example } => {
                self.change(&project, &root, |r| r.make_example_unrepeated(&id, &example))
            }
            PreviewAction::Remove { id } => self.change(&project, &root, |r| r.remove_by_id(&id)),
            PreviewAction::RemoveExample { id, example } => {
                self.change(&project, &root, |r| r.remove_example(&id, &example))
            }
            PreviewAction::Edit { id } => self.open_dialog(&project, root, Purpose::Edit { id }),
            PreviewAction::Goto { file, line } => {
                host::open_location(&context::absolute_path(&root, &file), line.saturating_sub(1), 0)
            }
        }
    }

    fn generate_report(&mut self, project: &Project, root: &str) -> Result<Option<String>, Error> {
        let review = ide::load_review(project)?;
        let now =
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or_default();
        let html = report::build(context::project_name(root), &review, &report::format_utc(now));
        project.write_file(report::REPORT_PATH, &html)?;
        Ok(Some(format!("Report written to {}", report::REPORT_PATH)))
    }
}

impl Plugin for CodeReviewPlugin {
    fn activate(&mut self, _ctx: &Context) -> Result<(), Error> {
        // An idle instance's markers outlive it; this one doesn't know them.
        ide::clear_markers();
        host::subscribe_paths("files-changed", &[json::REVIEW_FILE])?;
        host::subscribe(EventKind::FileOpened)?;
        host::subscribe(EventKind::ProjectClosed)?;
        // Mark the commented lines of the projects already open.
        for (project, root) in host::projects().unwrap_or_default().into_iter().filter_map(with_root) {
            self.reload(&project, &root);
        }
        Ok(())
    }

    fn run_command(&mut self, id: &str, ctx: &Invocation, arg: Option<&str>) -> Result<Option<String>, Error> {
        let (project, root) = project_of(ctx)?;
        match id {
            command::ADD_LINE_COMMENT => {
                let context = Self::selected_context(ctx, &root)?;
                self.open_dialog(&project, root, Purpose::Line { context })?;
            }
            command::ADD_REPEATED_COMMENT => {
                if self.review(&project, &root)?.repeated_comments.is_empty() {
                    return Ok(Some(
                        "There is no repeated comment yet: mark a comment as repeated in the review tool window first."
                            .into(),
                    ));
                }
                let context = Self::selected_context(ctx, &root)?;
                self.open_dialog(&project, root, Purpose::Repeated { context })?;
            }
            command::ADD_GENERAL_COMMENT => self.open_dialog(&project, root, Purpose::General)?,
            command::EDIT_COMMENT => {
                let id = arg.ok_or_else(|| Error::Invalid("which comment?".into()))?.to_string();
                self.open_dialog(&project, root, Purpose::Edit { id })?;
            }
            command::GENERATE_REPORT => return self.generate_report(&project, &root),
            command::SHOW_REVIEW => host::reveal_view(REVIEW_VIEW)?,
            command::SHOW_COMMENT => {
                self.selected = arg.map(str::to_string);
                host::reveal_view(REVIEW_VIEW)?;
                host::refresh_view(REVIEW_VIEW);
            }
            _ => return Err(Error::NotFound(format!("command {id}"))),
        }
        Ok(None)
    }

    fn handle_events(&mut self, events: &[Event], _ctx: &Invocation) {
        for event in events {
            match event {
                Event::FilesChanged(changed) => {
                    // `project` is optional in the API (1.18+): fall back to
                    // the project of a changed path.
                    let found = match &changed.project {
                        Some(root) => project_at(root),
                        None => {
                            let mut paths = changed.created.iter().chain(&changed.modified).chain(&changed.removed);
                            paths.find_map(|p| project_at(p))
                        }
                    };
                    if let Some((project, root)) = found {
                        self.reload(&project, &root);
                    }
                }
                // Mark the project's commented files, the opened one included.
                Event::FileOpened(path) => {
                    if let Some((project, root)) = project_at(path) {
                        match self.review(&project, &root) {
                            Ok(review) => ide::decorate(&project, &root, review, &[]),
                            Err(e) => warn(&format!("cannot read the review of {root}"), e),
                        }
                    }
                }
                Event::ProjectClosed(root) => {
                    self.reviews.remove(root);
                }
                _ => {}
            }
        }
    }
}

impl Views for CodeReviewPlugin {
    fn render(&mut self, view: &str, _viewport: Option<Viewport>, ctx: &Invocation) -> Result<View, Error> {
        if view != REVIEW_VIEW {
            return Ok(View::new(Body::Message(String::new())));
        }
        let Ok((project, root)) = project_of(ctx) else {
            return Ok(View::new(Body::Message("Open a project to review it.".into())));
        };
        let selected = self.selected.clone();
        let review = self.review(&project, &root)?;
        Ok(View::new(Body::Html(preview::build(context::project_name(&root), review, selected.as_deref()))))
    }

    fn handle(&mut self, view: &str, event: ViewEvent, ctx: &Invocation) -> Result<(), Error> {
        if let Some(dialog) = DialogId::from_view(view) {
            return self.handle_dialog(dialog, event, ctx);
        }
        match event {
            ViewEvent::Message(message) if view == REVIEW_VIEW => {
                let action = serde_json::from_str(&message).map_err(|e| Error::Invalid(format!("preview: {e}")))?;
                self.handle_preview(action, ctx)
            }
            _ => Ok(()),
        }
    }
}

impl LanguageFeatures for CodeReviewPlugin {
    fn gutter_actions(&mut self, doc: &Document) -> Vec<GutterAction> {
        let project = host::invoking_project().or_else(|| host::project_of(&doc.path));
        let Some((project, root)) = project.and_then(with_root) else { return Vec::new() };
        let Some(relative) = context::relative_path(&root, &doc.path) else { return Vec::new() };
        match self.review(&project, &root) {
            Ok(review) => ide::gutter_actions(review, &relative, &doc.text),
            Err(e) => {
                warn(&format!("cannot read the review of {root}"), e);
                Vec::new()
            }
        }
    }
}

register_plugin!(CodeReviewPlugin, views, language_features);
