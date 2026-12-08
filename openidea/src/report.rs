//! The standalone HTML report: a port of `HtmlReviewBuilderV2.kt`.
//!
//! The output is meant to be byte-identical to the IntelliJ plugin's for the
//! same review and date, so both IDEs hand students the same document. To
//! that end the templates below mirror the Kotlin raw strings line for line
//! and go through the same `trimMargin()`, and the CSS and JS are the Kotlin
//! builder's, extracted verbatim into `report/` (see `openidea/README.md`).

use crate::model::{GeneralComment, LineComment, LineContext, RepeatedComment, Review, SNIPPET_RANGE_AROUND};
use crate::text::{escape_html as esc, trim_margin};
use std::collections::BTreeMap;

const CSS: &str = include_str!("report/report.css");
const JS: &str = include_str!("report/report.js");

/// Where the report is written, relative to the project root.
pub const REPORT_PATH: &str = "review-html/index.html";

/// The report of `review` for project `project_name`; `generated_at` is shown
/// in the footer (`yyyy-MM-dd HH:mm`).
pub fn build(project_name: &str, review: &Review, generated_at: &str) -> String {
    let mut body = String::new();
    body.push_str(&top_bar(project_name, review));
    body.push_str("<main class='layout'>\n<div class='content'>\n");
    body.push_str(&general_section(&review.general_comments));
    body.push_str(&repeated_section(&review.repeated_comments));
    body.push_str(&files_section(&review.line_comments));
    body.push_str(&footer(generated_at));
    body.push_str("</div>\n");
    body.push_str(&snippet_panel());
    body.push_str("</main>\n");
    body.push_str("<button id='to-top' title='Revenir en haut' aria-label='Revenir en haut'>&uarr;</button>\n");

    let name = esc(project_name);
    trim_margin(&format!(
        "
            |<!DOCTYPE html>
            |<html lang='fr'>
            |<head>
            |<meta charset='UTF-8'>
            |<meta name='viewport' content='width=device-width, initial-scale=1'>
            |<title>Revue : {name}</title>
            |<style>
            |{CSS}
            |</style>
            |</head>
            |<body>
            |{body}
            |<script>
            |{JS}
            |</script>
            |</body>
            |</html>
        "
    ))
}

fn plural(count: usize) -> &'static str {
    if count > 1 { "s" } else { "" }
}

fn top_bar(project_name: &str, review: &Review) -> String {
    let mut files: Vec<&str> = review
        .line_comments
        .iter()
        .map(|c| c.context.file_name())
        .chain(review.repeated_comments.iter().flat_map(|r| r.examples.iter().map(LineContext::file_name)))
        .collect();
    files.sort_unstable();
    files.dedup();
    let file_count = files.len();
    let comment_count = review.general_comments.len() + review.repeated_comments.len() + review.line_comments.len();
    let name = esc(project_name);
    let (comments_s, files_s) = (plural(comment_count), plural(file_count));
    trim_margin(&format!(
        "
            |<header id='topbar'>
            |  <div class='topbar-inner'>
            |    <div class='title-block'>
            |      <h1>Revue <span class='project-name'>{name}</span></h1>
            |      <span class='stats'>{comment_count} commentaire{comments_s} &middot; {file_count} fichier{files_s}</span>
            |    </div>
            |    <div class='controls'>
            |      <div id='filters' role='group' aria-label='Filtres'></div>
            |      <div class='fold-controls'>
            |        <button id='unfold-all' class='ghost-btn'>Tout d&eacute;plier</button>
            |        <button id='fold-all' class='ghost-btn'>Tout replier</button>
            |      </div>
            |    </div>
            |  </div>
            |</header>
            |"
    ))
}

fn general_section(comments: &[GeneralComment]) -> String {
    if comments.is_empty() {
        return String::new();
    }
    let items = comments
        .iter()
        .map(|c| comment_row(&esc(&c.comment), c.is_important, None, Some(default_tag(c.is_important))))
        .collect::<Vec<_>>()
        .join("\n");
    trim_margin(&format!(
        "
            |<section class='card' id='general-comments'>
            |  <h2>Commentaires g&eacute;n&eacute;raux</h2>
            |  <ul class='comment-list'>
            |{items}
            |  </ul>
            |</section>
            |"
    ))
}

fn repeated_section(comments: &[RepeatedComment]) -> String {
    if comments.is_empty() {
        return String::new();
    }
    let items = comments
        .iter()
        .map(|repeated| {
            let mut examples: Vec<&LineContext> = repeated.examples.iter().collect();
            examples.sort_by(|a, b| a.file_name().cmp(b.file_name()).then(a.line_start.cmp(&b.line_start)));
            let examples = examples
                .into_iter()
                .map(|context| {
                    // No badge and no tag: examples follow their parent comment's importance
                    // and must not be filtered independently of it.
                    comment_row(
                        &format!("<span class='file-ref'>{}:{}</span>", esc(context.file_name()), context.line_range()),
                        false,
                        Some(context),
                        None,
                    )
                })
                .collect::<Vec<_>>()
                .join("\n");
            let important_class = if repeated.is_important { " important" } else { "" };
            let tag = default_tag(repeated.is_important);
            let badge = important_badge(repeated.is_important);
            let text = esc(&repeated.comment);
            trim_margin(&format!(
                "
            |    <li class='repeated-comment{important_class}' data-tag='{tag}'>
            |      <div class='comment-line'>{badge}<span class='comment-text'>{text}</span></div>
            |      <ul class='comment-list examples'>
            |{examples}
            |      </ul>
            |    </li>
            "
            ))
        })
        .collect::<Vec<_>>()
        .join("\n");
    trim_margin(&format!(
        "
            |<section class='card' id='repeated-comments'>
            |  <h2>Commentaires r&eacute;currents</h2>
            |  <p class='section-note'>Ces commentaires se retrouvent &agrave; plusieurs endroits. Quelques exemples sont list&eacute;s ici, mais la liste n'est pas exhaustive.</p>
            |  <ul class='comment-list repeated-list'>
            |{items}
            |  </ul>
            |</section>
            |"
    ))
}

fn files_section(comments: &[LineComment]) -> String {
    if comments.is_empty() {
        return String::new();
    }
    let mut by_file: BTreeMap<&str, Vec<&LineComment>> = BTreeMap::new();
    for comment in comments {
        by_file.entry(comment.context.file_name()).or_default().push(comment);
    }
    let cards = by_file
        .into_iter()
        .enumerate()
        .map(|(index, (file_name, mut file_comments))| {
            file_comments.sort_by_key(|c| c.context.line_start);
            let items = file_comments
                .iter()
                .map(|c| {
                    comment_row(
                        &format!("{} <span class='file-ref'>l. {}</span>", esc(&c.comment), c.context.line_range()),
                        c.is_important,
                        Some(&c.context),
                        Some(default_tag(c.is_important)),
                    )
                })
                .collect::<Vec<_>>()
                .join("\n");
            let open = if index == 0 { " open" } else { "" };
            let name = esc(file_name);
            let count = file_comments.len();
            trim_margin(&format!(
                "
                |  <details class='file-card'{open}>
                |    <summary><span class='file-name'>{name}</span><span class='count-badge'>{count}</span></summary>
                |    <ul class='comment-list'>
                |{items}
                |    </ul>
                |  </details>
                "
            ))
        })
        .collect::<Vec<_>>()
        .join("\n");
    trim_margin(&format!(
        "
            |<section id='file-reviews'>
            |  <h2>Commentaires par fichier</h2>
            |{cards}
            |</section>
            |"
    ))
}

/// The Kotlin default of `commentRow`'s `tag` parameter.
fn default_tag(is_important: bool) -> &'static str {
    if is_important { "Important" } else { "" }
}

fn comment_row(content_html: &str, is_important: bool, snippet: Option<&LineContext>, tag: Option<&str>) -> String {
    let mut row = String::new();
    let tag_attribute = tag.map(|t| format!(" data-tag='{t}'")).unwrap_or_default();
    row.push_str(&format!(
        "<li class='comment{}{}'{tag_attribute}>",
        if is_important { " important" } else { "" },
        if snippet.is_some() { " has-snippet" } else { "" },
    ));
    row.push_str("<div class='comment-line'>");
    row.push_str(&important_badge(is_important));
    row.push_str(&format!("<span class='comment-text'>{content_html}</span>"));
    row.push_str("</div>");

    if let Some(context) = snippet {
        let first_line = context.line_start.saturating_sub(SNIPPET_RANGE_AROUND).max(1);
        row.push_str(&format!(
            "<div class='snip-data' hidden data-file='{}' data-range='{}' data-first-line='{first_line}' data-hl-start='{}' data-hl-end='{}' data-lang='{}'>",
            esc(context.file_name()),
            context.line_range(),
            context.line_start,
            context.line_end,
            lang_for(context.extension()),
        ));
        let snippet = if context.snippet.trim().is_empty() { "Aucun extrait disponible" } else { &context.snippet };
        row.push_str(&esc(snippet));
        row.push_str("</div>");
        row.push_str("<div class='snippet-inline' hidden></div>");
    }

    row.push_str("</li>");
    row
}

fn important_badge(is_important: bool) -> String {
    if is_important { "<span class='badge-important'>Important</span>".into() } else { String::new() }
}

fn lang_for(extension: Option<&str>) -> &'static str {
    match extension.map(str::to_lowercase).as_deref() {
        Some("java" | "kt" | "kts") => "code",
        Some("xml" | "html" | "xhtml" | "fxml") => "xml",
        _ => "plain",
    }
}

fn footer(generated_at: &str) -> String {
    trim_margin(&format!(
        "
            |<footer id='footer'>
            |  <p>Tous les num&eacute;ros entre [crochets] sont des r&eacute;f&eacute;rences aux 'bad smells' du chapitre 17 de Clean Code.</p>
            |  <p>Generated with &copy;CodeReviewReport on {generated_at}</p>
            |</footer>
            |"
    ))
}

fn snippet_panel() -> String {
    trim_margin(
        "
        |<aside id='snippet-panel'>
        |  <div class='panel-header'><span id='panel-file'>Extrait de code</span><button id='panel-unpin' class='ghost-btn' hidden>D&eacute;tacher</button></div>
        |  <div id='panel-code'><p class='panel-hint'>Survolez un commentaire pour voir l'extrait de code. Cliquez pour l'&eacute;pingler.</p></div>
        |</aside>
        |",
    )
}

/// `yyyy-MM-dd HH:mm` of a Unix time in UTC (plugins have no time zone).
pub fn format_utc(unix_seconds: u64) -> String {
    let days = (unix_seconds / 86_400) as i64;
    let seconds_of_day = unix_seconds % 86_400;
    // Howard Hinnant's civil_from_days.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02} {:02}:{:02} UTC", seconds_of_day / 3_600, seconds_of_day % 3_600 / 60)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::tests::{SequentialIds, context};

    fn sample_review() -> Review {
        let mut ids = SequentialIds::default();
        let mut review = Review::new("r".into());
        review.add_general_comment(&mut ids, "Bon travail <global>", true);
        review.add_repeated_example(&mut ids, "Duplication [G5]", false, context("/src/B.java", 8, 8));
        review.add_repeated_example(&mut ids, "Duplication [G5]", false, context("/src/A.java", 3, 4));
        review.add_line_comment(LineComment {
            id: "l1".into(),
            comment: "Nom ambigü [N4]".into(),
            is_important: false,
            context: context("/src/b/Zed.kt", 30, 30),
        });
        review.add_line_comment(LineComment {
            id: "l2".into(),
            comment: "Magic number".into(),
            is_important: true,
            context: LineContext { snippet: "   ".into(), ..context("/pom.xml", 2, 2) },
        });
        review
    }

    #[test]
    fn report_is_self_contained() {
        let html = build("tp1", &sample_review(), "2026-12-08 10:00 UTC");

        assert!(html.starts_with("<!DOCTYPE html>\n<html lang='fr'>\n"));
        assert!(html.ends_with("</script>\n</body>\n</html>"));
        assert!(html.contains("<title>Revue : tp1</title>"));
        assert!(html.contains(&format!("<style>\n{CSS}\n</style>")));
        assert!(html.contains(&format!("<script>\n{JS}\n</script>")));
        assert!(!html.contains("<link") && !html.contains(" src="));
    }

    #[test]
    fn report_counts_comments_and_files() {
        let html = build("tp1", &sample_review(), "now");
        assert!(html.contains("<span class='stats'>4 commentaires &middot; 4 fichiers</span>"));
    }

    #[test]
    fn report_escapes_comments() {
        let html = build("tp1", &sample_review(), "now");
        assert!(html.contains("Bon travail &lt;global&gt;"));
        assert!(!html.contains("<global>"));
    }

    #[test]
    fn files_are_sorted_by_name_and_only_the_first_is_open() {
        let html = build("tp1", &sample_review(), "now");
        let pom = html.find("<span class='file-name'>pom.xml</span>").unwrap();
        let zed = html.find("<span class='file-name'>Zed.kt</span>").unwrap();
        assert!(zed < pom, "Kotlin sorts names by code point: uppercase first");
        assert!(html.contains("<details class='file-card' open>\n    <summary><span class='file-name'>Zed.kt"));
        assert!(html.contains("<details class='file-card'>\n    <summary><span class='file-name'>pom.xml"));
    }

    #[test]
    fn snippet_rows_carry_their_data() {
        let html = build("tp1", &sample_review(), "now");
        assert!(html.contains(
            "<li class='comment has-snippet' data-tag=''><div class='comment-line'><span class='comment-text'>Nom ambigü [N4] <span class='file-ref'>l. 30</span></span></div><div class='snip-data' hidden data-file='Zed.kt' data-range='30' data-first-line='20' data-hl-start='30' data-hl-end='30' data-lang='code'>snippet 30</div><div class='snippet-inline' hidden></div></li>"
        ));
        assert!(html.contains("data-lang='xml'>Aucun extrait disponible</div>"));
    }

    #[test]
    fn repeated_examples_are_sorted_and_untagged() {
        let html = build("tp1", &sample_review(), "now");
        let a = html.find("<span class='file-ref'>A.java:3-4</span>").unwrap();
        let b = html.find("<span class='file-ref'>B.java:8</span>").unwrap();
        assert!(a < b);
        assert!(html.contains("<li class='comment has-snippet'><div class='comment-line'><span class='comment-text'><span class='file-ref'>A.java"));
        assert!(html.contains("    <li class='repeated-comment' data-tag=''>\n      <div class='comment-line'><span class='comment-text'>Duplication [G5]</span></div>"));
    }

    #[test]
    fn empty_sections_are_left_out() {
        let html = build("tp1", &Review::new("r".into()), "now");
        assert!(html.contains("<span class='stats'>0 commentaire &middot; 0 fichier</span>"));
        assert!(!html.contains("general-comments'") && !html.contains("id='file-reviews'"));
        assert!(html.contains("</header>\n<main class='layout'>\n<div class='content'>\n<footer id='footer'>"));
    }

    #[test]
    fn formats_utc_dates() {
        assert_eq!(format_utc(0), "1970-01-01 00:00 UTC");
        assert_eq!(format_utc(1_796_736_600), "2026-12-08 13:30 UTC");
        assert_eq!(format_utc(951_782_400), "2000-02-29 00:00 UTC");
    }
}
