//! The tab of the findings on made-up kinds of points and reports, on nsh's headless engine.

use std::time::Duration;

use flow_api::{Entry, Outcome, Point, Said};
use nsh_testing::Headless;

use crate::scene::{SceneProps, entry, kinds, reports, start};

/// The tab on `entries`, in a window with room for every column.
fn on(entries: Vec<Entry>) -> Headless {
    reads(1440.0, vec![entries])
}

/// The tab on the first of `read`, in a window `width` wide: each press of `Read again` gives the next entries, as
/// another read would.
fn reads(width: f32, read: Vec<Vec<Entry>>) -> Headless {
    start(
        width,
        SceneProps {
            points: (kinds(), read),
            ..SceneProps::default()
        },
    )
}

/// The long aside of the made-up reports is open.
fn aside_shows(app: &mut Headless) -> Result<(), String> {
    app.wait_until("the aside", Duration::from_secs(5), |screen| {
        let texts = screen.texts();

        texts.iter().any(|text| text.starts_with("A long aside."))
    })
}

#[test]
fn each_kind_shows_its_points_or_none_yet() -> Result<(), String> {
    let mut app = on(reports());

    app.wait_for("text:issue")?;
    assert!(app.shows("A issue.") && app.shows("note") && app.shows("reply"));
    // The id of each issue comes before its text, and the one that the reply names after its own.
    assert!(app.shows("I1  A press is lost.") && app.shows("big"));
    assert!(app.shows("I2  A label is cut."));
    assert!(app.shows("Mended.  I1"));
    assert!(app.shows("where: src/a.rs:12"));
    assert!(app.shows("reply: Mended."));
    assert!(app.shows("None yet."));
    Ok(())
}

#[test]
fn a_long_text_opens_folded() -> Result<(), String> {
    let mut app = on(reports());

    app.wait_for("text:aside: press to show it.")?;
    assert!(!app.shows("A long aside."));

    app.press("text:aside: press to show it.")?;
    aside_shows(&mut app)?;
    app.wait_for("text:aside: press to fold it.")
}

#[test]
fn a_run_with_no_point_yet_says_so_for_each_kind() -> Result<(), String> {
    let mut app = on(Vec::new());

    app.wait_for("text:issue")?;
    assert_eq!(
        app.screen()
            .texts()
            .iter()
            .filter(|text| **text == "None yet.")
            .count(),
        3
    );
    Ok(())
}

/// A later report that tells another point, or what became of this one, leaves a text that the user opened open.
#[test]
fn a_text_that_the_user_opened_stays_open_when_a_report_comes() -> Result<(), String> {
    let text = |said: &str| Said::Text(said.to_owned());
    let mut later = reports();

    later.push(entry(
        3,
        Outcome::Done,
        vec![
            Point::new("note", [("text", text("Seen."))]),
            Point::new("reply", [("issue", text("I2")), ("text", text("Left."))]),
        ],
    ));

    let mut app = reads(1440.0, vec![reports(), later]);

    app.wait_for("text:aside: press to show it.")?;
    app.press("text:aside: press to show it.")?;
    aside_shows(&mut app)?;

    app.press("label:Read again")?;
    app.wait_for("text:reply: Left.")?;
    app.wait_for("text:Seen.")?;
    aside_shows(&mut app)?;
    assert!(app.shows("aside: press to fold it."));
    Ok(())
}

/// A text that the user reads grows past the characters that open folded: it stays open, drawn anew too.
#[test]
fn a_text_that_grows_while_it_shows_does_not_fold() -> Result<(), String> {
    let issue = |aside: &str| {
        let keys = [
            ("id", "I1"),
            ("level", "big"),
            ("text", "Lost."),
            ("aside", aside),
        ];
        let keys = keys.map(|(key, said)| (key, Said::Text(said.to_owned())));

        vec![entry(1, Outcome::Done, vec![Point::new("issue", keys)])]
    };
    let long = "A long aside. ".repeat(30);
    let mut app = reads(1440.0, vec![issue("Short."), issue(&long)]);

    app.wait_for("text:aside: Short.")?;
    app.press("label:Read again")?;
    app.wait_until("the long one", Duration::from_secs(5), |screen| {
        let texts = screen.texts();

        texts.iter().any(|text| text.starts_with("aside: A long"))
    })?;
    app.press("label:Draw again")?;
    aside_shows(&mut app)?;
    assert!(app.shows("aside: press to fold it."));
    Ok(())
}

/// Each text of a point wraps within the panel, a word with no space too, on a wide window and on a phone.
#[test]
fn a_long_text_wraps_within_the_tab() -> Result<(), String> {
    let text = |said: &str| Said::Text(said.to_owned());
    let words = "a title of many words ".repeat(12);
    let path = "src/a_folder_with_no_space/".repeat(9);
    let issue = |id: &str, said: &str| {
        let keys = [
            ("id", text(id)),
            ("level", text("big")),
            ("text", text(said)),
            ("where", text(&path)),
        ];

        Point::new("issue", keys)
    };
    let reply = [
        (
            "issues",
            Said::Texts(vec!["I1".to_owned(), "I2".to_owned()]),
        ),
        ("text", text(&path)),
    ];
    let points = vec![
        issue("I1", &words),
        issue("I2", &path),
        Point::new("reply", reply),
    ];

    for width in [1440.0, 420.0] {
        let mut app = reads(width, vec![vec![entry(1, Outcome::Done, points.clone())]]);

        app.wait_for("text:issue")?;

        // The texts of the panel, from its margin, each in the box it was laid out in, and the long ones on several
        // lines.
        let nodes = app.screen().layout_nodes();
        let texts: Vec<_> = nodes
            .iter()
            .filter(|node| node.text.is_some() && node.bounds.origin.x.0 >= 28.0)
            .map(|node| node.bounds)
            .collect();
        let end = texts.iter().map(|at| at.origin.x.0 + at.size.width.0);
        let tall = texts.iter().filter(|at| at.size.height.0 > 40.0);

        assert!(
            end.fold(0.0, f32::max) <= width - 28.0,
            "{width}: {texts:?}"
        );
        assert!(tall.count() >= 5, "{width}: {texts:?}");
    }

    Ok(())
}
