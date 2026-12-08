# Code Review Report for OpenIDEA

The [OpenIDEA](https://github.com/l0ng-ai/openidea) version of this repository's
IntelliJ plugin. It shares the IntelliJ plugin's review file (`.review.json`)
and its HTML report, so a review started in one IDE carries on in the other.

OpenIDEA cannot load IntelliJ plugins: its plugins are sandboxed WebAssembly
components with their own API. This folder is therefore a separate plugin,
written in Rust against the OpenIDEA plugin SDK.

## Using it

| Action | Where | IntelliJ equivalent |
|---|---|---|
| Add Line Comment | Tools menu, editor context menu › Code Review, `Ctrl+Alt+Shift+6` | `Ctrl+6` |
| Add Example to Repeated Comment | Tools menu, editor context menu, `Ctrl+Alt+Shift+5` | `Ctrl+5` |
| Add General Comment | Tools menu, editor context menu, `Ctrl+Alt+Shift+4` | `Ctrl+4` |
| Generate Report | Tools menu: writes `review-html/index.html` | same |
| Review tool window | right side bar (Show Review): edit, delete, repeat, unrepeat, go to code | same |
| Gutter icons on commented lines | click one to show its comment in the tool window | same |
| Marked lines with a hover card | Show in review / Edit buttons | new |
| Predefined comments | Settings › Plugins › Code Review Report | Settings › Tools › Code Review |

In the line comment dialog, type to filter the predefined comments, use the
arrow keys to move in the list and Enter to pick one. `Ctrl+I` toggles
"important"; in the multi-line dialogs `Ctrl+Enter` confirms.

**Shortcuts:** the IntelliJ plugin's `Ctrl+6/5/4` are "go to bookmark" in
OpenIDEA's default keymap, and OpenIDEA drops a plugin shortcut that is already
taken, so this version uses `Ctrl+Alt+Shift+6/5/4`, free in every keymap preset
of OpenIDEA 0.1.58. To use other keys, rebind the commands in Settings › Keymap
(search "Code Review").

## Building and installing

Needs Rust with the `wasm32-wasip2` target (`rustup target add wasm32-wasip2`).

```sh
./package.sh     # → build/ca.ulaval.glo4002.codereview-<version>.oiplugin
cargo test       # unit tests, mock-IDE tests, parity with the IntelliJ plugin
```

Install the package with Settings › Plugins › _Install Plugin from Package
File…_. It is not signed, so OpenIDEA warns before installing it, and
then asks you to approve the plugin's capabilities.

During development, `package.sh` also leaves `dist/plugin.wasm` here, so this
folder can be installed with _Install Plugin from Disk…_ or linked with
OpenIDEA's `openidea-plugin link` tool, then reloaded after each build.

### Testing in OpenIDEA's plugin host

`cargo test` runs the plugin against the SDK's mock IDE. `host-tests/`
installs the packaged plugin in OpenIDEA's real plugin host instead (wasmtime,
manifest validation, capabilities, events) and runs the whole review flow:
every command and dialog, the tool window, gutter icons, editor highlights,
and reloading when `.review.json` changes elsewhere. They are not run by CI:
they need an OpenIDEA source checkout, and its first build is long.

```sh
./package.sh
plugin=$PWD
# Once: an OpenIDEA checkout next to this repository.
git clone --depth 1 --branch v0.1.58 https://github.com/l0ng-ai/openidea ../../openidea-src
cd ../../openidea-src
# The tests reuse the fixture of the host's own plugin tests (added once).
grep -q codereview_e2e crates/ide-host/tests/plugins.rs ||
  printf '\n#[path = "%s"]\nmod codereview_e2e;\n' "$plugin/host-tests/codereview_e2e.rs" \
    >> crates/ide-host/tests/plugins.rs
CODEREVIEW_PACKAGE=$plugin/build/package cargo test -p ide-host --test plugins codereview
```

Use the tag that `Cargo.toml` pins. Neither these tests nor `cargo test` run
the dialog page's script (`web/dialog.js`) or show how things look: check those
in the IDE.

### Target API

`Cargo.toml` pins the SDK to the OpenIDEA release `v0.1.58`, which implements
plugin API **1.21**, and `plugin.toml` requires `engines.openidea = "^1.21"`.
An IDE implementing an older API refuses the plugin. To move to a newer API,
change the tag in `Cargo.toml` and `engines.openidea` together. OpenIDEA's
plugin API is still marked as a preview.

## Design

```
src/
  model.rs     the review and its operations (port of app/model/*.kt)
  json.rs      .review.json, in the IntelliJ plugin's exact format
  context.rs   the selected lines and their snippet (LineContextExtractor.kt)
  report.rs    the HTML report (HtmlReviewBuilderV2.kt), CSS/JS in report/
  preview.rs   the tool window's HTML (tool mode of HtmlReviewBuilder.kt)
  dialogs.rs   what the dialog page and the plugin say to each other
  text.rs      Kotlin's trimMargin/trimIndent, reproduced exactly
  ide.rs       review file I/O, gutter icons, editor markers, settings
  lib.rs       the plugin's entry points: commands, views, events
web/           the comment dialogs (one page for the four dialogs)
host-tests/    end-to-end tests in OpenIDEA's real plugin host (see above)
```

Everything except `ide.rs` and `lib.rs` is plain Rust with no IDE calls.
`tests/plugin.rs` runs the commands, dialogs and tool window against the
SDK's mock IDE; `host-tests/` runs the package in OpenIDEA's own host.

**How the IntelliJ features map to OpenIDEA**

- *Swing dialogs* become web pages declared as `[[contributes.dialogs]]`. The
  page sends `ready`; the plugin answers with what to show; the page sends
  `submit` and closes. What a dialog is open for is kept in plugin storage,
  because OpenIDEA may drop an idle plugin instance while the user types.
- *The tool window* is an `html` view. Its links post JSON actions to the
  plugin instead of the `command:args` URLs the Swing HTML viewer used.
- *Gutter markers* are `gutter-actions` with the IntelliJ plugin's SVG icons.
  OpenIDEA asks for them again when a file is edited or its editor is shown
  again (switching back to its tab), not when the review changes, and API 1.21
  has no call to ask for a refresh. So commented lines are also marked with
  editor decorations, which the plugin updates as soon as the review changes.
- *Reloading on window focus* becomes a subscription to changes of
  `.review.json`. Every change also re-reads the file first, so edits made
  elsewhere (another IDE, git) are not overwritten.

### Shared with the IntelliJ plugin

These are copies of the IntelliJ plugin's code. `src/intellij_parity.rs`
fails when they drift apart:

- `src/report/report.css` and `report.js` are the `css()` and `js()` strings of
  `HtmlReviewBuilderV2.kt`, after `trimIndent()`. To update them, copy the
  Kotlin strings' content and remove their common indentation.
- The default predefined comments in `settings.schema.json` are
  `DEFAULT_RULES` of `SettingsPersistence.kt`.

The report's HTML templates are ported by hand, line for line. When changing
`HtmlReviewBuilderV2.kt`, change `report.rs` the same way.

`tests/fixtures/intellij.review.json` is a review written by the IntelliJ
plugin; the tests check that it is read and written back byte for byte.

### Report golden test

`report::tests::matches_the_kotlin_report` compares the report of
`tests/fixtures/report.review.json` with the Kotlin builder's, byte for byte.
It is ignored until `tests/fixtures/report.html` exists. Generating that file
needs the IntelliJ plugin's Gradle build (online, for the IntelliJ SDK) and
`tests/fixtures/golden/GoldenReport.kt`. This procedure has not been run yet,
so expect to adjust it the first time. From the repository root:

```sh
git worktree add ../golden-report HEAD
cd ../golden-report
mkdir -p src/main/kotlin/golden
cp openidea/tests/fixtures/golden/GoldenReport.kt src/main/kotlin/golden/
cat >> build.gradle.kts <<'EOF'
tasks.register<JavaExec>("goldenReport") {
    dependsOn("classes")
    classpath = sourceSets["main"].runtimeClasspath + sourceSets["main"].compileClasspath
    mainClass.set("golden.GoldenReportKt")
    args("openidea/tests/fixtures/report.review.json", "code-review-report", "report.html", "escape.json")
}
EOF
./gradlew goldenReport
cp report.html "$OLDPWD/openidea/tests/fixtures/report.html"
cat escape.json
cd - && git worktree remove --force ../golden-report
cd openidea && cargo test -- --include-ignored
```

Commit `report.html` once the test passes, and remove the test's `#[ignore]`.
`escape.json` shows how Jackson escapes control characters. If it writes
uppercase hex (`\u001B`), `.review.json` files with such characters will not
round-trip byte for byte, because `serde_json` writes `\u001b`.

### Known differences from the IntelliJ plugin

- The report footer's date is in UTC ("… on 2026-12-08 13:30 UTC"):
  WebAssembly plugins have no time zone.
- The project name in the report is the project folder's name; IntelliJ uses
  its project name, which is usually the same.
- The tool window escapes comment text as HTML; the Swing version did not.
- Command and dialog texts are in English, as in the IntelliJ plugin; the
  report is in French in both.

Both plugins also share these report quirks, which the Rust port keeps to
produce the same reports:

- When the first line of a snippet is blank, the snippet drops it, so its
  line numbers in the report are off by one.
- A snippet line starting with `|` (after blanks) loses it: the templates go
  through nested `trimMargin()` calls.
- `'` is not escaped inside the report's `'…'` attributes.
