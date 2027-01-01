//! The map of a workflow alone, with no run, on nsh's headless engine.

use flow_api::{WorkflowAgent, WorkflowDetail};
use flow_map::lay_out;
use nsh_core::element::FONT_MONO;
use nsh_core::platform::{Idiom, Os};
use nsh_core::prelude::*;
use nsh_core::{ApproxPrepared, ApproxTextEngine, AttributedText, TextEngine, TextLayout};
use nsh_testing::{Headless, Screen, WAIT};

use crate::scene::{SceneProps, config, start, workflow};

/// The states of the made-up workflow, then the tasks that its station `write` asks.
const STATES: [&str; 5] = ["plan", "write", "check", "wait", "merged"];
const STOPS: [&str; 3] = ["design", "search", "advise"];

/// The map of `workflow` alone, in place of the shell.
fn alone(workflow: WorkflowDetail) -> Headless {
    start(
        1440.0,
        SceneProps {
            alone: Some(workflow),
            ..SceneProps::default()
        },
    )
}

/// The map of `workflow` alone, on a desktop, where a press outside a popover goes on to what is under it. The
/// headless engine is a phone otherwise.
fn on_a_desktop(workflow: WorkflowDetail) -> Headless {
    let mut config = config(
        1440.0,
        SceneProps {
            alone: Some(workflow),
            ..SceneProps::default()
        },
    );

    config.environment.os = Os::Linux;
    config.environment.idiom = Idiom::Desktop;
    Headless::start(config).expect("the scene starts")
}

#[test]
fn the_map_alone_shows_each_station_and_each_stop_and_no_train() -> Result<(), String> {
    let mut app = alone(workflow());

    for name in STATES.iter().chain(&STOPS) {
        app.wait_for(&format!("text:{name}"))?;
    }

    assert_eq!(app.screen().count("id:train")?, 0);
    Ok(())
}

/// The box of the station `name`, once it is checked to hold its name on one line.
fn station(screen: &Screen, name: &str) -> Result<Bounds<Points>, String> {
    let nodes = screen.layout_nodes();
    let id = screen.id(&format!("text:{name}"))?;
    let text = nodes.iter().find(|node| node.id == id).ok_or("no text")?;
    let station = nodes
        .iter()
        .find(|node| node.id == text.parent)
        .ok_or("no station")?;
    let (inner, outer) = (text.bounds, station.bounds);

    if !(inner.left() >= outer.left()
        && inner.right() <= outer.right()
        && inner.top() >= outer.top()
        && inner.bottom() <= outer.bottom())
    {
        return Err(format!("{name}: {inner:?} is not inside {outer:?}"));
    }

    if inner.size.height >= px(34.0) {
        return Err(format!("{name} takes two lines"));
    }

    Ok(outer)
}

/// Made again, a map closes the state that the user reads, and nsh's popovers are read after their owner is gone.
#[test]
fn a_change_of_the_colours_of_nsh_keeps_the_map_as_it_is() -> Result<(), String> {
    let mut app = start(
        1440.0,
        SceneProps {
            alone: Some(workflow()),
            colours: true,
            ..SceneProps::default()
        },
    );

    app.wait_for("text:plan")?;

    let made = app.screen().id("text:plan")?;

    app.press("label:Change the colours")?;
    assert_eq!(app.screen().id("text:plan")?, made);
    Ok(())
}

#[test]
fn each_station_holds_its_name_on_one_line() -> Result<(), String> {
    let mut app = alone(workflow());

    app.wait_for("text:merged")?;

    for name in STATES {
        station(app.screen(), name)?;
    }

    Ok(())
}

/// The text engine of the headless tests, which measures every family alike, made a tenth wider in Inter, the font
/// of the UI: what a platform's engine does, as each font has its own widths.
struct WiderInInter;

impl TextEngine for WiderInInter {
    /// The text prepared by the headless engine, and how much wider it is.
    type Prepared = (ApproxPrepared, f32);

    fn prepare(&self, text: &AttributedText) -> Self::Prepared {
        let in_inter = text.spans.iter().any(|span| {
            span.style
                .font_family
                .as_ref()
                .is_some_and(|family| &*family.name() == "Inter Variable")
        });

        (
            ApproxTextEngine.prepare(text),
            if in_inter { 1.1 } else { 1.0 },
        )
    }

    fn measure(
        &self,
        (prepared, wider): &Self::Prepared,
        max_width: Option<Points>,
    ) -> Size<Points> {
        let measured = ApproxTextEngine.measure(prepared, max_width.map(|width| width / *wider));

        size(measured.width * *wider, measured.height)
    }

    fn layout(&self, (prepared, _): &Self::Prepared, size: Size<Points>) -> TextLayout {
        ApproxTextEngine.layout(prepared, size)
    }

    fn register_font(&self, data: &[u8]) -> Result<(), String> {
        ApproxTextEngine.register_font(data)
    }
}

#[test]
fn the_map_is_measured_again_in_the_fonts_of_the_ui() -> Result<(), String> {
    let config = config(
        1440.0,
        SceneProps {
            alone: Some(workflow()),
            fonts: true,
            ..SceneProps::default()
        },
    );
    let mut app =
        Headless::start_with_text_engine(config, || WiderInInter).expect("the scene starts");

    app.wait_for("text:merged")?;

    let before = station(app.screen(), "merged")?;

    app.press("label:Register the fonts")?;
    app.wait_until("the station measured in Inter", WAIT, |screen| {
        station(screen, "merged").is_ok_and(|after| after.size.width > before.size.width)
    })?;

    for name in STATES {
        station(app.screen(), name)?;
    }

    Ok(())
}

#[test]
fn the_map_says_its_words_to_a_screen_reader() -> Result<(), String> {
    let words = lay_out(&workflow(), |_, _| flow_map::Size {
        width: 80.0,
        height: 38.0,
    })
    .expect("the made-up workflow is laid out")
    .words;
    let mut app = alone(workflow());

    app.wait_for(&format!("label:{words}"))?;

    assert!(
        words.starts_with("The workflow review as a line of stations: plan, write, check, merged.")
    );
    assert!(words.ends_with("write asks design, search and advise."));
    Ok(())
}

#[test]
fn a_workflow_that_cannot_be_laid_out_says_why() -> Result<(), String> {
    let mut wrong = workflow();

    wrong.first = "nowhere".to_owned();

    let mut app = alone(wrong);

    app.wait_for("text:the workflow cannot be laid out: the first state `nowhere` is no state")?;

    assert_eq!(app.screen().count("id:map")?, 0);
    Ok(())
}

/// The made-up workflow, whose state `write` has an agent, a guard on its first way out, and asks `search` three
/// times and `design`, which says what it is for.
fn told() -> WorkflowDetail {
    let mut workflow = workflow();
    let write = workflow
        .states
        .iter_mut()
        .find(|state| state.name == "write")
        .expect("the made-up workflow has write");

    write.next[0].guard =
        Some("report.outcome == \"done\" && size(report.findings) == 0".to_owned());

    for task in &mut workflow.tasks {
        match task.name.as_str() {
            "write" => task.asks[1].times = 3,
            "design" => task.about = Some("Draws the change first".to_owned()),
            _ => {}
        }
    }

    workflow.agents.push(WorkflowAgent {
        name: "agent".to_owned(),
        cli: "cli".to_owned(),
        model: "model".to_owned(),
        effort: "high".to_owned(),
        stateless: true,
    });
    workflow
}

/// How many panels of a state are shown.
fn panels(app: &Headless) -> Result<usize, String> {
    app.screen().count("id:panel")
}

#[test]
fn a_press_on_a_station_shows_its_state() -> Result<(), String> {
    let mut app = alone(told());

    app.wait_for("label:write")?;
    app.press("label:write")?;

    for shown in [
        "text:Task write, agent agent",
        "text:cli, model, high",
        "text:A new conversation for each task",
        "text:done",
        "text:to check",
        "text:report.outcome == \"done\" && size(report.findings) == 0",
        "text:blocked",
        "text:to wait",
        "text:otherwise",
        "label:design may be asked once in one turn",
        "label:search may be asked 3 times in one turn",
        "text:×3",
        "text:Draws the change first",
    ] {
        app.wait_for(&format!("id:panel >> {shown}"))?;
    }

    let guard = app
        .screen()
        .span_style("id:panel >> text:otherwise")?
        .font_family
        .ok_or("the guard has no family")?;

    // The token names the family, and is none itself.
    assert_ne!(&*guard.name(), FONT_MONO);
    assert_eq!(panels(&app)?, 1);
    Ok(())
}

#[test]
fn a_second_press_on_the_station_closes_its_state() -> Result<(), String> {
    let mut app = on_a_desktop(told());

    app.wait_for("label:write")?;
    app.press("label:write")?;
    app.wait_for("id:panel")?;
    app.press("label:write")?;
    app.wait_until("the panel closed", WAIT, |screen| {
        screen.count("id:panel").is_ok_and(|count| count == 0)
    })?;

    Ok(())
}

#[test]
fn a_press_on_another_station_shows_that_one() -> Result<(), String> {
    let mut app = on_a_desktop(told());

    app.wait_for("label:write")?;
    app.press("label:write")?;
    app.wait_for("id:panel >> text:Task write, agent agent")?;
    app.press("label:check")?;
    app.wait_for("id:panel >> text:Task check, agent agent")?;
    app.wait_until("one panel", WAIT, |screen| {
        screen.count("id:panel").is_ok_and(|count| count == 1)
    })?;

    assert!(!app.shows("Task write, agent agent"));
    Ok(())
}

#[test]
fn escape_closes_the_state_shown() -> Result<(), String> {
    let mut app = alone(told());

    app.wait_for("label:write")?;
    app.press("label:write")?;
    app.wait_for("id:panel")?;
    app.press_key("escape")?;
    app.wait_until("the panel closed", WAIT, |screen| {
        screen.count("id:panel").is_ok_and(|count| count == 0)
    })?;

    Ok(())
}

#[test]
fn a_state_that_ends_the_run_says_so() -> Result<(), String> {
    let mut app = alone(told());

    app.wait_for("label:merged")?;
    app.press("label:merged")?;
    app.wait_for("id:panel >> text:A run ends here.")?;

    assert!(!app.shows("Ways out, in the order they are tried"));
    Ok(())
}

#[test]
fn a_state_whose_task_has_no_agent_is_no_end() -> Result<(), String> {
    let mut workflow = told();

    for state in &mut workflow.states {
        if state.name == "write" {
            state.agent = None;
        }
    }

    for task in &mut workflow.tasks {
        if task.name == "write" {
            task.agent = None;
        }
    }

    let mut app = alone(workflow);

    app.wait_for("label:write")?;
    app.press("label:write")?;
    app.wait_for("id:panel >> text:Task write, done by flow")?;

    assert!(!app.shows("A run ends here."));
    Ok(())
}
