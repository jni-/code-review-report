//! The review and its operations: a port of `app/model/*.kt`.
//!
//! Pure domain logic with no IDE dependency. File paths are kept in the form
//! `.review.json` stores them: relative to the project root, with a leading
//! `/` (`/src/main/java/Foo.java`). Operations on an id that doesn't exist
//! change nothing, as in Kotlin.

use serde::{Deserialize, Serialize};

/// Lines of code kept above and below a comment in its snippet.
pub const SNIPPET_RANGE_AROUND: u32 = 10;

/// A new comment or review id: a random UUID, as the IntelliJ plugin makes.
fn new_id() -> String {
    uuid::Uuid::new_v4().to_string()
}

/// Where a line comment points: a file and a 1-based, inclusive line range.
/// (Serialised only into the plugin's own storage; `.review.json` has its
/// own format, in `json.rs`.)
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LineContext {
    /// Project-relative path with a leading `/`.
    pub file_path: String,
    pub line_start: u32,
    pub line_end: u32,
    pub snippet: String,
}

impl LineContext {
    /// `12` or `12-15`.
    pub fn line_range(&self) -> String {
        if self.line_start != self.line_end {
            format!("{}-{}", self.line_start, self.line_end)
        } else {
            self.line_start.to_string()
        }
    }

    /// The file name without its directory (`VirtualFile.name`).
    pub fn file_name(&self) -> &str {
        self.file_path.rsplit_once('/').map_or(&self.file_path, |(_, name)| name)
    }

    /// The text after the last `.` of the file name (`VirtualFile.extension`).
    pub fn extension(&self) -> Option<&str> {
        self.file_name().rsplit_once('.').map(|(_, extension)| extension)
    }

    pub fn id(&self) -> ContextId {
        ContextId { file: self.file_path.clone(), start: self.line_start, end: self.line_end }
    }

    fn has(&self, id: &ContextId) -> bool {
        self.file_path == id.file && self.line_start == id.start && self.line_end == id.end
    }
}

/// Identifies an example of a repeated comment (file and line range), without
/// its snippet: what the tool window's links carry.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContextId {
    pub file: String,
    pub start: u32,
    pub end: u32,
}

/// A comment's text and importance, as the edit dialog shows them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EditableComment {
    pub text: String,
    pub is_important: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GeneralComment {
    pub id: String,
    pub comment: String,
    pub is_important: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LineComment {
    pub id: String,
    pub comment: String,
    pub is_important: bool,
    pub context: LineContext,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RepeatedComment {
    pub id: String,
    pub comment: String,
    pub is_important: bool,
    pub examples: Vec<LineContext>,
}

/// A comment shown on a line of a file: a line comment, or an example of a
/// repeated comment (`id` is then the repeated comment's).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CommentInfo<'a> {
    pub id: &'a str,
    pub comment: &'a str,
    pub context: &'a LineContext,
    pub is_example: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Review {
    pub id: String,
    pub line_comments: Vec<LineComment>,
    pub repeated_comments: Vec<RepeatedComment>,
    pub general_comments: Vec<GeneralComment>,
}

impl Default for Review {
    fn default() -> Self {
        Self::new()
    }
}

impl Review {
    pub fn new() -> Self {
        Self { id: new_id(), line_comments: Vec::new(), repeated_comments: Vec::new(), general_comments: Vec::new() }
    }

    pub fn is_empty(&self) -> bool {
        self.line_comments.is_empty() && self.repeated_comments.is_empty() && self.general_comments.is_empty()
    }

    pub fn add_line_comment(&mut self, text: &str, is_important: bool, context: LineContext) {
        self.line_comments.push(LineComment { id: new_id(), comment: text.to_string(), is_important, context });
    }

    pub fn add_general_comment(&mut self, text: &str, is_important: bool) {
        self.general_comments.push(GeneralComment { id: new_id(), comment: text.to_string(), is_important });
    }

    /// Adds an example to the repeated comment `repeated_id`.
    pub fn add_example(&mut self, repeated_id: &str, context: LineContext) {
        if let Some(repeated) = self.repeated_comments.iter_mut().find(|r| r.id == repeated_id) {
            repeated.examples.push(context);
        }
    }

    /// Comments shown on lines of `file_path` (project-relative).
    pub fn comments_for_file(&self, file_path: &str) -> Vec<CommentInfo<'_>> {
        let lines = self.line_comments.iter().filter(|c| c.context.file_path == file_path).map(|c| CommentInfo {
            id: &c.id,
            comment: &c.comment,
            context: &c.context,
            is_example: false,
        });
        let examples = self.repeated_comments.iter().flat_map(|repeated| {
            repeated.examples.iter().filter(|e| e.file_path == file_path).map(|e| CommentInfo {
                id: &repeated.id,
                comment: &repeated.comment,
                context: e,
                is_example: true,
            })
        });
        lines.chain(examples).collect()
    }

    /// Project-relative paths of every file with a comment, sorted.
    pub fn commented_files(&self) -> Vec<String> {
        let mut files: Vec<String> = self
            .line_comments
            .iter()
            .map(|c| c.context.file_path.clone())
            .chain(self.repeated_comments.iter().flat_map(|r| r.examples.iter().map(|e| e.file_path.clone())))
            .collect();
        files.sort();
        files.dedup();
        files
    }

    /// Turns a line comment into an example of the repeated comment with the
    /// same text, created if there is none (an existing one keeps its
    /// importance).
    pub fn make_comment_repeated(&mut self, id: &str) {
        let Some(index) = self.line_comments.iter().position(|c| c.id == id) else { return };
        let comment = self.line_comments.remove(index);
        match self.repeated_comments.iter_mut().find(|r| r.comment == comment.comment) {
            Some(existing) => existing.examples.push(comment.context),
            None => self.repeated_comments.push(RepeatedComment {
                id: new_id(),
                comment: comment.comment,
                is_important: comment.is_important,
                examples: vec![comment.context],
            }),
        }
    }

    /// Turns every example of a repeated comment back into line comments.
    pub fn make_comment_unrepeated(&mut self, id: &str) {
        let Some(index) = self.repeated_index(id) else { return };
        let repeated = self.repeated_comments.remove(index);
        for example in repeated.examples {
            self.add_line_comment(&repeated.comment, repeated.is_important, example);
        }
    }

    /// Turns the first example at `example` back into a line comment.
    pub fn make_example_unrepeated(&mut self, id: &str, example: &ContextId) {
        let Some(index) = self.repeated_index(id) else { return };
        let repeated = &mut self.repeated_comments[index];
        let Some(position) = repeated.examples.iter().position(|e| e.has(example)) else { return };
        let context = repeated.examples.remove(position);
        let (text, is_important) = (repeated.comment.clone(), repeated.is_important);
        self.drop_if_empty(index);
        self.add_line_comment(&text, is_important, context);
    }

    /// Removes every example at `example` (Kotlin's `removeIf`).
    pub fn remove_example(&mut self, id: &str, example: &ContextId) {
        let Some(index) = self.repeated_index(id) else { return };
        self.repeated_comments[index].examples.retain(|e| !e.has(example));
        self.drop_if_empty(index);
    }

    pub fn remove_by_id(&mut self, id: &str) {
        self.general_comments.retain(|c| c.id != id);
        self.repeated_comments.retain(|c| c.id != id);
        self.line_comments.retain(|c| c.id != id);
    }

    /// The text and importance of any comment, looked up as Kotlin's
    /// `getCommentText` does: general, then repeated, then line comments.
    pub fn comment(&self, id: &str) -> Option<EditableComment> {
        let general = self.general_comments.iter().map(|c| (&c.id, &c.comment, c.is_important));
        let repeated = self.repeated_comments.iter().map(|c| (&c.id, &c.comment, c.is_important));
        let line = self.line_comments.iter().map(|c| (&c.id, &c.comment, c.is_important));
        general
            .chain(repeated)
            .chain(line)
            .find(|(c, ..)| *c == id)
            .map(|(_, text, is_important)| EditableComment { text: text.clone(), is_important })
    }

    pub fn edit_comment(&mut self, id: &str, text: &str, is_important: bool) {
        let general = self.general_comments.iter_mut().map(|c| (&c.id, &mut c.comment, &mut c.is_important));
        let repeated = self.repeated_comments.iter_mut().map(|c| (&c.id, &mut c.comment, &mut c.is_important));
        let line = self.line_comments.iter_mut().map(|c| (&c.id, &mut c.comment, &mut c.is_important));
        for (_, comment, important) in general.chain(repeated).chain(line).filter(|(c, ..)| *c == id) {
            *comment = text.to_string();
            *important = is_important;
        }
    }

    fn repeated_index(&self, id: &str) -> Option<usize> {
        self.repeated_comments.iter().position(|r| r.id == id)
    }

    /// A repeated comment without examples is removed.
    fn drop_if_empty(&mut self, index: usize) {
        if self.repeated_comments[index].examples.is_empty() {
            self.repeated_comments.remove(index);
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub fn context(file: &str, start: u32, end: u32) -> LineContext {
        LineContext { file_path: file.into(), line_start: start, line_end: end, snippet: format!("snippet {start}") }
    }

    /// A repeated comment with these examples.
    pub fn repeated(text: &str, is_important: bool, examples: Vec<LineContext>) -> RepeatedComment {
        RepeatedComment { id: new_id(), comment: text.into(), is_important, examples }
    }

    #[test]
    fn line_range_file_name_and_extension() {
        let ctx = context("/src/main/Foo.Bar.java", 3, 5);
        assert_eq!(ctx.line_range(), "3-5");
        assert_eq!(context("/a.kt", 4, 4).line_range(), "4");
        assert_eq!(ctx.file_name(), "Foo.Bar.java");
        assert_eq!(ctx.extension(), Some("java"));
        assert_eq!(context("/Makefile", 1, 1).extension(), None);
        assert_eq!(context("Makefile", 1, 1).file_name(), "Makefile");
    }

    #[test]
    fn making_comments_repeated_groups_them_by_text() {
        let mut review = Review::new();
        review.add_line_comment("Duplication [G5]", true, context("/A.java", 1, 1));
        review.add_line_comment("Duplication [G5]", false, context("/B.java", 2, 2));
        let ids: Vec<String> = review.line_comments.iter().map(|c| c.id.clone()).collect();

        review.make_comment_repeated(&ids[0]);
        review.make_comment_repeated(&ids[1]);

        assert!(review.line_comments.is_empty());
        assert_eq!(review.repeated_comments.len(), 1);
        assert_eq!(review.repeated_comments[0].examples.len(), 2);
        assert!(review.repeated_comments[0].is_important, "joining keeps the existing comment's importance");
    }

    #[test]
    fn unrepeating_restores_line_comments() {
        let mut review = Review::new();
        review.repeated_comments.push(repeated(
            "Magic [G25]",
            true,
            vec![context("/A.java", 1, 1), context("/B.java", 5, 6)],
        ));
        let id = review.repeated_comments[0].id.clone();

        review.make_comment_unrepeated(&id);

        assert!(review.repeated_comments.is_empty());
        assert_eq!(review.line_comments.len(), 2);
        assert!(review.line_comments.iter().all(|c| c.is_important && c.comment == "Magic [G25]" && c.id != id));
    }

    #[test]
    fn unrepeating_one_example_takes_the_first_match() {
        let same = context("/A.java", 1, 1);
        let mut review = Review::new();
        review.repeated_comments.push(repeated("x", false, vec![same.clone(), same.clone(), context("/B.java", 2, 2)]));
        let id = review.repeated_comments[0].id.clone();

        review.make_example_unrepeated(&id, &same.id());
        assert_eq!(review.repeated_comments[0].examples.len(), 2);
        assert_eq!(review.line_comments.len(), 1);

        review.make_example_unrepeated(&id, &same.id());
        review.make_example_unrepeated(&id, &context("/B.java", 2, 2).id());
        assert!(review.repeated_comments.is_empty(), "the last example removes the repeated comment");
        assert_eq!(review.line_comments.len(), 3);
    }

    #[test]
    fn removing_an_example_removes_every_match() {
        let same = context("/A.java", 1, 1);
        let mut review = Review::new();
        review.repeated_comments.push(repeated("x", false, vec![same.clone(), same.clone(), context("/B.java", 2, 2)]));
        let id = review.repeated_comments[0].id.clone();

        review.remove_example(&id, &same.id());
        assert_eq!(review.repeated_comments[0].examples, vec![context("/B.java", 2, 2)]);

        review.remove_example(&id, &context("/B.java", 2, 2).id());
        assert!(review.is_empty());
    }

    #[test]
    fn removing_comments_by_id() {
        let mut review = Review::new();
        review.add_general_comment("general", false);
        review.add_line_comment("line", false, context("/A.java", 1, 1));
        let ids = [review.general_comments[0].id.clone(), review.line_comments[0].id.clone()];

        ids.iter().for_each(|id| review.remove_by_id(id));

        assert!(review.is_empty());
    }

    #[test]
    fn editing_and_reading_every_kind_of_comment() {
        let mut review = Review::new();
        review.add_general_comment("general", false);
        review.add_line_comment("line", false, context("/A.java", 1, 1));
        review.repeated_comments.push(repeated("repeated", false, vec![context("/B.java", 1, 1)]));
        let ids = [&review.general_comments[0].id, &review.line_comments[0].id, &review.repeated_comments[0].id]
            .map(|id| id.clone());

        for id in &ids {
            review.edit_comment(id, "new", true);
            assert_eq!(review.comment(id), Some(EditableComment { text: "new".into(), is_important: true }));
        }
        assert_eq!(review.comment("missing"), None);
    }

    #[test]
    fn unknown_ids_change_nothing() {
        let mut review = Review::new();
        review.add_line_comment("line", false, context("/A.java", 1, 1));
        review.repeated_comments.push(repeated("x", false, vec![context("/B.java", 1, 1)]));
        let before = review.clone();

        review.make_comment_repeated("missing");
        review.make_comment_unrepeated("missing");
        review.make_example_unrepeated("missing", &context("/B.java", 1, 1).id());
        review.remove_example("missing", &context("/B.java", 1, 1).id());
        review.remove_by_id("missing");
        review.edit_comment("missing", "new", true);
        review.add_example("missing", context("/C.java", 1, 1));

        assert_eq!(review, before);
    }

    #[test]
    fn comments_for_file_includes_repeated_examples() {
        let mut review = Review::new();
        review.add_line_comment("line", false, context("/A.java", 1, 1));
        review.repeated_comments.push(repeated(
            "repeated",
            false,
            vec![context("/A.java", 3, 3), context("/B.java", 3, 3)],
        ));

        let infos = review.comments_for_file("/A.java");

        assert_eq!(infos.len(), 2);
        assert!(!infos[0].is_example);
        assert!(infos[1].is_example && infos[1].id == review.repeated_comments[0].id);
        assert_eq!(review.commented_files(), vec!["/A.java", "/B.java"]);
    }
}
