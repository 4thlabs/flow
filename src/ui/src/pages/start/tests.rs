//! The page that starts a run, on made-up runs and workflows, on nsh's headless engine.

use flow_api::{Theme, WorkflowSummary};
use nsh_base::button;
use nsh_core::prelude::*;
use nsh_engine::EngineConfig;
use nsh_testing::{Headless, WAIT, windowed_root_with};

use super::{Draft, Form, form};
use crate::act::Sending;
use crate::runs::new_run;
use crate::scene::{Calls, SceneProps, run, runs, start};
use crate::store::Feed;

/// The width of a window with room for every column.
const WIDE: f32 = 1440.0;

/// What a made-up flow lists: two workflows it takes, and one it refuses.
fn workflows() -> Vec<WorkflowSummary> {
    let workflow = |name: &str, description: Option<&str>, refused: Option<&str>| WorkflowSummary {
        name: name.to_owned(),
        description: description.map(str::to_owned),
        refused: refused.map(str::to_owned),
        figures: None,
    };

    vec![
        workflow("quick", Some("One agent writes, for a small change."), None),
        workflow(
            "review",
            Some("An agent writes, another one reviews."),
            None,
        ),
        workflow("broken", None, Some("its guard reads no field")),
    ]
}

/// The scene with no run, the stream live, the page that starts a run open, and the stream lost at each other press of
/// `Change the stream`.
fn page() -> Result<Headless, String> {
    let mut app = start(
        WIDE,
        SceneProps {
            feed: Feed::Live,
            listed: Some(workflows()),
            cuts: true,
            ..SceneProps::default()
        },
    );

    app.wait_for("role:button[New run]")?;
    app.press("role:button[New run]")?;
    app.wait_for("role:radio[review]")?;
    Ok(app)
}

/// Types a whole run in the page, in a repository that no run has.
fn fill(app: &mut Headless) -> Result<(), String> {
    app.type_text("label:Repository", "4thlabs/flow")?;
    app.type_text("label:Issue or short name", "#12")?;
    app.press("role:radio[review]")
}

#[test]
fn the_form_starts_empty_and_takes_a_press_once_a_run_is_typed() -> Result<(), String> {
    let mut app = page()?;

    app.wait_for("text:Issue or short name")?;
    assert!(app.shows("What to do"));
    assert!(app.shows("New run"));
    assert!(!app.screen().enabled("role:button[Start the run]")?);

    // Without its subject, there is nothing to start: the brief alone is not its name.
    app.type_text("label:Repository", "4thlabs/flow")?;
    app.press("role:radio[review]")?;
    app.type_text("label:What to do", "Only the UI.")?;
    app.wait_for("text:An agent writes, another one reviews.")?;
    assert!(!app.screen().enabled("role:button[Start the run]")?);

    app.type_text("label:Issue or short name", "#12")?;
    app.wait_until("a run to start", WAIT, |screen| {
        screen.enabled("role:button[Start the run]") == Ok(true)
    })
}

#[test]
fn the_run_does_not_start_while_the_stream_is_not_live() -> Result<(), String> {
    let mut app = page()?;

    fill(&mut app)?;
    app.wait_for("text:An agent writes, another one reviews.")?;
    app.press("label:Change the stream")?;
    app.wait_for("text:Not live")?;
    assert!(!app.screen().enabled("role:button[Start the run]")?);
    Ok(())
}

#[test]
fn a_workflow_that_flow_refuses_says_why_and_is_not_chosen() -> Result<(), String> {
    let mut app = page()?;

    app.wait_for("text:flow refuses broken: its guard reads no field")?;
    assert!(!app.screen().enabled("role:radio[broken]")?);
    assert!(app.screen().enabled("role:radio[quick]")?);
    Ok(())
}

#[test]
fn the_repositories_are_those_of_the_runs_then_another_one() -> Result<(), String> {
    let mut quoll = run("quoll-3", "#3", flow_api::Status::Working);

    quoll.repo = "4thlabs/quoll".to_owned();

    let mut app = start(
        WIDE,
        SceneProps {
            runs: vec![run("flow-12", "#12", flow_api::Status::Working), quoll],
            feed: Feed::Live,
            listed: Some(workflows()),
            ..SceneProps::default()
        },
    );

    app.wait_for("role:button[New run]")?;
    app.press("role:button[New run]")?;
    app.wait_for("role:combobox[Repository]")?;
    assert!(!app.shows("Another repository"));

    app.press("role:combobox[Repository]")?;
    app.wait_for("role:option[4thlabs/quoll]")?;
    assert!(app.shows("4thlabs/flow"));
    app.press("role:option[Another repository]")?;
    app.wait_for("label:Another repository")?;

    // A repository of the runs takes the field away.
    app.press("role:combobox[Repository]")?;
    app.press("role:option[4thlabs/quoll]")?;
    app.wait_for_gone("label:Another repository", WAIT)?;
    assert!(app.shows("4thlabs/quoll"));
    Ok(())
}

#[test]
fn workflows_that_cannot_be_read_are_said() -> Result<(), String> {
    let mut app = start(
        WIDE,
        SceneProps {
            feed: Feed::Live,
            ..SceneProps::default()
        },
    );

    app.wait_for("role:button[New run]")?;
    app.press("role:button[New run]")?;
    app.wait_until("the failure", WAIT, |screen| {
        screen
            .texts()
            .iter()
            .any(|text| text.starts_with("The workflows could not be read: "))
    })
}

#[test]
fn workflows_that_failed_are_read_again_once_the_stream_is_live_again() -> Result<(), String> {
    let mut app = start(
        WIDE,
        SceneProps {
            feed: Feed::Live,
            listed: Some(workflows()),
            refuses: vec![true],
            cuts: true,
            ..SceneProps::default()
        },
    );

    app.wait_for("role:button[New run]")?;
    app.press("role:button[New run]")?;
    app.wait_until("the failure", WAIT, |screen| {
        screen
            .texts()
            .iter()
            .any(|text| text.starts_with("The workflows could not be read: "))
    })?;

    // The stream is lost, then live again: the workflows are read again.
    app.press("label:Change the stream")?;
    app.wait_for("text:Not live")?;
    app.press("label:Change the stream")?;
    app.wait_for("role:radio[review]")
}

#[test]
fn a_repository_being_written_stays_when_a_run_comes() -> Result<(), String> {
    let mut app = start(
        WIDE,
        SceneProps {
            feed: Feed::Live,
            listed: Some(workflows()),
            then: vec![vec![run("flow-12", "#12", flow_api::Status::Working)]],
            ..SceneProps::default()
        },
    );

    app.wait_for("role:button[New run]")?;
    app.press("role:button[New run]")?;
    app.type_text("label:Repository", "4thlabs/api")?;

    app.press("label:Change the runs")?;
    app.wait_for("role:combobox[Repository]")?;
    app.wait_for("label:Another repository")
}

/// The page of the workflows reads the list by the same function.
#[test]
fn a_change_of_the_runs_does_not_read_the_workflows_again() -> Result<(), String> {
    let calls = Calls::default();
    let mut app = start(
        WIDE,
        SceneProps {
            runs: runs(),
            feed: Feed::Live,
            listed: Some(workflows()),
            calls: calls.clone(),
            // The second read fails, which the page says.
            refuses: vec![false, true],
            then: (1..=3).map(|gone| runs()[gone..].to_vec()).collect(),
            cuts: true,
            ..SceneProps::default()
        },
    );

    app.wait_for("role:button[New run]")?;
    app.press("role:button[New run]")?;
    app.wait_for("role:radio[review]")?;

    for left in ["All5", "All4", "All3"] {
        app.press("label:Change the runs")?;
        app.wait_until("the runs changed", WAIT, |screen| {
            screen.match_texts("role:radio[All]") == Ok(vec![left.to_owned()])
        })?;
    }

    // Once the stream is live again, the list is read again: that is the second time.
    app.press("label:Change the stream")?;
    app.press("label:Change the stream")?;
    app.wait_until("the second read", WAIT, |screen| {
        screen
            .texts()
            .iter()
            .any(|text| text.starts_with("The workflows could not be read: "))
    })?;
    assert_eq!(calls.of("workflows_list"), 2);
    assert!(
        app.screen().enabled("role:radio[review]")?,
        "the last list stays"
    );
    Ok(())
}

#[test]
fn what_is_typed_stays_while_another_section_is_open() -> Result<(), String> {
    let mut app = page()?;

    fill(&mut app)?;
    app.type_text("label:Title", "The map")?;
    app.type_text("label:What to do", "Only the UI.")?;
    app.press("role:tab[Runs]")?;
    app.wait_for_gone("id:start", WAIT)?;
    app.press("role:button[New run]")?;
    app.wait_for("text:An agent writes, another one reviews.")?;

    for (field, typed) in [
        ("Repository", "4thlabs/flow"),
        ("Issue or short name", "#12"),
        ("Title", "The map"),
        ("What to do", "Only the UI."),
    ] {
        assert_eq!(
            app.screen().input_text(&format!("label:{field}"))?,
            Some(typed),
            "{field}"
        );
    }

    assert!(app.screen().enabled("role:button[Start the run]")?);
    Ok(())
}

/// The page with no flow, and a button for each end of a call: `Send` sends what is typed, `Take` has flow take it.
#[component]
fn Ends() -> impl IntoElement {
    provide_context(Theme::default());

    let form = form(Draft::new());

    // No flow lists any to choose from.
    form.draft
        .typed
        .update(|typed| typed.workflow = "review".to_owned());

    let end = |label: &'static str, ends: fn(Form)| {
        button()
            .accessibility_label(label)
            .on_press(move |_: &()| ends(form))
            .child(text(label))
    };

    view()
        .flex_1()
        .child(end("Send", |form| {
            form.started.set(form.draft.typed.with_untracked(new_run));
            form.sending.set(Sending::Going);
        }))
        .child(end("Take", |form| form.sending.set(Sending::Sent)))
        .child(super::start(form))
}

#[test]
fn a_run_typed_while_another_one_starts_can_start_at_once() -> Result<(), String> {
    let root = windowed_root_with::<Ends>(Default::default);
    let mut app = Headless::start(EngineConfig::new(root)).expect("the scene starts");
    let subject = "label:Issue or short name";

    app.wait_for(subject)?;
    app.type_text("label:Repository", "4thlabs/flow")?;
    app.type_text(subject, "#12")?;
    app.press("role:button[Send]")?;
    app.wait_for("role:button[Starting the run…]")?;
    app.clear(subject)?;
    app.type_text(subject, "#13")?;
    app.press("role:button[Take]")?;
    app.wait_for("role:button[Start the run]")?;
    assert_eq!(app.screen().input_text(subject)?, Some("#13"));

    // Nothing else typed meanwhile: what was sent goes, and the button says so.
    app.press("role:button[Send]")?;
    app.press("role:button[Take]")?;
    app.wait_for("role:button[The run is started]")?;
    assert_eq!(app.screen().input_text(subject)?, Some(""));
    Ok(())
}
