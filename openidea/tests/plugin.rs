//! The plugin's commands, dialogs and tool window against the SDK's mock IDE.

use code_review_report::ide::{REVIEW_VIEW, command};
use code_review_report::json;
use code_review_report::{CodeReviewPlugin, Review};
use openidea_plugin::Plugin;
use openidea_plugin::language_features::LanguageFeatures;
use openidea_plugin::mock::MockHost;
use openidea_plugin::providers::Document;
use openidea_plugin::views::{ViewEvent, Views};

const SOURCE: &str = "package a;\n\nclass A {\n    int x = 42;\n}\n";

fn setup() -> (MockHost, CodeReviewPlugin) {
    let host = MockHost::install();
    // Line 4 (0-based 3) selected.
    host.open_editor("/project/src/A.java", "java", SOURCE, &[(3, 4, 3, 15)]);
    (host, CodeReviewPlugin::default())
}

fn review_file(host: &MockHost) -> String {
    host.invocation().project().unwrap().read_file(json::REVIEW_FILE).unwrap()
}

/// The review as saved in the project.
fn saved(host: &MockHost) -> Review {
    json::parse(&review_file(host)).unwrap()
}

/// The page of `dialog` loads, then submits `submit`.
fn answer_dialog(host: &MockHost, plugin: &mut CodeReviewPlugin, dialog: &str, submit: &str) -> serde_json::Value {
    plugin.handle(dialog, ViewEvent::Message(r#"{"type":"ready"}"#.into()), &host.invocation()).unwrap();
    let (view, init) = host.view_messages().last().cloned().expect("the plugin answers `ready`");
    assert_eq!(view, dialog);
    plugin.handle(dialog, ViewEvent::Message(submit.into()), &host.invocation()).unwrap();
    serde_json::from_str(&init).unwrap()
}

#[test]
fn adding_a_line_comment_through_its_dialog() {
    let (host, mut plugin) = setup();

    plugin.run_command(command::ADD_LINE_COMMENT, &host.invocation(), None).unwrap();
    assert!(host.revealed_views().contains(&"line-comment".to_string()));

    let init = answer_dialog(
        &host,
        &mut plugin,
        "line-comment",
        r#"{"type":"submit","text":"Magic number / magic string [G25]","important":true}"#,
    );

    assert_eq!(init["mode"], "line");
    assert_eq!(init["subtitle"], "Adding line comment for A.java:4");
    // The defaults themselves are compared with Kotlin's in src/intellij_parity.rs.
    let choices = init["choices"].as_array().unwrap();
    assert!(!choices.is_empty(), "the default predefined comments are offered");
    assert_eq!(choices[0]["key"], choices[0]["label"]);
    let saved = saved(&host);
    let comment = &saved.line_comments[0];
    assert_eq!(comment.comment, "Magic number / magic string [G25]");
    assert!(comment.is_important);
    assert_eq!(comment.context.file_path, "/src/A.java");
    assert_eq!((comment.context.line_start, comment.context.line_end), (4, 4));
    assert_eq!(comment.context.snippet, SOURCE.trim_end());
    assert!(host.storage().is_empty(), "the dialog's pending state is cleared");
    assert!(host.refreshed_views().contains(&REVIEW_VIEW.to_string()));
}

#[test]
fn predefined_comments_follow_the_settings() {
    let (host, mut plugin) = setup();
    host.set_setting("predefinedComments", r#"["Only this one"]"#);

    plugin.run_command(command::ADD_LINE_COMMENT, &host.invocation(), None).unwrap();
    let init = answer_dialog(&host, &mut plugin, "line-comment", r#"{"type":"submit","text":"  "}"#);

    assert_eq!(init["choices"], serde_json::json!([{ "key": "Only this one", "label": "Only this one" }]));
    let project = host.invocation().project().unwrap();
    assert!(!project.exists(json::REVIEW_FILE).unwrap(), "a blank comment is not added");
}

#[test]
fn repeating_a_comment_and_adding_an_example() {
    let (host, mut plugin) = setup();
    plugin.run_command(command::ADD_LINE_COMMENT, &host.invocation(), None).unwrap();
    answer_dialog(&host, &mut plugin, "line-comment", r#"{"type":"submit","text":"Duplication [G5]"}"#);
    let id = saved(&host).line_comments[0].id.clone();

    // "Repeated" link of the tool window.
    let repeated = format!(r#"{{"action":"repeated","id":"{id}"}}"#);
    plugin.handle(REVIEW_VIEW, ViewEvent::Message(repeated), &host.invocation()).unwrap();
    let review = saved(&host);
    assert!(review.line_comments.is_empty());
    let repeated_id = review.repeated_comments[0].id.clone();

    host.open_editor("/project/src/A.java", "java", SOURCE, &[(0, 0, 0, 0)]);
    plugin.run_command(command::ADD_REPEATED_COMMENT, &host.invocation(), None).unwrap();
    let submit = format!(r#"{{"type":"submit","choice":"{repeated_id}"}}"#);
    let init = answer_dialog(&host, &mut plugin, "repeated-comment", &submit);

    assert_eq!(init["mode"], "choose");
    assert_eq!(init["choices"][0]["label"], "Duplication [G5]");
    let review = saved(&host);
    assert_eq!(review.repeated_comments[0].examples.len(), 2);
    assert_eq!(review.repeated_comments[0].examples[1].line_start, 1);
}

#[test]
fn repeated_comments_need_one_to_exist() {
    let (host, mut plugin) = setup();

    let message = plugin.run_command(command::ADD_REPEATED_COMMENT, &host.invocation(), None).unwrap();

    assert!(message.unwrap().contains("no repeated comment yet"));
    assert!(host.revealed_views().is_empty());
}

#[test]
fn general_comments_and_editing() {
    let (host, mut plugin) = setup();
    plugin.run_command(command::ADD_GENERAL_COMMENT, &host.invocation(), None).unwrap();
    answer_dialog(&host, &mut plugin, "general-comment", r#"{"type":"submit","text":"Bon travail\nmerci"}"#);
    let id = saved(&host).general_comments[0].id.clone();

    plugin.run_command(command::EDIT_COMMENT, &host.invocation(), Some(&id)).unwrap();
    let init = answer_dialog(
        &host,
        &mut plugin,
        "edit-comment",
        r#"{"type":"submit","text":"Très bon travail","important":true}"#,
    );

    assert_eq!(init["text"], "Bon travail\nmerci");
    let review = saved(&host);
    assert_eq!(review.general_comments[0].comment, "Très bon travail");
    assert!(review.general_comments[0].is_important);
}

#[test]
fn closing_a_dialog_forgets_it() {
    let (host, mut plugin) = setup();
    plugin.run_command(command::ADD_GENERAL_COMMENT, &host.invocation(), None).unwrap();
    assert_eq!(host.storage().len(), 1);

    let closed = ViewEvent::Other { kind: "closed".into(), data: "{}".into() };
    plugin.handle("general-comment", closed, &host.invocation()).unwrap();

    assert!(host.storage().is_empty());
}

#[test]
fn reviews_written_by_intellij_are_kept_intact() {
    let (host, mut plugin) = setup();
    let intellij = include_str!("fixtures/intellij.review.json").trim_end();
    host.add_file(json::REVIEW_FILE, intellij);

    plugin.run_command(command::ADD_GENERAL_COMMENT, &host.invocation(), None).unwrap();
    answer_dialog(&host, &mut plugin, "general-comment", r#"{"type":"submit","text":"Merci"}"#);

    let mut written = saved(&host);
    let added = written.general_comments.pop().expect("the new comment is saved");
    assert_eq!(added.comment, "Merci");
    assert_eq!(json::serialize(&written), intellij, "existing comments are written back unchanged");
}

#[test]
fn generating_the_report() {
    let (host, mut plugin) = setup();
    plugin.run_command(command::ADD_GENERAL_COMMENT, &host.invocation(), None).unwrap();
    answer_dialog(&host, &mut plugin, "general-comment", r#"{"type":"submit","text":"Bon travail"}"#);

    let message = plugin.run_command(command::GENERATE_REPORT, &host.invocation(), None).unwrap();

    assert_eq!(message.as_deref(), Some("Report written to review-html/index.html"));
    let html = host.invocation().project().unwrap().read_file("review-html/index.html").unwrap();
    assert!(html.contains("<title>Revue : project</title>"));
    assert!(html.contains("Bon travail"));
}

#[test]
fn tool_window_shows_and_navigates_the_review() {
    let (host, mut plugin) = setup();
    plugin.run_command(command::ADD_LINE_COMMENT, &host.invocation(), None).unwrap();
    answer_dialog(&host, &mut plugin, "line-comment", r#"{"type":"submit","text":"Nom ambigü [N4]"}"#);

    let view = plugin.render(REVIEW_VIEW, None, &host.invocation()).unwrap();
    let openidea_plugin::views::Body::Html(html) = view.body else { panic!("an html body") };
    assert!(html.contains("Nom ambigü [N4]"));

    let goto = r#"{"action":"goto","file":"/src/A.java","line":4}"#;
    plugin.handle(REVIEW_VIEW, ViewEvent::Message(goto.into()), &host.invocation()).unwrap();
    assert_eq!(host.opened_locations(), vec![("/project/src/A.java".to_string(), 3, 0)]);
}

#[test]
fn gutter_and_editor_markers_follow_the_review() {
    let (host, mut plugin) = setup();
    plugin.run_command(command::ADD_LINE_COMMENT, &host.invocation(), None).unwrap();
    answer_dialog(&host, &mut plugin, "line-comment", r#"{"type":"submit","text":"Magic number"}"#);

    let doc = Document { path: "/project/src/A.java".into(), language: "java".into(), version: 1, text: SOURCE.into() };
    let actions = plugin.gutter_actions(&doc);
    assert_eq!(actions.len(), 1);
    assert_eq!((actions[0].line, actions[0].tooltip.as_str()), (3, "Magic number"));
    assert_eq!(actions[0].command, command::SHOW_COMMENT);

    let decorations = host.actionable_decorations();
    let marks = decorations.get(&("review-comments".to_string(), "/project/src/A.java".to_string())).unwrap();
    assert_eq!(marks.len(), 1);
    assert_eq!(marks[0].hover.as_deref(), Some("Magic number"));

    // Clicking the gutter icon shows the comment in the tool window.
    plugin.run_command(command::SHOW_COMMENT, &host.invocation(), actions[0].argument.as_deref()).unwrap();
    assert!(host.revealed_views().contains(&REVIEW_VIEW.to_string()));
}

#[test]
fn commands_need_a_project() {
    let (host, mut plugin) = setup();
    host.set_project_root(None);

    let error = plugin.run_command(command::ADD_GENERAL_COMMENT, &host.invocation(), None).unwrap_err();

    assert!(error.to_string().contains("Open a project"));
}

#[test]
fn reviews_changed_elsewhere_are_reloaded() {
    let external = r#"{"id":"r1","lineComments":[],"repeatedComments":[],"generalComments":[{"id":"g1","comment":"From IntelliJ","isImportant":false}]}"#;
    // Batches without `project` (optional in the API) name the project by their paths.
    for project in [Some("/project".to_owned()), None] {
        let (host, mut plugin) = setup();
        plugin.run_command(command::SHOW_REVIEW, &host.invocation(), None).unwrap();
        host.add_file(json::REVIEW_FILE, external);

        let changed = openidea_plugin::FilesChanged {
            project,
            generation: None,
            created: Vec::new(),
            modified: vec!["/project/.review.json".into()],
            removed: Vec::new(),
        };
        plugin.handle_events(&[openidea_plugin::Event::FilesChanged(changed)], &host.invocation());

        let view = plugin.render(REVIEW_VIEW, None, &host.invocation()).unwrap();
        let openidea_plugin::views::Body::Html(html) = view.body else { panic!("an html body") };
        assert!(html.contains("From IntelliJ"), "{html}");
    }
}

#[test]
fn markers_left_by_a_reclaimed_instance_are_cleared() {
    let (host, mut plugin) = setup();
    plugin.run_command(command::ADD_LINE_COMMENT, &host.invocation(), None).unwrap();
    answer_dialog(&host, &mut plugin, "line-comment", r#"{"type":"submit","text":"Magic number"}"#);
    assert_eq!(host.actionable_decorations().len(), 1);

    // OpenIDEA reclaims the idle instance but keeps its markers; meanwhile the
    // comment is deleted elsewhere. The next instance must not keep its marker.
    host.add_file(json::REVIEW_FILE, r#"{"id":"r","lineComments":[],"repeatedComments":[],"generalComments":[]}"#);
    let mut next = CodeReviewPlugin::default();
    next.activate(&host.context("ca.ulaval.glo4002.codereview")).unwrap();

    assert!(host.actionable_decorations().values().all(Vec::is_empty), "{:?}", host.actionable_decorations());
}

#[test]
fn a_comment_submitted_to_an_expired_dialog_is_reported() {
    let (host, mut plugin) = setup();
    plugin.run_command(command::ADD_GENERAL_COMMENT, &host.invocation(), None).unwrap();
    let closed = ViewEvent::Other { kind: "closed".into(), data: "{}".into() };
    plugin.handle("general-comment", closed, &host.invocation()).unwrap();

    let submit = r#"{"type":"submit","text":"Bon travail"}"#;
    let error = plugin.handle("general-comment", ViewEvent::Message(submit.into()), &host.invocation()).unwrap_err();

    assert!(error.to_string().contains("Bon travail"), "{error}");
}

#[test]
fn editing_a_deleted_comment_opens_no_dialog() {
    let (host, mut plugin) = setup();

    let error = plugin.run_command(command::EDIT_COMMENT, &host.invocation(), Some("gone")).unwrap_err();

    assert!(error.to_string().contains("deleted"), "{error}");
    assert!(host.revealed_views().is_empty());
    assert!(host.storage().is_empty());
}
