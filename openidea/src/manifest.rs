//! `plugin.toml` declares what the code implements: the ids, icons and
//! version written in both places must match.

use crate::dialogs::DialogId;
use crate::ide::{EXAMPLE_MARKER_ICON, MARKER_ICON, REVIEW_VIEW, command};

fn manifest() -> toml::Table {
    include_str!("../plugin.toml").parse().expect("plugin.toml is valid TOML")
}

/// The `key` of every `[[contributes.<point>]]` entry.
fn declared(point: &str, key: &str) -> Vec<String> {
    manifest()["contributes"][point]
        .as_array()
        .unwrap_or_else(|| panic!("no contributes.{point}"))
        .iter()
        .map(|entry| entry[key].as_str().unwrap().to_string())
        .collect()
}

#[test]
fn version_is_the_crate_version() {
    assert_eq!(manifest()["version"].as_str(), Some(env!("CARGO_PKG_VERSION")));
}

#[test]
fn commands_are_the_ones_the_plugin_runs() {
    let mut declared = declared("commands", "id");
    let mut handled = command::ALL.map(String::from).to_vec();
    declared.sort();
    handled.sort();
    assert_eq!(declared, handled);
}

#[test]
fn dialogs_and_view_are_the_ones_the_plugin_handles() {
    assert_eq!(declared("dialogs", "id"), DialogId::ALL.map(|d| d.as_str().to_string()));
    assert_eq!(declared("views", "id"), [REVIEW_VIEW]);
}

#[test]
fn gutter_icons_are_declared_marker_icons() {
    assert_eq!(declared("markerIcons", "icon"), [MARKER_ICON, EXAMPLE_MARKER_ICON]);
}
