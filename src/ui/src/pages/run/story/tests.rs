//! The story of the open run, on made-up entries, on nsh's headless engine.

use flow_api::{Entry, Outcome, Point, Said, Status, Theme, What};
use nsh_core::FontFeatureSettings;
use nsh_testing::{Headless, WAIT};

use crate::look::UNJOINED;
use crate::scene::{SceneProps, packed, says, shown, start};
use crate::store::Feed;

/// The width of a window with room for every column.
const WIDE: f32 = 1440.0;

/// The scene, with the run open at work, the entries `story` of its journal read, its stream `feed`.
fn story(story: Vec<Entry>, feed: Feed) -> Headless {
    start(
        WIDE,
        SceneProps {
            detail: Some(shown(Status::Working, Vec::new())),
            story: Some(story),
            feed,
            ..SceneProps::default()
        },
    )
}

/// Where the text `text` is among the texts of the screen.
fn at(app: &Headless, text: &str) -> Option<usize> {
    app.screen().texts().iter().position(|shown| *shown == text)
}

#[test]
fn the_newest_entry_comes_first_with_who_it_is_from() -> Result<(), String> {
    let app = &mut story(
        vec![
            says(1, "lead", "The plan is made."),
            says(2, "maintainer", "Go on."),
            says(3, "write", "The part is written."),
        ],
        Feed::Live,
    );

    app.wait_for("text:The plan is made.")?;
    assert!(at(app, "The part is written.") < at(app, "Go on."));
    assert!(at(app, "Go on.") < at(app, "The plan is made."));
    assert!(app.shows("You"));
    assert!(app.shows("To write"));
    assert!(app.shows("write, done"));
    Ok(())
}

/// flow does the task itself, and its report has no point.
#[test]
fn a_report_of_flow_says_why_it_is_red_or_that_it_is_done() -> Result<(), String> {
    let of_flow = |n, outcome, summary: &str| {
        let mut entry = says(n, "publish", summary);

        entry.from = "flow".to_owned();

        if let What::Report { report, .. } = &mut entry.what {
            report.outcome = outcome;
        }

        entry
    };
    let red = "These checks are red:\n- build: https://example.com/job/1\n\n~~~\nerror: one\n  error: two\n~~~";
    let mut app = story(
        vec![
            of_flow(1, Outcome::Failed, red),
            of_flow(2, Outcome::Done, "It is merged: https://example.com/1"),
        ],
        Feed::Live,
    );

    app.wait_for("text:publish, failed")?;
    app.wait_for("text:These checks are red:")?;
    // The end of a log keeps its lines.
    app.wait_for("text:error: one\n  error: two")?;
    assert!(app.shows("publish, done"));
    assert!(app.shows("flow"));
    Ok(())
}

#[test]
fn a_report_shows_its_points_with_their_keys() -> Result<(), String> {
    let mut reported = says(1, "review", "One thing to fix.");

    if let What::Report { report, .. } = &mut reported.what {
        report.points = vec![Point::new(
            "remark",
            [
                ("text", Said::from("The name is wrong.")),
                ("where", Said::from("src/lib.rs:3")),
                (
                    "names",
                    Said::Texts(vec!["since".to_owned(), "from".to_owned()]),
                ),
                ("none", Said::Texts(Vec::new())),
            ],
        )];
    }

    let mut app = story(vec![reported], Feed::Live);

    app.wait_for("text:remark")?;
    app.wait_for("text:text: The name is wrong.")?;
    app.wait_for("text:where: src/lib.rs:3")?;
    app.wait_for("text:names: since, from")?;
    assert!(!app.shows("none:"));
    Ok(())
}

#[test]
fn a_long_text_is_folded_until_it_is_shown_whole() -> Result<(), String> {
    let lines: Vec<String> = (1..=12).map(|n| format!("Step {n} is done.")).collect();
    let mut app = story(vec![says(1, "write", &lines.join("\n\n"))], Feed::Live);

    app.wait_for("text:Step 1 is done.")?;
    assert!(!app.shows("Step 12 is done."));

    app.press("role:button[Show all]")?;
    app.wait_for("text:Step 12 is done.")?;
    app.press("role:button[Show less]")?;
    app.wait_for_gone("text:Step 12 is done.", WAIT)?;
    app.wait_for("role:button[Show all]")
}

#[test]
fn older_entries_are_read_only_when_there_are_and_the_stream_is_live() -> Result<(), String> {
    let later = || vec![says(21, "write", "The last one.")];
    let mut live = story(later(), Feed::Live);

    live.wait_for("role:button[Older entries]")?;
    assert!(live.screen().enabled("role:button[Older entries]")?);

    let mut lost = story(later(), Feed::Lost("a cut".to_owned()));

    lost.wait_for("role:button[Older entries]")?;
    assert!(!lost.screen().enabled("role:button[Older entries]")?);

    let mut whole = story(vec![says(1, "write", "The first one.")], Feed::Live);

    whole.wait_for("text:The first one.")?;
    assert!(!whole.shows("Older entries"));
    Ok(())
}

#[test]
fn nothing_is_shown_while_nothing_is_read() -> Result<(), String> {
    let mut app = start(
        WIDE,
        SceneProps {
            detail: Some(shown(Status::Working, Vec::new())),
            feed: Feed::Live,
            ..SceneProps::default()
        },
    );

    app.wait_for("text:4thlabs/flow #3, workflow review")?;
    assert!(!app.shows("Older entries"));
    assert!(!app.shows("write, done"));
    Ok(())
}

#[test]
fn a_text_loads_no_image_and_shows_its_html_as_text() -> Result<(), String> {
    let text = "An image: ![the map](https://example.com/map.png?seen=1)\n\nAnd <b>bold</b> HTML.";
    let mut app = story(vec![says(1, "write", text)], Feed::Live);

    // The image is its alt text, in its line.
    app.wait_for("text:An image: the map")?;
    assert_eq!(app.screen().count("role:image")?, 0);
    assert!(app.shows("And <b>bold</b> HTML."));
    Ok(())
}

#[test]
fn a_text_keeps_its_dollars_and_its_escapes_as_it_holds_no_formula() -> Result<(), String> {
    let text = "The path is $CARGO_HOME/$NAME, \\(a\\) too.\n\nIt was $HOME/bin:$PATH before.";
    let mut app = story(vec![says(1, "write", text)], Feed::Live);

    app.wait_for("text:It was $HOME/bin:$PATH before.")?;
    app.wait_for("text:The path is $CARGO_HOME/$NAME, (a) too.")
}

#[test]
fn a_press_opens_a_link_of_the_web_or_of_a_mail_and_no_other() -> Result<(), String> {
    let text = "[the page](https://example.com/a?b=1), [the mail](mailto:a@example.com), \
                [the plain](HTTP://example.com/), [the call](tel:+15550100), [the editor](vscode://file/a), \
                [the script](javascript:alert(1)), [the file](docs/ui.md)";
    let mut app = story(vec![says(1, "write", text)], Feed::Live);

    app.wait_for("text:the page")?;

    for link in ["script", "call", "editor", "file", "page", "mail", "plain"] {
        app.press(&format!("text:the {link}"))?;
    }

    app.wait_until("the links opened", WAIT, |screen| {
        screen.opened_urls()
            == [
                "https://example.com/a?b=1",
                "mailto:a@example.com",
                "HTTP://example.com/",
            ]
    })
}

#[test]
fn the_story_of_a_run_that_leaves_the_list_goes_with_it() -> Result<(), String> {
    let mut app = start(
        WIDE,
        SceneProps {
            detail: Some(shown(Status::Working, Vec::new())),
            story: Some(vec![says(21, "write", "The last one.")]),
            feed: Feed::Live,
            then: vec![Vec::new()],
            ..SceneProps::default()
        },
    );

    app.wait_for("text:The last one.")?;
    app.press("label:Change the runs")?;
    app.wait_for("text:Open a run to see it here.")?;
    assert!(!app.shows("The last one."));
    assert!(!app.shows("Older entries"));
    Ok(())
}

#[test]
fn the_words_of_the_user_keep_their_lines() -> Result<(), String> {
    let mut app = story(
        vec![says(1, "maintainer", "Which one? a\nWhy? Both compile.")],
        Feed::Live,
    );

    app.wait_for("text:Which one? a\nWhy? Both compile.")
}

/// Overpass Mono joins `->` into one sign of one column, and `fi` into another: code is shown as it is written.
#[test]
fn the_code_of_a_text_joins_no_signs() -> Result<(), String> {
    let words = "`a -> b`\n\n```\nfile -> fixed\n```\n";
    let mut app = story(vec![says(1, "write", words)], Feed::Live);

    for code in ["a -> b", "file -> fixed"] {
        let code = format!("text:{code}");

        app.wait_for(&code)?;
        assert_eq!(
            app.screen().span_style(&code)?.font_feature_settings,
            FontFeatureSettings::parse(UNJOINED).expect("features in CSS"),
            "{code}"
        );
    }

    Ok(())
}

/// nsh has colours of its own for them, which the theme replaces.
#[test]
fn the_code_and_the_links_of_a_text_are_in_the_colours_of_the_theme() -> Result<(), String> {
    let theme = Theme::default();
    let words = "`code`\n\n[link](https://example.com)";
    let mut app = story(vec![says(1, "write", words)], Feed::Live);

    app.wait_for("text:link")?;

    let code = app.screen().span_style("text:code")?;

    assert_eq!(
        code.background.map(|ground| ground.color.0),
        Some(packed(theme.well))
    );
    assert_eq!(
        app.screen().span_style("text:link")?.color.0,
        packed(theme.working)
    );
    Ok(())
}
