//! Guards against the two plugins drifting apart: what this plugin copies
//! from the IntelliJ plugin must stay equal to its source.
//!
//! When one of these fails, update the copy (see `openidea/README.md`,
//! "Shared with the IntelliJ plugin").

use code_review_report::text::trim_indent;

const KOTLIN_REPORT: &str =
    include_str!("../../src/main/kotlin/ca/ulaval/glo4002/codereview/app/infra/html/HtmlReviewBuilderV2.kt");
const KOTLIN_SETTINGS: &str =
    include_str!("../../src/main/kotlin/ca/ulaval/glo4002/codereview/settings/SettingsPersistence.kt");

/// The body of `private fun <name>(): String = """…""".trimIndent()`.
fn kotlin_raw_string(name: &str) -> String {
    let start = format!("private fun {name}(): String = \"\"\"");
    let from = KOTLIN_REPORT.find(&start).unwrap_or_else(|| panic!("{name}() not found")) + start.len();
    let to = from + KOTLIN_REPORT[from..].find("\"\"\".trimIndent()").unwrap();
    trim_indent(&KOTLIN_REPORT[from..to])
}

#[test]
fn report_css_is_the_intellij_one() {
    assert_eq!(include_str!("../src/report/report.css"), kotlin_raw_string("css"));
}

#[test]
fn report_js_is_the_intellij_one() {
    assert_eq!(include_str!("../src/report/report.js"), kotlin_raw_string("js"));
}

#[test]
fn default_predefined_comments_are_the_intellij_ones() {
    let kotlin: Vec<&str> = KOTLIN_SETTINGS[KOTLIN_SETTINGS.find("val DEFAULT_RULES").unwrap()..]
        .lines()
        .filter_map(|line| line.trim().strip_prefix("add(\"")?.strip_suffix("\")"))
        .collect();
    let schema: serde_json::Value = serde_json::from_str(include_str!("../settings.schema.json")).unwrap();
    let defaults: Vec<&str> = schema["properties"]["predefinedComments"]["default"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap())
        .collect();

    assert_eq!(defaults, kotlin);
}
