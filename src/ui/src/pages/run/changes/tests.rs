//! The tab of the changes on made-up changes, on nsh's headless engine.

use flow_api::{ChangedFile, Changes, FileChange};
use nsh_core::FontFeatureSettings;
use nsh_core::geometry::{point, px};
use nsh_testing::Headless;

use crate::look::UNJOINED;
use crate::scene::{SceneProps, adding, changes, file, start};

/// The tab on `changes`, in a window with room for every column.
fn on(changes: Changes) -> Headless {
    reads(vec![changes])
}

/// The tab on the first of `changes`: each press of `Read again` gives the next ones, as another read would.
fn reads(changes: Vec<Changes>) -> Headless {
    start(
        1440.0,
        SceneProps {
            changes,
            ..SceneProps::default()
        },
    )
}

/// `changes`, with the patch of `long.rs` that adds `added` lines.
fn with_long(added: u32) -> Changes {
    with_file(ChangedFile {
        change: FileChange::Changed,
        ..file(
            "long.rs",
            FileChange::Changed,
            added,
            0,
            Some(adding("long.rs", added)),
        )
    })
}

/// The made-up changes, with `file` in the place of the one of its path.
fn with_file(file: ChangedFile) -> Changes {
    let mut changes = changes();
    let at = changes
        .files
        .iter()
        .position(|known| known.path == file.path);

    changes.files[at.expect("a file of the changes")] = file;
    changes
}

/// Where the top of the text `line` is in the window.
fn top(app: &Headless, line: &str) -> Result<f32, String> {
    let layout = app.screen().layout(&format!("text:{line}"))?;

    Ok(layout
        .ok_or_else(|| format!("no {line}"))?
        .bounds
        .origin
        .y
        .0)
}

/// Opens the long patch of `app`, and scrolls it down to its line 200.
fn scrolled(app: &mut Headless) -> Result<(), String> {
    app.wait_for("label:long.rs")?;
    app.press("label:long.rs")?;
    app.press("text:+450: press to show it.")?;
    app.wait_for("text:line 1")?;
    app.wheel("id:patch", point(px(0.0), px(4_000.0)))?;
    app.wait_for("text:line 200")
}

#[test]
fn the_first_file_is_open_and_a_press_opens_another() -> Result<(), String> {
    let mut app = on(changes());

    // nsh draws the `+` of a line apart from its text.
    app.wait_for("text:line 2")?;
    assert!(app.shows("added.rs") && app.shows("+2"));
    assert!(!app.shows("fn new() {}"));

    app.press("label:new.rs")?;
    app.wait_for("text:fn new() {}")?;
    assert!(app.shows("fn old() {}"));
    assert!(!app.shows("line 2"));
    Ok(())
}

#[test]
fn a_file_with_no_patch_says_why() -> Result<(), String> {
    let mut app = on(changes());

    app.wait_for("text:logo.png")?;
    app.press("label:logo.png")?;
    app.wait_for("text:A binary file: no lines to show.")?;
    app.press("label:lock.json")?;
    app.wait_for("text:Too large to show: +3000 \u{2212}12.")
}

/// flow gives no patch past the bound of its answer, to a file with no line changed as to another: only the one with
/// lines is too large.
#[test]
fn a_file_with_no_line_changed_is_never_too_large() -> Result<(), String> {
    let mut changes = changes();

    changes.files.insert(
        0,
        ChangedFile {
            old_path: Some("before.rs".to_owned()),
            ..file("renamed.rs", FileChange::Renamed, 0, 0, None)
        },
    );

    let mut app = on(changes);

    app.wait_for("text:No line changes.")?;
    app.press("label:lock.json")?;
    app.wait_for("text:Too large to show: +3000 \u{2212}12.")?;
    app.press("label:renamed.rs")?;
    app.wait_for("text:No line changes.")
}

#[test]
fn a_long_patch_opens_folded() -> Result<(), String> {
    let mut app = on(changes());

    app.wait_for("text:long.rs")?;
    app.press("label:long.rs")?;
    app.wait_for("text:+450: press to show it.")?;
    assert!(!app.shows("line 1"));

    app.press("text:+450: press to show it.")?;
    app.wait_for("text:line 1")?;
    app.wait_for("text:+450: press to fold it.")
}

#[test]
fn what_no_commit_holds_is_marked() -> Result<(), String> {
    let mut app = on(changes());

    app.wait_for("text:Not committed")?;

    let texts = app.screen().texts();
    let at = |wanted: &str| texts.iter().position(|text| *text == wanted);

    // Under the file that the worktree changes again, then as a heading of the paths held in no commit only.
    assert_eq!(
        texts
            .iter()
            .filter(|text| **text == "Not committed")
            .count(),
        2
    );
    assert!(at("kept.rs") < at("notes.md"));
    Ok(())
}

#[test]
fn what_is_left_out_is_counted() -> Result<(), String> {
    let mut app = on(Changes {
        left_out: 3,
        ..changes()
    });

    app.wait_for("text:And at least 3 more files.")
}

#[test]
fn a_branch_with_no_change_says_so() -> Result<(), String> {
    let mut app = on(Changes::default());

    app.wait_for("text:No change against main yet.")
}

/// A listing cut before its first file still has changes: it says how many, at least.
#[test]
fn a_branch_whose_files_are_all_left_out_counts_them() -> Result<(), String> {
    let mut app = on(Changes {
        left_out: 16_000,
        ..Changes::default()
    });

    app.wait_for("text:And at least 16000 more files.")?;
    assert!(!app.shows("No change against main yet."));
    Ok(())
}

/// A path takes the width of its row beside its counts, the file open or not: a long line of the file open widens
/// only its own column.
#[test]
fn a_path_keeps_its_width_when_another_file_opens() -> Result<(), String> {
    let mut app = on(changes());
    let width = |app: &nsh_testing::Headless| -> Result<f32, String> {
        let layout = app.screen().layout("text:added.rs")?;

        Ok(layout.ok_or("no path added.rs")?.bounds.size.width.0)
    };

    app.wait_for("text:added.rs")?;

    let before = width(&app)?;

    app.press("label:new.rs")?;
    app.wait_for("text:fn new() {}")?;
    assert!(before > 40.0, "{before}");
    assert_eq!(width(&app)?, before);
    Ok(())
}

/// The features of Overpass Mono that join letters are off in every text of a patch: its lines, their numbers and their
/// signs, what the head of a piece quotes, and the path above each piece of a file in several. The headless engine
/// shapes no font: that each character then takes its column shows in a browser alone.
#[test]
fn no_letters_are_joined_in_a_patch() -> Result<(), String> {
    let pieces = "diff --git a/file.rs b/file.rs\ndeleted file mode 100644\n--- a/file.rs\n+++ /dev/null\n\
                  @@ -7 +0,0 @@ impl Config {\n-first\n\
                  diff --git a/file.rs b/file.rs\nnew file mode 120000\n--- /dev/null\n+++ b/file.rs\n\
                  @@ -0,0 +1 @@\n+office\n";
    let mut app = on(Changes {
        files: vec![file(
            "file.rs",
            FileChange::Changed,
            1,
            1,
            Some(pieces.to_owned()),
        )],
        ..changes()
    });

    app.wait_for("text:first")?;

    for said in [
        "first",
        "office",
        "7",
        "+",
        "\u{2212}",
        "impl Config {",
        "file.rs",
    ] {
        let style = app
            .screen()
            .span_style(&format!("id:patch >> text:{said} >> nth=0"))?;

        assert_eq!(
            style.font_feature_settings,
            FontFeatureSettings::parse(UNJOINED).expect("features in CSS"),
            "{said}"
        );
    }

    Ok(())
}

/// Another file that changes, a path held in no commit and a new first file leave the file that the user opened as it
/// was: unfolded, and scrolled where it was.
#[test]
fn a_read_that_leaves_the_file_open_alone_moves_nothing() -> Result<(), String> {
    let mut other = with_file(file(
        "added.rs",
        FileChange::Added,
        3,
        0,
        Some(adding("added.rs", 3)),
    ));
    let mut first = other.clone();

    other.uncommitted.push("other.md".to_owned());
    first.files.insert(
        0,
        file("a.rs", FileChange::Added, 1, 0, Some(adding("a.rs", 1))),
    );

    let mut app = reads(vec![changes(), other, first]);

    scrolled(&mut app)?;

    let before = top(&app, "line 200")?;

    app.press("label:Read again")?;
    app.wait_for("text:other.md")?;
    assert_eq!(top(&app, "line 200")?, before);

    app.press("label:Read again")?;
    app.wait_for("label:a.rs")?;
    assert_eq!(top(&app, "line 200")?, before);
    assert!(app.shows("+450: press to fold it."));
    assert!(app.screen().selected("label:long.rs")?);
    Ok(())
}

/// The patch of the file that the user opened changes in the same view, at the same place.
#[test]
fn a_read_that_changes_the_file_open_keeps_it_open_at_its_place() -> Result<(), String> {
    let mut app = reads(vec![changes(), with_long(470)]);

    scrolled(&mut app)?;

    let before = top(&app, "line 200")?;

    app.press("label:Read again")?;
    app.wait_for("text:+470: press to fold it.")?;
    assert_eq!(top(&app, "line 200")?, before);

    // The lines of the new patch are there, below.
    app.wheel("id:patch", point(px(0.0), px(9_000.0)))?;
    app.wait_for("text:line 470")
}

/// A short patch that grows past the lines that open folded does not fold under the user, and takes its new height.
#[test]
fn a_patch_that_grows_while_it_shows_does_not_fold() -> Result<(), String> {
    let grown = with_file(file(
        "added.rs",
        FileChange::Added,
        450,
        0,
        Some(adding("added.rs", 450)),
    ));
    let mut app = reads(vec![changes(), grown]);

    app.wait_for("text:line 2")?;
    app.press("label:Read again")?;
    app.wait_for("text:+450")?;
    app.wait_for("text:line 20")?;
    assert!(app.shows("line 1"));
    assert!(!app.shows("+450: press to show it."));
    Ok(())
}

/// The first file is open with no press of the user, and stays open when a new one comes before it. Once the branch
/// changes it no more, the first one opens.
#[test]
fn a_new_first_file_does_not_take_the_place_of_the_one_open() -> Result<(), String> {
    let mut first = changes();
    let mut gone = changes();

    first.files.insert(
        0,
        file("a.rs", FileChange::Added, 1, 0, Some(adding("a.rs", 1))),
    );
    gone.files.remove(0);

    let mut app = reads(vec![changes(), first, gone]);

    app.wait_for("text:line 2")?;
    assert!(app.screen().selected("label:added.rs")?);

    app.press("label:Read again")?;
    app.wait_for("label:a.rs")?;
    assert!(app.screen().selected("label:added.rs")?);
    assert!(app.shows("line 2"));

    app.press("label:Read again")?;
    app.wait_for("text:fn gone() {}")?;
    assert!(app.screen().selected("label:gone.rs")?);
    Ok(())
}

/// A file that shows something else than it did, such as a patch now too large, shows it.
#[test]
fn a_file_open_that_has_no_patch_any_more_says_why() -> Result<(), String> {
    let large = with_file(file("added.rs", FileChange::Added, 2_500, 0, None));
    let larger = with_file(file("added.rs", FileChange::Added, 2_600, 0, None));
    let mut app = reads(vec![changes(), large, larger]);

    app.wait_for("text:line 2")?;
    app.press("label:Read again")?;
    app.wait_for("text:Too large to show: +2500.")?;
    assert!(!app.shows("line 2"));

    app.press("label:Read again")?;
    app.wait_for("text:Too large to show: +2600.")
}
