//! The review and its operations: a port of `app/model/*.kt`.
//!
//! Pure domain logic with no IDE dependency. File paths are kept in the form
//! `.review.json` stores them: relative to the project root, with a leading
//! `/` (`/src/main/java/Foo.java`).

use serde::{Deserialize, Serialize};
use std::fmt;

/// Lines of code kept above and below a comment in its snippet.
pub const SNIPPET_RANGE_AROUND: u32 = 10;

/// Where a line comment points: a file and a 1-based, inclusive line range.
#[derive(Clone, Debug, PartialEq, Eq)]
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
        self.file_path.rsplit('/').next().unwrap_or(&self.file_path)
    }

    /// The text after the last `.` of the file name (`VirtualFile.extension`).
    pub fn extension(&self) -> Option<&str> {
        let name = self.file_name();
        name.rfind('.').map(|dot| &name[dot + 1..])
    }

    pub fn id(&self) -> ContextId {
        ContextId { file: self.file_path.clone(), start: self.line_start, end: self.line_end }
    }
}

/// Identifies an example of a repeated comment (file and line range).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContextId {
    pub file: String,
    pub start: u32,
    pub end: u32,
}

impl LineContext {
    fn has(&self, id: &ContextId) -> bool {
        self.file_path == id.file && self.line_start == id.start && self.line_end == id.end
    }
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
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommentInfo {
    pub id: String,
    pub comment: String,
    pub context: LineContext,
    pub is_example: bool,
}

/// Generates comment ids; injected so tests can be deterministic.
pub trait IdGenerator {
    fn next_id(&mut self) -> String;
}

/// Random UUIDs, as the IntelliJ plugin uses.
#[derive(Default)]
pub struct UuidGenerator;

impl IdGenerator for UuidGenerator {
    fn next_id(&mut self) -> String {
        uuid::Uuid::new_v4().to_string()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Review {
    pub id: String,
    pub line_comments: Vec<LineComment>,
    pub repeated_comments: Vec<RepeatedComment>,
    pub general_comments: Vec<GeneralComment>,
}

impl Review {
    pub fn new(id: String) -> Self {
        Self { id, line_comments: Vec::new(), repeated_comments: Vec::new(), general_comments: Vec::new() }
    }

    pub fn is_empty(&self) -> bool {
        self.line_comments.is_empty() && self.repeated_comments.is_empty() && self.general_comments.is_empty()
    }

    pub fn add_line_comment(&mut self, comment: LineComment) {
        self.line_comments.push(comment);
    }

    pub fn add_general_comment(&mut self, ids: &mut dyn IdGenerator, text: &str, is_important: bool) {
        self.general_comments.push(GeneralComment { id: ids.next_id(), comment: text.to_string(), is_important });
    }

    /// Comments shown on lines of `file_path` (project-relative).
    pub fn comments_for_file(&self, file_path: &str) -> Vec<CommentInfo> {
        let lines = self.line_comments.iter().filter(|c| c.context.file_path == file_path).map(|c| CommentInfo {
            id: c.id.clone(),
            comment: c.comment.clone(),
            context: c.context.clone(),
            is_example: false,
        });
        let examples = self.repeated_comments.iter().flat_map(|repeated| {
            repeated.examples.iter().filter(|e| e.file_path == file_path).map(|e| CommentInfo {
                id: repeated.id.clone(),
                comment: repeated.comment.clone(),
                context: e.clone(),
                is_example: true,
            })
        });
        lines.chain(examples).collect()
    }

    /// Project-relative paths of every file with a comment.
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
    /// same text (created if there is none).
    pub fn make_comment_repeated(&mut self, ids: &mut dyn IdGenerator, id: &str) {
        if let Some(index) = self.line_comments.iter().position(|c| c.id == id) {
            let comment = self.line_comments.remove(index);
            self.add_repeated_example(ids, &comment.comment, comment.is_important, comment.context);
        }
    }

    pub fn add_repeated_example(
        &mut self,
        ids: &mut dyn IdGenerator,
        comment: &str,
        is_important: bool,
        example: LineContext,
    ) {
        if let Some(existing) = self.repeated_comments.iter_mut().find(|r| r.comment == comment) {
            existing.examples.push(example);
        } else {
            self.repeated_comments.push(RepeatedComment {
                id: ids.next_id(),
                comment: comment.to_string(),
                is_important,
                examples: vec![example],
            });
        }
    }

    /// Turns every example of a repeated comment back into line comments.
    pub fn make_comment_unrepeated(&mut self, ids: &mut dyn IdGenerator, id: &str) {
        if let Some(index) = self.repeated_comments.iter().position(|r| r.id == id) {
            let repeated = self.repeated_comments.remove(index);
            for example in repeated.examples {
                self.line_comments.push(LineComment {
                    id: ids.next_id(),
                    comment: repeated.comment.clone(),
                    is_important: repeated.is_important,
                    context: example,
                });
            }
        }
    }

    /// Turns one example of a repeated comment back into a line comment.
    pub fn make_example_unrepeated(&mut self, ids: &mut dyn IdGenerator, id: &str, example: &ContextId) {
        let Some(index) = self.repeated_comments.iter().position(|r| r.id == id) else { return };
        let repeated = &mut self.repeated_comments[index];
        let Some(position) = repeated.examples.iter().position(|e| e.has(example)) else { return };
        let context = repeated.examples.remove(position);
        let line_comment = LineComment {
            id: ids.next_id(),
            comment: repeated.comment.clone(),
            is_important: repeated.is_important,
            context,
        };
        if repeated.examples.is_empty() {
            self.repeated_comments.remove(index);
        }
        self.line_comments.push(line_comment);
    }

    pub fn remove_by_id(&mut self, id: &str) {
        self.general_comments.retain(|c| c.id != id);
        self.repeated_comments.retain(|c| c.id != id);
        self.line_comments.retain(|c| c.id != id);
    }

    pub fn remove_example(&mut self, id: &str, example: &ContextId) {
        if let Some(index) = self.repeated_comments.iter().position(|r| r.id == id) {
            let repeated = &mut self.repeated_comments[index];
            repeated.examples.retain(|e| !e.has(example));
            if repeated.examples.is_empty() {
                self.repeated_comments.remove(index);
            }
        }
    }

    pub fn edit_comment(&mut self, id: &str, text: &str, is_important: bool) {
        for c in self.general_comments.iter_mut().filter(|c| c.id == id) {
            c.comment = text.to_string();
            c.is_important = is_important;
        }
        for c in self.repeated_comments.iter_mut().filter(|c| c.id == id) {
            c.comment = text.to_string();
            c.is_important = is_important;
        }
        for c in self.line_comments.iter_mut().filter(|c| c.id == id) {
            c.comment = text.to_string();
            c.is_important = is_important;
        }
    }

    pub fn comment(&self, id: &str) -> Option<EditableComment> {
        let general = self.general_comments.iter().find(|c| c.id == id).map(|c| (&c.comment, c.is_important));
        let repeated = self.repeated_comments.iter().find(|c| c.id == id).map(|c| (&c.comment, c.is_important));
        let line = self.line_comments.iter().find(|c| c.id == id).map(|c| (&c.comment, c.is_important));
        general.or(repeated).or(line).map(|(text, is_important)| EditableComment { text: text.clone(), is_important })
    }

    pub fn add_example(&mut self, repeated_id: &str, context: LineContext) {
        if let Some(repeated) = self.repeated_comments.iter_mut().find(|r| r.id == repeated_id) {
            repeated.examples.push(context);
        }
    }
}

impl fmt::Display for ContextId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}-{}", self.file, self.start, self.end)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// `id-1`, `id-2`, …
    #[derive(Default)]
    pub struct SequentialIds(u32);

    impl IdGenerator for SequentialIds {
        fn next_id(&mut self) -> String {
            self.0 += 1;
            format!("id-{}", self.0)
        }
    }

    pub fn context(file: &str, start: u32, end: u32) -> LineContext {
        LineContext { file_path: file.into(), line_start: start, line_end: end, snippet: format!("snippet {start}") }
    }

    fn line(id: &str, text: &str, ctx: LineContext) -> LineComment {
        LineComment { id: id.into(), comment: text.into(), is_important: false, context: ctx }
    }

    #[test]
    fn line_range_and_file_name() {
        let ctx = context("/src/main/Foo.Bar.java", 3, 5);
        assert_eq!(ctx.line_range(), "3-5");
        assert_eq!(context("/a.kt", 4, 4).line_range(), "4");
        assert_eq!(ctx.file_name(), "Foo.Bar.java");
        assert_eq!(ctx.extension(), Some("java"));
        assert_eq!(context("/Makefile", 1, 1).extension(), None);
    }

    #[test]
    fn making_comments_repeated_groups_them_by_text() {
        let mut ids = SequentialIds::default();
        let mut review = Review::new("r".into());
        review.add_line_comment(line("a", "Duplication [G5]", context("/A.java", 1, 1)));
        review.add_line_comment(line("b", "Duplication [G5]", context("/B.java", 2, 2)));

        review.make_comment_repeated(&mut ids, "a");
        review.make_comment_repeated(&mut ids, "b");

        assert!(review.line_comments.is_empty());
        assert_eq!(review.repeated_comments.len(), 1);
        assert_eq!(review.repeated_comments[0].id, "id-1");
        assert_eq!(review.repeated_comments[0].examples.len(), 2);
    }

    #[test]
    fn unrepeating_restores_line_comments() {
        let mut ids = SequentialIds::default();
        let mut review = Review::new("r".into());
        review.add_repeated_example(&mut ids, "Magic number [G25]", true, context("/A.java", 1, 1));
        review.add_repeated_example(&mut ids, "Magic number [G25]", true, context("/B.java", 5, 6));

        review.make_comment_unrepeated(&mut ids, "id-1");

        assert!(review.repeated_comments.is_empty());
        assert_eq!(review.line_comments.len(), 2);
        assert!(review.line_comments.iter().all(|c| c.is_important && c.comment == "Magic number [G25]"));
    }

    #[test]
    fn unrepeating_the_last_example_removes_the_repeated_comment() {
        let mut ids = SequentialIds::default();
        let mut review = Review::new("r".into());
        review.add_repeated_example(&mut ids, "x", false, context("/A.java", 1, 1));
        review.add_repeated_example(&mut ids, "x", false, context("/B.java", 2, 2));

        review.make_example_unrepeated(&mut ids, "id-1", &context("/A.java", 1, 1).id());
        assert_eq!(review.repeated_comments[0].examples.len(), 1);
        assert_eq!(review.line_comments.len(), 1);

        review.make_example_unrepeated(&mut ids, "id-1", &context("/B.java", 2, 2).id());
        assert!(review.repeated_comments.is_empty());
        assert_eq!(review.line_comments.len(), 2);
    }

    #[test]
    fn removing_examples_and_comments() {
        let mut ids = SequentialIds::default();
        let mut review = Review::new("r".into());
        review.add_repeated_example(&mut ids, "x", false, context("/A.java", 1, 1));
        review.add_general_comment(&mut ids, "general", false);

        review.remove_example("id-1", &context("/A.java", 1, 1).id());
        assert!(review.repeated_comments.is_empty());

        review.remove_by_id("id-2");
        assert!(review.is_empty());
    }

    #[test]
    fn editing_and_reading_a_comment() {
        let mut ids = SequentialIds::default();
        let mut review = Review::new("r".into());
        review.add_general_comment(&mut ids, "old", false);

        review.edit_comment("id-1", "new", true);

        assert_eq!(review.comment("id-1"), Some(EditableComment { text: "new".into(), is_important: true }));
        assert_eq!(review.comment("missing"), None);
    }

    #[test]
    fn comments_for_file_includes_repeated_examples() {
        let mut ids = SequentialIds::default();
        let mut review = Review::new("r".into());
        review.add_line_comment(line("a", "line", context("/A.java", 1, 1)));
        review.add_repeated_example(&mut ids, "repeated", false, context("/A.java", 3, 3));
        review.add_repeated_example(&mut ids, "repeated", false, context("/B.java", 3, 3));

        let infos = review.comments_for_file("/A.java");

        assert_eq!(infos.len(), 2);
        assert!(!infos[0].is_example);
        assert!(infos[1].is_example && infos[1].id == "id-1");
        assert_eq!(review.commented_files(), vec!["/A.java", "/B.java"]);
    }
}
