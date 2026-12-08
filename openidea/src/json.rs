//! `.review.json`: the review file both plugins read and write.
//!
//! The format is the IntelliJ plugin's (`app/infra/json/*Dto.kt`, serialised
//! by Jackson): compact JSON, fields in this order, file paths relative to the
//! project root with a leading `/`. Keep it compatible in both directions so a
//! review can move between IntelliJ and OpenIDEA.

use crate::model::{GeneralComment, LineComment, LineContext, RepeatedComment, Review};
use serde::{Deserialize, Serialize};

/// The review file's name, at the project root.
pub const REVIEW_FILE: &str = ".review.json";

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ReviewDto {
    id: String,
    line_comments: Vec<LineCommentDto>,
    repeated_comments: Vec<RepeatedCommentDto>,
    general_comments: Vec<GeneralCommentDto>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct LineCommentDto {
    id: String,
    comment: String,
    is_important: bool,
    file_relative_path: String,
    line_start: u32,
    line_end: u32,
    snippet: String,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RepeatedCommentDto {
    id: String,
    comment: String,
    is_important: bool,
    examples: Vec<ExampleDto>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ExampleDto {
    file_relative_path: String,
    line_start: u32,
    line_end: u32,
    snippet: String,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct GeneralCommentDto {
    id: String,
    comment: String,
    is_important: bool,
}

impl From<ExampleDto> for LineContext {
    fn from(e: ExampleDto) -> Self {
        LineContext {
            file_path: e.file_relative_path,
            line_start: e.line_start,
            line_end: e.line_end,
            snippet: e.snippet,
        }
    }
}

impl From<&LineContext> for ExampleDto {
    fn from(c: &LineContext) -> Self {
        ExampleDto {
            file_relative_path: c.file_path.clone(),
            line_start: c.line_start,
            line_end: c.line_end,
            snippet: c.snippet.clone(),
        }
    }
}

/// Reads a review file's text. Empty text is a new review with `new_id`,
/// as in the IntelliJ plugin.
pub fn parse(text: &str, new_id: impl FnOnce() -> String) -> Result<Review, String> {
    // Editors may save the file with a byte order mark.
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    if text.trim().is_empty() {
        return Ok(Review::new(new_id()));
    }
    let dto: ReviewDto = serde_json::from_str(text).map_err(|e| format!("{REVIEW_FILE} is not a valid review: {e}"))?;
    Ok(Review {
        id: dto.id,
        line_comments: dto
            .line_comments
            .into_iter()
            .map(|c| LineComment {
                id: c.id,
                comment: c.comment,
                is_important: c.is_important,
                context: LineContext {
                    file_path: c.file_relative_path,
                    line_start: c.line_start,
                    line_end: c.line_end,
                    snippet: c.snippet,
                },
            })
            .collect(),
        repeated_comments: dto
            .repeated_comments
            .into_iter()
            .map(|c| RepeatedComment {
                id: c.id,
                comment: c.comment,
                is_important: c.is_important,
                examples: c.examples.into_iter().map(LineContext::from).collect(),
            })
            .collect(),
        general_comments: dto
            .general_comments
            .into_iter()
            .map(|c| GeneralComment { id: c.id, comment: c.comment, is_important: c.is_important })
            .collect(),
    })
}

/// The review file's text.
pub fn serialize(review: &Review) -> String {
    let dto = ReviewDto {
        id: review.id.clone(),
        line_comments: review
            .line_comments
            .iter()
            .map(|c| LineCommentDto {
                id: c.id.clone(),
                comment: c.comment.clone(),
                is_important: c.is_important,
                file_relative_path: c.context.file_path.clone(),
                line_start: c.context.line_start,
                line_end: c.context.line_end,
                snippet: c.context.snippet.clone(),
            })
            .collect(),
        repeated_comments: review
            .repeated_comments
            .iter()
            .map(|c| RepeatedCommentDto {
                id: c.id.clone(),
                comment: c.comment.clone(),
                is_important: c.is_important,
                examples: c.examples.iter().map(ExampleDto::from).collect(),
            })
            .collect(),
        general_comments: review
            .general_comments
            .iter()
            .map(|c| GeneralCommentDto { id: c.id.clone(), comment: c.comment.clone(), is_important: c.is_important })
            .collect(),
    };
    serde_json::to_string(&dto).expect("a review always serialises")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Written by the IntelliJ plugin (this repository's own `.review.json`).
    const INTELLIJ_REVIEW: &str = include_str!("../../.review.json");

    #[test]
    fn reads_and_rewrites_an_intellij_review_unchanged() {
        let review = parse(INTELLIJ_REVIEW, || unreachable!()).unwrap();

        assert_eq!(review.id, "5ff6777c-0ea5-494e-ad3d-7c075ea88807");
        assert_eq!(review.line_comments.len(), 1);
        assert_eq!(review.repeated_comments[0].examples.len(), 2);
        assert_eq!(
            review.line_comments[0].context.file_path,
            "/src/main/kotlin/ca/ulaval/glo4002/codereview/actions/AddGeneralCommentAction.kt"
        );
        assert_eq!(serialize(&review), INTELLIJ_REVIEW.trim_end());
    }

    #[test]
    fn empty_text_is_a_new_review() {
        let review = parse("  \n", || "new".into()).unwrap();
        assert_eq!(review.id, "new");
        assert!(review.is_empty());
    }

    #[test]
    fn a_byte_order_mark_is_ignored() {
        let review = parse(&format!("\u{feff}{INTELLIJ_REVIEW}"), || unreachable!()).unwrap();
        assert_eq!(serialize(&review), INTELLIJ_REVIEW.trim_end());
    }

    #[test]
    fn invalid_text_is_an_error() {
        assert!(parse("{", || "new".into()).unwrap_err().contains(REVIEW_FILE));
    }
}
