//! Code Review Report for OpenIDEA.
//!
//! A port of the IntelliJ plugin of this repository (`../src`), sharing its
//! `.review.json` format and its HTML report. The crate is split in two:
//!
//! - plain Rust, tested with `cargo test`: the review ([`model`]), its file
//!   ([`json`]), comment contexts ([`context`]), the report ([`report`]), the
//!   tool window preview ([`preview`]) and the dialog protocol ([`dialogs`]);
//! - the OpenIDEA side: [`ide`] (review file, markers, settings) and the
//!   plugin entry points below (commands, views, events, gutter actions).
//!
//! See `openidea/README.md` for building, installing and the design notes.

pub mod context;
pub mod dialogs;
pub mod ide;
pub mod json;
pub mod model;
pub mod preview;
pub mod report;
pub mod text;

use dialogs::{Choice, DialogId, DialogInit, Mode, PageMessage, Pending, Purpose};
use ide::{REVIEW_VIEW, command};
use model::{IdGenerator, LineComment, LineContext, Review, UuidGenerator};
use openidea_plugin::language_features::{Document, GutterAction, LanguageFeatures};
use openidea_plugin::views::{Body, View, ViewEvent, Viewport, Views};
use openidea_plugin::{Context, Error, Event, EventKind, Invocation, LogLevel, Plugin, Project, host, register_plugin};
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

fn no_project() -> Error {
    Error::Invalid("Open a project to review it.".into())
}

fn project_of(ctx: &Invocation) -> Result<(Project, String), Error> {
    let project = ctx.project().ok_or_else(no_project)?;
    let root = ide::root_of(&project)?;
    Ok((project, root))
}

impl CodeReviewPlugin {
    /// The review of a project, read once and then kept up to date.
    fn review(&mut self, project: &Project, root: &str) -> Result<&Review, Error> {
        if !self.reviews.contains_key(root) {
            let review = ide::load_review(project)?;
            self.store(project, root, review);
        }
        Ok(&self.reviews[root])
    }

    /// Changes the review on disk: re-read first, so changes made elsewhere
    /// (another window, the IntelliJ plugin, git) are not overwritten.
    fn change(
        &mut self,
        project: &Project,
        root: &str,
        change: impl FnOnce(&mut Review, &mut dyn IdGenerator),
    ) -> Result<(), Error> {
        let mut review = ide::load_review(project)?;
        change(&mut review, &mut UuidGenerator);
        ide::save_review(project, &review)?;
        self.store(project, root, review);
        Ok(())
    }

    /// Reloads a review changed on disk.
    fn reload(&mut self, project: &Project, root: &str) {
        match ide::load_review(project) {
            Ok(review) => self.store(project, root, review),
            Err(e) => host::log(LogLevel::Warn, &format!("cannot reload the review of {root}: {e}")),
        }
    }

    /// Keeps `review` as the project's current review and updates what shows
    /// it: editor markers (cleared on the files the previous one marked) and
    /// the tool window.
    fn store(&mut self, project: &Project, root: &str, review: Review) {
        let previous = self.reviews.insert(root.to_string(), review).map(|r| r.commented_files()).unwrap_or_default();
        ide::decorate(project, root, &self.reviews[root], &previous);
        host::refresh_view(REVIEW_VIEW);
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

    fn open_dialog(&mut self, dialog: DialogId, pending: Pending) -> Result<(), Error> {
        // Checked first: a dialog that can't show its content does not open.
        let init = self.dialog_init(&pending)?;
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
            .filter(|p| ide::root_of(p).is_ok_and(|root| root == pending.project_root))
            .or_else(|| host::project_of(&pending.project_root))
            .ok_or_else(|| Error::NotFound(format!("project {} is closed", pending.project_root)))
    }

    fn dialog_init(&self, pending: &Pending) -> Result<DialogInit, Error> {
        Ok(match &pending.purpose {
            Purpose::LineComment { context } => {
                let context = LineContext::from(context.clone());
                let mut init = DialogInit::new(
                    Mode::Line,
                    format!("Adding line comment for {}:{}", context.file_name(), context.line_range()),
                );
                init.choices_title = "Predefined comments".into();
                init.choices = ide::predefined_comments()
                    .into_iter()
                    .map(|comment| Choice { key: comment.clone(), label: comment })
                    .collect();
                init
            }
            Purpose::RepeatedComment { context } => {
                let context = LineContext::from(context.clone());
                let mut init = DialogInit::new(
                    Mode::Choose,
                    format!("Add {}:{} to one of these repeated comments", context.file_name(), context.line_range()),
                );
                init.choices_title = "Repeated comments".into();
                if let Some(review) = self.reviews.get(&pending.project_root) {
                    init.choices = review
                        .repeated_comments
                        .iter()
                        .map(|r| Choice { key: r.id.clone(), label: r.comment.clone() })
                        .collect();
                }
                init
            }
            Purpose::GeneralComment => DialogInit::new(Mode::Text, "Add a general comment".into()),
            Purpose::EditComment { id } => {
                let comment = self
                    .reviews
                    .get(&pending.project_root)
                    .and_then(|r| r.comment(id))
                    .ok_or_else(|| Error::NotFound("the comment was deleted".into()))?;
                let mut init = DialogInit::new(Mode::Text, "Edit the comment below".into());
                init.text = comment.text;
                init.important = comment.is_important;
                init
            }
        })
    }

    fn handle_dialog(&mut self, dialog: DialogId, event: ViewEvent, ctx: &Invocation) -> Result<(), Error> {
        if event.closed() {
            return host::storage::delete(&dialog.storage_key());
        }
        let ViewEvent::Message(message) = event else { return Ok(()) };
        let message: PageMessage =
            serde_json::from_str(&message).map_err(|e| Error::Invalid(format!("dialog message: {e}")))?;
        let pending = match (Self::pending(dialog)?, &message) {
            (Some(pending), _) => pending,
            (None, PageMessage::Submit { text, .. }) if !text.trim().is_empty() => {
                return Err(Error::NotFound(format!("This dialog expired; your comment was not saved: {text}")));
            }
            (None, _) => return Ok(()),
        };
        let project = Self::dialog_project(ctx, &pending)?;
        let root = pending.project_root.clone();
        self.review(&project, &root)?;
        match message {
            PageMessage::Ready => host::post_view_message(dialog.as_str(), &self.dialog_init(&pending)?.to_json()),
            PageMessage::Submit { text, important, choice } => {
                host::storage::delete(&dialog.storage_key())?;
                self.submit(&project, &root, pending.purpose, text, important, choice)
            }
        }
    }

    fn submit(
        &mut self,
        project: &Project,
        root: &str,
        purpose: Purpose,
        text: String,
        important: bool,
        choice: Option<String>,
    ) -> Result<(), Error> {
        let blank = text.trim().is_empty();
        match purpose {
            Purpose::LineComment { context } if !blank => self.change(project, root, |review, ids| {
                review.add_line_comment(LineComment {
                    id: ids.next_id(),
                    comment: text,
                    is_important: important,
                    context: context.into(),
                })
            }),
            Purpose::RepeatedComment { context } => match choice {
                Some(id) => self.change(project, root, |review, _| review.add_example(&id, context.into())),
                None => Ok(()),
            },
            Purpose::GeneralComment if !blank => {
                self.change(project, root, |review, ids| review.add_general_comment(ids, &text, important))
            }
            Purpose::EditComment { id } if !blank => {
                self.change(project, root, |review, _| review.edit_comment(&id, &text, important))
            }
            _ => Ok(()),
        }
    }

    fn handle_preview(&mut self, action: PreviewAction, ctx: &Invocation) -> Result<(), Error> {
        let (project, root) = project_of(ctx)?;
        match action {
            PreviewAction::Repeated { id } => self.change(&project, &root, |r, ids| r.make_comment_repeated(ids, &id)),
            PreviewAction::Unrepeated { id } => {
                self.change(&project, &root, |r, ids| r.make_comment_unrepeated(ids, &id))
            }
            PreviewAction::UnrepeatedOnce { id, example } => {
                self.change(&project, &root, |r, ids| r.make_example_unrepeated(ids, &id, &example))
            }
            PreviewAction::Remove { id } => self.change(&project, &root, |r, _| r.remove_by_id(&id)),
            PreviewAction::RemoveExample { id, example } => {
                self.change(&project, &root, |r, _| r.remove_example(&id, &example))
            }
            PreviewAction::Edit { id } => self.edit(root, id),
            PreviewAction::Goto { file, line } => {
                host::open_location(&context::absolute_path(&root, &file), line.saturating_sub(1), 0)
            }
        }
    }

    fn edit(&mut self, root: String, id: String) -> Result<(), Error> {
        self.open_dialog(DialogId::EditComment, Pending { project_root: root, purpose: Purpose::EditComment { id } })
    }

    fn generate_report(&mut self, project: &Project, root: &str) -> Result<Option<String>, Error> {
        let review = ide::load_review(project)?;
        let now =
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or_default();
        let html = report::build(&ide::project_name(root), &review, &report::format_utc(now));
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
        for project in host::projects().unwrap_or_default() {
            if let Ok(root) = ide::root_of(&project) {
                let _ = self.review(&project, &root);
            }
        }
        Ok(())
    }

    fn run_command(&mut self, id: &str, ctx: &Invocation, arg: Option<&str>) -> Result<Option<String>, Error> {
        let (project, root) = project_of(ctx)?;
        self.review(&project, &root)?;
        match id {
            command::ADD_LINE_COMMENT => {
                let context = Self::selected_context(ctx, &root)?;
                let purpose = Purpose::LineComment { context: (&context).into() };
                self.open_dialog(DialogId::LineComment, Pending { project_root: root, purpose })?;
            }
            command::ADD_REPEATED_COMMENT => {
                if self.reviews[&root].repeated_comments.is_empty() {
                    return Ok(Some(
                        "There is no repeated comment yet: mark a comment as repeated in the review tool window first."
                            .into(),
                    ));
                }
                let context = Self::selected_context(ctx, &root)?;
                let purpose = Purpose::RepeatedComment { context: (&context).into() };
                self.open_dialog(DialogId::RepeatedComment, Pending { project_root: root, purpose })?;
            }
            command::ADD_GENERAL_COMMENT => {
                let pending = Pending { project_root: root, purpose: Purpose::GeneralComment };
                self.open_dialog(DialogId::GeneralComment, pending)?;
            }
            command::EDIT_COMMENT => {
                let id = arg.ok_or_else(|| Error::Invalid("which comment?".into()))?;
                self.edit(root, id.to_string())?;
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
                    let project = match &changed.project {
                        Some(root) => host::project_of(root),
                        None => changed
                            .created
                            .iter()
                            .chain(&changed.modified)
                            .chain(&changed.removed)
                            .find_map(|p| host::project_of(p)),
                    };
                    if let Some(project) = project
                        && let Ok(root) = ide::root_of(&project)
                    {
                        self.reload(&project, &root);
                    }
                }
                Event::FileOpened(path) => {
                    if let Some(project) = host::project_of(path)
                        && let Ok(root) = ide::root_of(&project)
                    {
                        let _ = self.review(&project, &root);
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
        Ok(View::new(Body::Html(preview::build(&ide::project_name(&root), review, selected.as_deref()))))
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
        let Some(project) = host::invoking_project().or_else(|| host::project_of(&doc.path)) else {
            return Vec::new();
        };
        let Ok(root) = ide::root_of(&project) else { return Vec::new() };
        let Some(relative) = context::relative_path(&root, &doc.path) else { return Vec::new() };
        match self.review(&project, &root) {
            Ok(review) => ide::gutter_actions(review, &relative, &doc.text),
            Err(_) => Vec::new(),
        }
    }
}

register_plugin!(CodeReviewPlugin, views, language_features);
