//! End-to-end tests of the packaged plugin in OpenIDEA's real plugin host
//! (wasmtime, manifest validation, capabilities, events): everything but the
//! visuals and the dialog page's script.
//!
//! They run inside an OpenIDEA source checkout, as a module of its
//! `crates/ide-host/tests/plugins.rs`, to reuse that file's `fixture`. See
//! "Testing in OpenIDEA's plugin host" in the README. Run `./package.sh` first:
//! they install `build/package`.

use super::*;
use serde_json::{Value, json};

const ID: &str = "ca.ulaval.glo4002.codereview";

/// `build/package` of this plugin, found from this file's own path.
fn package() -> PathBuf {
    Path::new(file!()).parent().unwrap().join("../build/package")
}

fn source() -> String {
    (1..=30).map(|i| format!("    int line{i} = {i};\n")).collect()
}

fn setup() -> Fixture {
    let f = fixture(Limits::default());
    std::fs::write(f.project.join("src/A.java"), source()).unwrap();
    let info = f.install(&package());
    assert!(info.error.is_none(), "{:?}", info.error);
    assert_eq!(f.status(ID), PluginStatus::Active, "activated on startup-finished");
    f
}

fn editor(f: &Fixture, first: u32, last: u32) -> EditorContext {
    f.workspace.open("src/A.java", &[(first, 0, last, 4)])
}

fn run_with(
    f: &Fixture,
    cmd: &str,
    arg: Option<&str>,
    editor: Option<&EditorContext>,
) -> Result<Option<String>, String> {
    let inv = Invocation { editor: editor.cloned(), ..f.inv() };
    f.host.run_command(ID, cmd, arg, inv).map_err(|e| e.message)
}

fn send(f: &Fixture, view: &str, message: Value) {
    let event = ide_plugin::ViewEvent::Message { text: message.to_string() };
    f.host.view_event(ID, view, event, f.inv()).unwrap();
}

fn close(f: &Fixture, view: &str) {
    f.host.view_event(ID, view, ide_plugin::ViewEvent::Closed, f.inv()).unwrap();
}

/// Views revealed and messages posted to views since the last call.
fn ui_events(f: &Fixture) -> (Vec<String>, Vec<(String, Value)>) {
    let (mut revealed, mut messages) = (Vec::new(), Vec::new());
    for (_, e) in f.take_events() {
        match e {
            PluginEvent::RevealView { plugin_id, view } if plugin_id == ID => revealed.push(view),
            PluginEvent::ViewMessage { plugin_id, view, message } if plugin_id == ID => {
                messages.push((view, serde_json::from_str(&message).unwrap()))
            }
            _ => {}
        }
    }
    (revealed, messages)
}

fn review(f: &Fixture) -> Value {
    serde_json::from_str(&std::fs::read_to_string(f.project.join(".review.json")).unwrap()).unwrap()
}

fn review_html(f: &Fixture) -> String {
    let view = f.host.render_view(ID, "review", None, f.inv()).unwrap();
    match view.body {
        ide_plugin::ViewBody::Html(page) => page,
        other => panic!("{other:?}"),
    }
}

fn gutter(f: &Fixture) -> Vec<ide_plugin::language_features::GutterAction> {
    let doc = ide_plugin::ProviderDocument {
        path: f.project.join("src/A.java"),
        language: "java".into(),
        version: 1,
        text: source(),
    };
    f.host
        .language_gutter_actions(&doc, Some(&f.project))
        .into_iter()
        .filter(|(p, _)| p == ID)
        .map(|(_, a)| a)
        .collect()
}

fn decorated_lines(f: &Fixture) -> Vec<(u32, u32)> {
    let sets = f.host.decoration_sets();
    let Some(sets) = sets.get(ID) else { return Vec::new() };
    let mut lines: Vec<_> = sets
        .iter()
        .filter(|s| s.set_id == "review-comments")
        .flat_map(|s| s.items.iter().map(|i| (i.range.start.line, i.range.end.line)))
        .collect();
    lines.sort();
    lines
}

#[test]
fn codereview_manifest_registers_every_contribution() {
    let f = setup();
    assert_eq!(
        f.command_titles(ID),
        [
            "Add Line Comment",
            "Add Example to Repeated Comment",
            "Add General Comment",
            "Generate Report",
            "Show Review",
            "Show Comment in Review",
            "Edit Comment"
        ]
    );
    let mut keys: Vec<_> = f
        .host
        .ui_items("keymaps")
        .into_iter()
        .filter(|k| k.plugin_id == ID)
        .map(|k| (k.decl["command"].as_str().unwrap().to_owned(), k.decl["key"].as_str().unwrap().to_owned()))
        .collect();
    keys.sort();
    assert_eq!(
        keys,
        [
            ("add-general-comment".to_owned(), "Ctrl+Alt+Shift+4".to_owned()),
            ("add-line-comment".to_owned(), "Ctrl+Alt+Shift+6".to_owned()),
            ("add-repeated-comment".to_owned(), "Ctrl+Alt+Shift+5".to_owned()),
        ]
    );
    for point in ["menus", "views", "dialogs", "settings", "markerIcons"] {
        assert!(f.host.ui_items(point).iter().any(|i| i.plugin_id == ID), "no {point}");
    }
    let dialogs: Vec<_> = f.host.ui_items("dialogs").into_iter().filter(|d| d.plugin_id == ID).map(|d| d.key).collect();
    assert_eq!(dialogs.len(), 4, "{dialogs:?}");
    let settings = f.host.ui_items("settings").into_iter().find(|s| s.plugin_id == ID).unwrap();
    let props = settings.decl["properties"].as_array().unwrap();
    let rules = props.iter().find(|p| p["key"] == "predefinedComments").expect("predefinedComments");
    assert_eq!(rules["default"].as_array().unwrap().len(), 72);
    assert_eq!(f.host.assets(ID, "markerIcon/").unwrap().len() >= 2, true);
}

#[test]
fn codereview_full_review_flow() {
    let f = setup();

    // Add Line Comment on lines 3–4 (0-based 2–3): the dialog opens with the
    // predefined comments, and again when its page asks with `ready`.
    let e = editor(&f, 2, 3);
    f.take_events();
    assert_eq!(run_with(&f, "add-line-comment", None, Some(&e)).unwrap(), None);
    let (revealed, messages) = ui_events(&f);
    assert_eq!(revealed, ["line-comment"]);
    assert_eq!(messages.len(), 1, "{messages:?}");
    assert_eq!(messages[0].1["mode"], "line");
    assert_eq!(messages[0].1["subtitle"], "Adding line comment for A.java:3-4");
    assert_eq!(messages[0].1["choices"].as_array().unwrap().len(), 72);
    send(&f, "line-comment", json!({"type": "ready"}));
    let (_, messages) = ui_events(&f);
    assert_eq!(messages[0].0, "line-comment");
    assert_eq!(messages[0].1["mode"], "line");

    send(&f, "line-comment", json!({"type": "submit", "text": "Bad name", "important": true}));
    close(&f, "line-comment");
    let r = review(&f);
    let line = &r["lineComments"][0];
    assert_eq!((line["comment"].as_str(), line["isImportant"].as_bool()), (Some("Bad name"), Some(true)));
    assert_eq!(
        (line["fileRelativePath"].as_str(), line["lineStart"].as_u64(), line["lineEnd"].as_u64()),
        (Some("/src/A.java"), Some(3), Some(4))
    );
    assert!(line["snippet"].as_str().unwrap().starts_with("int line1 = 1;"), "{line}");
    let line_id = line["id"].as_str().unwrap().to_owned();

    // Markers: an editor decoration on lines 2–3 and a gutter icon on line 2.
    assert_eq!(decorated_lines(&f), [(2, 3)]);
    let actions = gutter(&f);
    assert_eq!(actions.len(), 1, "{actions:?}");
    assert_eq!((actions[0].line, actions[0].command.as_str()), (2, "show-comment"));
    assert_eq!(actions[0].argument.as_deref(), Some(line_id.as_str()));
    let sets = f.host.decoration_sets();
    let item = &sets[ID][0].items[0];
    let labels: Vec<_> = item.actions.iter().map(|a| a.label.as_str()).collect();
    assert_eq!(labels, ["Show in review", "Edit"]);

    // The review tool window lists it; Repeated turns it into a repeated comment.
    let html = review_html(&f);
    assert!(html.contains("Bad name") && html.contains("A.java"), "{html}");
    send(&f, "review", json!({"action": "repeated", "id": line_id}));
    let r = review(&f);
    assert_eq!(r["lineComments"].as_array().unwrap().len(), 0);
    assert_eq!(r["repeatedComments"][0]["examples"].as_array().unwrap().len(), 1);
    let repeated_id = r["repeatedComments"][0]["id"].as_str().unwrap().to_owned();

    // Add Example to Repeated Comment on line 11: choose that comment.
    let e = editor(&f, 10, 10);
    f.take_events();
    run_with(&f, "add-repeated-comment", None, Some(&e)).unwrap();
    let (revealed, messages) = ui_events(&f);
    assert_eq!(revealed, ["repeated-comment"]);
    assert_eq!(messages[0].1["mode"], "choose");
    assert_eq!(messages[0].1["choices"][0]["key"], repeated_id.as_str());
    send(&f, "repeated-comment", json!({"type": "submit", "choice": repeated_id}));
    close(&f, "repeated-comment");
    let r = review(&f);
    let examples = r["repeatedComments"][0]["examples"].as_array().unwrap();
    assert_eq!(examples.len(), 2);
    assert_eq!(examples[1]["lineStart"], 11);
    assert_eq!(decorated_lines(&f), [(2, 3), (10, 10)]);

    // Add General Comment.
    f.take_events();
    run_with(&f, "add-general-comment", None, None).unwrap();
    let (revealed, messages) = ui_events(&f);
    assert_eq!(revealed, ["general-comment"]);
    assert_eq!(messages[0].1["mode"], "text");
    send(&f, "general-comment", json!({"type": "submit", "text": "Good tests overall", "important": false}));
    close(&f, "general-comment");
    let general_id = review(&f)["generalComments"][0]["id"].as_str().unwrap().to_owned();

    // Edit from the tool window (and the hover card's command, with the id).
    f.take_events();
    send(&f, "review", json!({"action": "edit", "id": general_id}));
    let (revealed, messages) = ui_events(&f);
    assert_eq!(revealed, ["edit-comment"]);
    assert_eq!(messages[0].1["text"], "Good tests overall");
    send(&f, "edit-comment", json!({"type": "submit", "text": "Great tests", "important": true}));
    close(&f, "edit-comment");
    let r = review(&f);
    assert_eq!(r["generalComments"][0]["comment"], "Great tests");
    assert_eq!(r["generalComments"][0]["isImportant"], true);
    f.take_events();
    run_with(&f, "edit-comment", Some(&repeated_id), None).unwrap();
    let (revealed, messages) = ui_events(&f);
    assert_eq!(revealed, ["edit-comment"]);
    assert_eq!(messages[0].1["text"], "Bad name");
    close(&f, "edit-comment");

    // Show Comment (gutter click) reveals the tool window.
    f.take_events();
    run_with(&f, "show-comment", Some(&repeated_id), None).unwrap();
    let (revealed, _) = ui_events(&f);
    assert_eq!(revealed, ["review"]);

    // Go to code opens the file at the line.
    f.take_events();
    send(&f, "review", json!({"action": "goto", "file": "/src/A.java", "line": 11}));
    let opened: Vec<_> = f
        .take_events()
        .into_iter()
        .filter_map(|(_, e)| match e {
            PluginEvent::OpenLocation { plugin_id, path, line, .. } if plugin_id == ID => Some((path, line)),
            _ => None,
        })
        .collect();
    assert_eq!(opened.len(), 1, "{opened:?}");
    assert!(format!("{:?}", opened[0].0).contains("A.java"), "{opened:?}");

    // Unrepeat one example, then remove the resulting line comment.
    send(
        &f,
        "review",
        json!({"action": "unrepeatedOnce", "id": repeated_id,
        "example": {"file": "/src/A.java", "start": 11, "end": 11}}),
    );
    let r = review(&f);
    assert_eq!(r["repeatedComments"][0]["examples"].as_array().unwrap().len(), 1);
    assert_eq!(r["lineComments"][0]["lineStart"], 11);
    let new_line_id = r["lineComments"][0]["id"].as_str().unwrap().to_owned();
    send(&f, "review", json!({"action": "remove", "id": new_line_id}));
    assert_eq!(review(&f)["lineComments"].as_array().unwrap().len(), 0);
    assert_eq!(decorated_lines(&f), [(2, 3)]);

    // Generate Report.
    let message = run_with(&f, "generate-report", None, None).unwrap();
    assert_eq!(message.as_deref(), Some("Report written to review-html/index.html"));
    let report = std::fs::read_to_string(f.project.join("review-html/index.html")).unwrap();
    assert!(report.starts_with("<!DOCTYPE html>") || report.starts_with("<html"), "{}", &report[..80]);
    assert!(report.contains("Bad name") && report.contains("Great tests"));

    // Nothing failed inside the plugin.
    let stats = f.host.info_of(ID).unwrap().stats;
    assert_eq!(stats.errors, 0, "{stats:?}");
    assert_eq!(f.status(ID), PluginStatus::Active);
}

#[test]
fn codereview_uses_the_users_predefined_comments() {
    let f = setup();
    let mut values = serde_json::Map::new();
    values.insert("predefinedComments".into(), json!(["Custom rule", "Another"]));
    f.workspace.settings.lock().insert(ID.into(), values.clone());
    f.workspace.global_settings.lock().insert(ID.into(), values);
    let e = editor(&f, 0, 0);
    f.take_events();
    run_with(&f, "add-line-comment", None, Some(&e)).unwrap();
    let (_, messages) = ui_events(&f);
    let labels: Vec<_> =
        messages[0].1["choices"].as_array().unwrap().iter().map(|c| c["label"].as_str().unwrap()).collect();
    assert_eq!(labels, ["Custom rule", "Another"]);
}

#[test]
fn codereview_follows_review_file_changes_made_elsewhere() {
    for with_project in [true, false] {
        follows_changes(with_project);
    }
}

fn follows_changes(with_project: bool) {
    let f = setup();
    // Activate, then let another tool (IntelliJ, git) write the review file.
    run_with(&f, "show-review", None, None).unwrap();
    let external = json!({
        "id": "r1",
        "lineComments": [{"id": "c1", "comment": "From IntelliJ", "isImportant": false,
            "fileRelativePath": "/src/A.java", "lineStart": 5, "lineEnd": 6, "snippet": "x"}],
        "repeatedComments": [],
        "generalComments": []
    });
    std::fs::write(f.project.join(".review.json"), external.to_string()).unwrap();
    f.host.post_events(
        Some("main"),
        vec![WorkbenchEvent::FilesChanged(ide_plugin::FilesChanged {
            project: with_project.then(|| to_ipc(&f.project)),
            modified: vec![to_ipc(&f.project.join(".review.json"))],
            ..Default::default()
        })],
    );
    f.host.flush_events();
    assert!(f.host.wait_events(Duration::from_secs(10)));
    assert!(eventually(|| review_html(&f).contains("From IntelliJ")));
    assert!(eventually(|| decorated_lines(&f) == [(4, 5)]), "{:?}", decorated_lines(&f));

    // A blank submission changes nothing; Cancel just closes.
    let e = editor(&f, 0, 0);
    run_with(&f, "add-line-comment", None, Some(&e)).unwrap();
    send(&f, "line-comment", json!({"type": "submit", "text": "   "}));
    close(&f, "line-comment");
    assert_eq!(review(&f)["lineComments"].as_array().unwrap().len(), 1);
    assert_eq!(f.host.info_of(ID).unwrap().stats.errors, 0);
}
