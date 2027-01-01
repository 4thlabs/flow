//! Reads workflows, right and wrong.

use std::collections::BTreeMap;

use flow_api::{Form, WorkflowAgent, WorkflowAsk, WorkflowKey, WorkflowPoint, WorkflowTask};
use flow_core::Workflow;
use workflows::{POINTS, TRANSLATION, parse};

#[path = "fixtures/workflows.rs"]
mod workflows;

/// The problems of `text`, one on each line.
fn problems(text: &str) -> String {
    Workflow::parse(text).expect_err(text).to_string()
}

/// The problems of `TRANSLATION` once `from` is `to`.
fn problems_with(from: &str, to: &str) -> String {
    assert!(TRANSLATION.contains(from), "{from}");

    problems(&TRANSLATION.replacen(from, to, 1))
}

#[test]
fn another_workflow_is_right() {
    let workflow = parse(TRANSLATION);
    let proofread = &workflow.states["Proofread"];
    let guard = proofread.next[0].guard.as_ref().map(|guard| guard.source());

    assert_eq!(proofread.task.as_deref(), Some("proofread"));
    assert_eq!(guard, Some("size(wrong) > 0 && size(all.proofread) < 10"));
    assert_eq!(proofread.next[1].to, "Published");
    assert!(workflow.states["Published"].task.is_none());
    assert!(!workflow.agents["writer"].stateless);
}

#[test]
fn a_wrong_form_is_refused() {
    for (from, to, expected) in [
        ("first = \"Draft\"", "", "1: missing field `first`"),
        (
            "description = \"Translates.\"",
            "",
            "1: missing field `description`",
        ),
        (
            "first",
            "frist",
            "2: unknown field `frist`, expected one of `description`, `first`, `agents`, `tasks`, `let`, `points`, `state`",
        ),
        (
            "\"Draft\"",
            "1",
            "2: invalid type: integer `1`, expected a string",
        ),
        ("to = \"Proofread\"", "", "9: missing field `to`"),
        (
            "if =",
            "fi =",
            "14: unknown field `fi`, expected one of `id`, `if`, `to`",
        ),
        (
            "[state.Draft]",
            "[state.Draft",
            "7: unclosed table, expected `]`",
        ),
        (
            "\"claude\"",
            "\"vim\"",
            "21: unknown variant `vim`, expected `claude`",
        ),
        (
            "\"high\"",
            "\"hihg\"",
            "23: unknown variant `hihg`, expected one of `low`, `medium`, `high`, `xhigh`, `max`",
        ),
        // `keep`, the name it had before `stateless`.
        (
            "stateless = false",
            "keep = true",
            "24: unknown field `keep`, expected one of `cli`, `model`, `effort`, `stateless`, `system`",
        ),
    ] {
        assert_eq!(problems_with(from, to), expected, "{from} -> {to}");
    }
}

#[test]
fn a_wrong_transition_is_refused() {
    for (from, to, expected) in [
        (
            "first = \"Draft\"",
            "first = \"Dratf\"",
            "2: the state \"Dratf\" does not exist",
        ),
        (
            "to = \"Proofread\"",
            "to = \"Proof\"",
            "9: the state \"Proof\" does not exist",
        ),
        (
            "do = \"translate\"",
            "",
            "7: the state \"Draft\" must have both `do` and `next`, or none of them to end the run",
        ),
        (
            "[{ id = \"T1\", to = \"Proofread\" }]",
            "[]",
            "7: the state \"Draft\" must have both `do` and `next`, or none of them to end the run",
        ),
        ("\"T3\"", "\"T1\"", "15: the id \"T1\" is already taken"),
        (
            "\"T3\", to",
            "\"T3\", if = \"true\", to",
            "15: the last line of `next` must have no `if`",
        ),
    ] {
        assert_eq!(problems_with(from, to), expected, "{from} -> {to}");
    }
}

#[test]
fn a_wrong_name_of_a_task_or_an_agent_is_refused() {
    for (from, to, expected) in [
        (
            "do = \"translate\"",
            "do = \"translat\"",
            "8: the task \"translat\" does not exist",
        ),
        (
            "[agents.writer]",
            "[agents.writter]",
            "27: the agent \"writer\" does not exist\n28: the agent \"writer\" does not exist",
        ),
    ] {
        assert_eq!(problems_with(from, to), expected, "{from} -> {to}");
    }
}

#[test]
fn a_wrong_name_in_an_expression_is_refused() {
    let guard = "size(wrong) > 0 && size(all.proofread) < 10";

    for (expression, expected) in [
        (
            "size(wrogn) > 0",
            "\"wrogn\" is not a let, nor a name that flow gives",
        ),
        ("run.head == report.head", "\"run\" is for the prompts only"),
        (
            "siz(wrong) > 0",
            "\"siz\" is not a function that flow gives",
        ),
        (
            "all.proofread.any(r, true)",
            "\"any\" is not a function that flow gives\n14: \"r\" is not a let, nor a name that flow gives",
        ),
        ("report.outcom == 'done'", "a report has no key \"outcom\""),
        (
            "wrong.exists(p, has(p.agian))",
            "a point has no key \"agian\"",
        ),
        (
            "all.proofread[0].points[0].knid == ''",
            "a point has no key \"knid\"",
        ),
        (
            "(size(wrong) == 0 ? [] : wrong).exists(p, p.sev == 'high')",
            "a point has no key \"sev\"",
        ),
        (
            "all.proofread.map(r, r.points).exists(ps, ps.exists(p, p.idd == ''))",
            "a point has no key \"idd\"",
        ),
        (
            "last.maintainer.form == 'x'",
            "a message of the maintainer has no key \"form\"",
        ),
        (
            "all.maintainer.exists(m, m.report.n > 1)",
            "a message of the maintainer has no key \"report\"",
        ),
        (
            "last.reveiw.n > 0",
            "`last`, by task, has no key \"reveiw\"",
        ),
        (
            "size(all.review) > 0",
            "`all`, by task, has no key \"review\"",
        ),
        (
            "size(journal) > 0",
            "\"journal\" is not a let, nor a name that flow gives",
        ),
        (
            "point.id == ''",
            "\"point\" is not a let, nor a name that flow gives",
        ),
        (
            "size(report.points('finding')) > 0",
            "no kind of point \"finding\"",
        ),
        (
            "size(report.points(report.task)) > 0",
            "\"points\" takes the names of kinds, as texts",
        ),
        // Each kind is checked, whatever its place.
        (
            "size(report.points('question', 'finding')) > 0",
            "no kind of point \"finding\"",
        ),
        (
            "size(all.proofread.points('question', report.task)) > 0",
            "\"points\" takes the names of kinds, as texts",
        ),
        (
            "size(all.proofread.points) > 0",
            "a list has no key \"points\": the points of a list of reports are `xs.points()`",
        ),
        (
            "all.proofread.points().exists(p, p.knid == '')",
            "a point has no key \"knid\"",
        ),
        (
            "size(report.head.points('question')) > 0",
            "\"points\" gives the points of a report, or of a list of reports",
        ),
        (
            "size(all.maintainer.points('question')) > 0",
            "\"points\" gives the points of a report, or of a list of reports",
        ),
        (
            "all.proofread.points('question').exists(p, p.knid == '')",
            "a point has no key \"knid\"",
        ),
        (
            "size(report.since(report)) > 0",
            "\"since\" reads a list of reports or of messages",
        ),
        (
            "size(report.points.since(report)) > 0",
            "\"since\" reads a list of reports or of messages",
        ),
        (
            "size(all.proofread.since(report.head)) > 0",
            "\"since\" takes a report or a message",
        ),
        (
            "size(since(all.proofread, report)) > 0",
            "\"since\" is written `all.task.since(report)`",
        ),
        (
            "size(all.proofread.since()) > 0",
            "\"since\" is written `all.task.since(report)`",
        ),
        (
            "all.proofread.since(report).exists(r, r.hed == '')",
            "a report has no key \"hed\"",
        ),
        (
            "latest(report, report.head).n > 0",
            "\"latest\" takes reports or messages, or lists of them",
        ),
        (
            "latest(report, [report.head]).n > 0",
            "\"latest\" takes reports or messages, or lists of them",
        ),
        (
            "latest(all.proofread, all.maintainer).words == ''",
            "a report or a message has no key \"words\"",
        ),
        (
            "latest(report, last.maintainer).words == ''",
            "a report or a message has no key \"words\"",
        ),
        (
            "size(latest(report, last.maintainer).points('question')) > 0",
            "\"points\" gives the points of a report, or of a list of reports",
        ),
        (
            "size((all.proofread + all.maintainer).points('question')) > 0",
            "\"points\" gives the points of a report, or of a list of reports",
        ),
        (
            "(size(wrong) > 0 ? report : last.maintainer).task == ''",
            "a report or a message has no key \"task\"",
        ),
        (
            "latest().n > 0",
            "\"latest\" is written `latest(report, report)`",
        ),
        (
            "report.latest(previous).n > 0",
            "\"latest\" is written `latest(report, report)`",
        ),
        (
            "latest(report, previous).hed == ''",
            "a report has no key \"hed\"",
        ),
        (
            "size(points(report, 'question')) > 0",
            "\"points\" is written `report.points('kind', ...)`",
        ),
        (
            "report.points.kind == 'finding'",
            "a list has no key \"kind\"",
        ),
        ("wrong", "a guard must give true or false"),
        (
            "report['outcom'] == 'done'",
            "a report has no key \"outcom\"",
        ),
        (
            "report.points['kind'] == 'finding'",
            "a list has no key \"kind\"",
        ),
        (
            "report.outcome.x == 'done'",
            "a text or a number has no key \"x\"",
        ),
        ("Foo{a: 1} == 1", "\"Foo\" is not a type that flow gives"),
        ("size() == 1", "\"size\" does not take these arguments"),
        (
            "contains('x')",
            "\"contains\" does not take these arguments",
        ),
        (
            "wrong.size(1, 2) == 1",
            "\"size\" does not take these arguments",
        ),
        ("size(wrong)", "a guard must give true or false"),
        ("size(wrong) - 1", "a guard must give true or false"),
        ("'yes'", "a guard must give true or false"),
        ("{'ok': true}", "a guard must give true or false"),
        (
            "report['points'].exists(p, p.knid == 'finding')",
            "a point has no key \"knid\"",
        ),
        ("report.outcome", "a guard must give true or false"),
    ] {
        assert_eq!(
            problems_with(guard, expression),
            format!("14: {expected}"),
            "{expression}"
        );
    }
}

#[test]
fn an_expression_that_does_not_compile_is_refused() {
    let problems = problems_with("size(wrong) > 0 &&", "size(wrong > 0 &&");

    assert!(
        problems.starts_with("14: not a CEL expression: "),
        "{problems}"
    );
}

#[test]
fn a_wrong_let_is_refused() {
    for (to, expected) in [
        ("wrong = \"wrong\"", "5: the let \"wrong\" uses itself"),
        (
            "a = \"wrong\"\nwrong = \"[1].filter(x, size(a) == x)\"",
            "5: the let \"a\" uses itself",
        ),
        (
            "report = \"1\"\nwrong = \"[1]\"",
            "5: the let \"report\" has a name that flow gives",
        ),
        (
            "to-fix = \"1\"\nwrong = \"[1]\"",
            "5: the let \"to-fix\" is not a name in CEL",
        ),
        (
            "unused = \"report.hed\"\nwrong = \"[1]\"",
            "5: a report has no key \"hed\"",
        ),
        (
            "\".x\" = \"1\"\nwrong = \"[1]\"",
            "5: the let \".x\" is not a name in CEL",
        ),
        (
            "string = \"string\"\nwrong = \"[1]\"",
            "5: the let \"string\" has the name of a type of CEL",
        ),
    ] {
        let from = "wrong = \"report.points.filter(p, p.kind == 'finding')\"";

        assert_eq!(problems_with(from, to), expected, "{to}");
    }
}

/// A rule of a kind of point gives true or false, and reads `point`, with what a guard reads.
#[test]
fn a_wrong_rule_is_refused() {
    let line = TRANSLATION.lines().count() + POINTS.lines().count() + 3;
    let rule =
        |rule: &str| format!("{TRANSLATION}{POINTS}\n[points.finding.check]\n\"x\" = {rule:?}\n");

    for (wrong, expected) in [
        (
            "size(point.text)",
            "a rule of a point must give true or false",
        ),
        ("point", "a rule of a point must give true or false"),
        ("point.txt == ''", "a point has no key \"txt\""),
        ("run.branch == ''", "\"run\" is for the prompts only"),
        (
            "[1",
            "not a CEL expression: Syntax error: mismatched input '<EOF>' expecting {']', ','}",
        ),
    ] {
        assert_eq!(
            problems(&rule(wrong)),
            format!("{line}: {expected}"),
            "{wrong}"
        );
    }

    // A `let` does not read `point`: it is the same for each.
    let named = TRANSLATION.replace("[let]\n", "[let]\nhigh = \"point.severity == 'high'\"\n");
    let problems_of_named = problems(&format!("{named}{POINTS}"));

    assert!(
        problems_of_named.ends_with("\"point\" is not a let, nor a name that flow gives"),
        "{problems_of_named}"
    );

    parse(&rule(
        "!has(point.again) || all.proofread.exists(r, r.points('finding').exists(q, q.id == point.again))",
    ));
}

/// A task asks others of its workflow, as many times as it says, and those ask nobody.
#[test]
fn a_wrong_task_to_ask_is_refused() {
    let with = |tasks: &str| {
        let text = TRANSLATION.replacen(
            r#"proofread = { prompt = "proofread.md", agent = "writer" }"#,
            tasks,
            1,
        );

        format!("{text}\n[agents.sage]\ncli = \"claude\"\nmodel = \"opus\"\neffort = \"high\"\n")
    };
    let right = parse(&with(
        r#"proofread = { prompt = "proofread.md", agent = "writer", asks = { advise = 2 } }
advise = { prompt = "advise.md", agent = "sage", about = "A choice of words." }"#,
    ));

    assert_eq!(
        right.tasks["proofread"].asks,
        BTreeMap::from([("advise".to_owned(), 2)])
    );
    assert!(right.tasks["advise"].asks.is_empty());
    assert_eq!(
        right.tasks["advise"].about.as_deref(),
        Some("A choice of words.")
    );
    assert_eq!(right.tasks["proofread"].about, None);

    for (tasks, expected) in [
        (
            r#"proofread = { prompt = "proofread.md", agent = "writer", asks = { advise = 1 } }"#,
            "28: the task \"advise\", which \"proofread\" asks, does not exist",
        ),
        (
            r#"proofread = { prompt = "proofread.md", agent = "writer", asks = { advise = 0 } }
advise = { prompt = "advise.md", agent = "sage" }"#,
            "28: \"proofread\" asks \"advise\" 0 times: leave it out",
        ),
        (
            r#"proofread = { prompt = "proofread.md", agent = "writer", asks = { advise = 1 } }
advise = { prompt = "advise.md", agent = "sage", asks = { translate = 1 } }"#,
            "28: the task \"advise\", which \"proofread\" asks, asks another one itself",
        ),
        (
            r#"proofread = { prompt = "proofread.md", agent = "writer", asks = { translate = 1 } }"#,
            "28: the task \"translate\", which \"proofread\" asks, has its agent",
        ),
        (
            r#"proofread = { prompt = "proofread.md", agent = "writer", about = "A reading." }"#,
            "28: the task \"proofread\" has `about`, but no task asks it: leave it out",
        ),
        (
            r#"proofread = { prompt = "proofread.md", agent = "writer", asks = { advise = 1 } }
advise = { prompt = "advise.md", agent = "sage", about = " " }"#,
            "29: the `about` of \"advise\" is empty: leave it out",
        ),
    ] {
        assert_eq!(problems(&with(tasks)), expected, "{tasks}");
    }
}

/// The page sees the tasks, what each asks, and the agents.
#[test]
fn the_detail_gives_the_tasks_and_the_agents() {
    let text = TRANSLATION.replacen(
        r#"proofread = { prompt = "proofread.md", agent = "writer" }"#,
        r#"proofread = { prompt = "proofread.md", agent = "writer", asks = { advise = 2 } }
advise = { prompt = "advise.md", agent = "sage", about = "A choice of words." }"#,
        1,
    );
    let text =
        format!("{text}\n[agents.sage]\ncli = \"claude\"\nmodel = \"sonnet\"\neffort = \"max\"\n");
    let detail = parse(&text).detail("translation");
    let task = |name: &str, asks: Vec<WorkflowAsk>, about: Option<&str>| WorkflowTask {
        name: name.to_owned(),
        agent: Some(if name == "advise" { "sage" } else { "writer" }.to_owned()),
        asks,
        about: about.map(str::to_owned),
    };
    let agent = |name: &str, model: &str, effort: &str, stateless: bool| WorkflowAgent {
        name: name.to_owned(),
        cli: "claude".to_owned(),
        model: model.to_owned(),
        effort: effort.to_owned(),
        stateless,
    };
    let twice = WorkflowAsk {
        task: "advise".to_owned(),
        times: 2,
    };

    assert_eq!(
        detail.tasks,
        [
            task("advise", vec![], Some("A choice of words.")),
            task("proofread", vec![twice], None),
            task("translate", vec![], None),
        ]
    );
    assert_eq!(
        detail.agents,
        [
            agent("sage", "sonnet", "max", true),
            agent("writer", "opus", "high", false),
        ]
    );
}

/// `maintainer` is not a task: `last.maintainer` is theirs.
#[test]
fn a_task_cannot_be_called_maintainer() {
    let text = TRANSLATION.replace("proofread = {", "maintainer = {");

    assert!(
        problems(&text).contains("a task cannot be called \"maintainer\""),
        "{}",
        problems(&text)
    );
}

/// A guard reads the keys that the workflow declares, and those of `question`.
#[test]
fn a_guard_reads_the_keys_of_the_kinds_of_points() {
    let guard = "size(wrong) > 0 && size(all.proofread) < 10";

    for right in [
        "wrong.exists(p, p.severity == 'high' && has(p.again))",
        "report.points.exists(p, size(p.options) > 1)",
    ] {
        let text = format!("{}{POINTS}", TRANSLATION.replace(guard, right));

        Workflow::parse(&text).unwrap_or_else(|problems| panic!("{right}: {problems}"));
    }

    let wrong = format!(
        "{}{POINTS}",
        TRANSLATION.replace(guard, "wrong.exists(p, p.family == 'x')")
    );

    assert_eq!(problems(&wrong), "14: a point has no key \"family\"");
}

#[test]
fn a_wrong_kind_of_point_is_refused() {
    let first = TRANSLATION.lines().count();

    for (kind, line, expected) in [
        (
            "[points.question]\nabout = \"x\"\n",
            1,
            "`question` is flow's own kind of point: a workflow does not declare it",
        ),
        (
            "[points.finding]\nabout = \"x\"\nkeys.kind = \"text: x\"\n",
            3,
            "`kind` is flow's own key of a point",
        ),
        (
            "[points.finding]\nkeys.id = \"text: x\"\n",
            1,
            "missing field `about`",
        ),
    ] {
        assert_eq!(
            problems(&format!("{TRANSLATION}{kind}")),
            format!("{}: {expected}", first + line),
            "{kind}"
        );
    }

    for spec in [
        "txt: x",
        "text",
        "text:",
        "high: x",
        "high | : x",
        "high | high: x",
        "high | low | ?: x",
        "ref: x",
        "ref : x",
        "refs finding finding: x",
        "ref a | b: x",
    ] {
        let kind = format!("[points.finding]\nabout = \"x\"\nkeys.id = {spec:?}\n");

        assert_eq!(
            problems(&format!("{TRANSLATION}{kind}")),
            format!(
                "{}: \"id\": the form of a key is `text`, `id`, `texts`, `ref <kind>`, `refs <kind>`, or its values, \
                 as `high | low`, with `?` when it can be left out, then `:` and what it means",
                first + 3
            ),
            "{spec}"
        );
    }
}

#[test]
fn the_variable_of_a_loop_hides_a_let() {
    let text = TRANSLATION.replace(
        "size(wrong) > 0",
        "all.proofread.exists(wrong, wrong.task == 'x')",
    );

    parse(&text);
}

#[test]
fn every_problem_is_given_in_the_order_of_the_lines() {
    let text = TRANSLATION
        .replace("p.kind", "p.knid")
        .replace("to = \"Proofread\"", "to = \"Proof\"")
        .replace("size(all.proofread)", "size(report.head) + siz(1)");

    assert_eq!(
        problems(&text),
        "5: a point has no key \"knid\"\n\
         9: the state \"Proof\" does not exist\n\
         14: \"siz\" is not a function that flow gives"
    );
}

#[test]
fn an_expression_can_use_all_of_cel() {
    for guard in [
        "true",
        "type(report.head) == null_type",
        "report['outcome'] == 'done'",
        "report.summary.contains('x') && report.task in ['a', 'b']",
        "wrong.map(p, p.id).exists_one(id, id == 'F1')",
        "size(wrong) > 1 ? true : false",
        "wrong.all(p, !has(p.again) || p.again.startsWith('F'))",
        "{'a': true}['a'] && {'a': true}.a",
    ] {
        let guarded = TRANSLATION.replace("size(wrong) > 0 && size(all.proofread) < 10", guard);

        parse(&format!("{guarded}{POINTS}"));
    }
}

#[test]
fn an_expression_can_use_the_words_of_the_memory() {
    for guard in [
        "size(all.proofread.since(last.translate)) > 2",
        "size(all.maintainer.since(report)) > 0",
        "size(all.proofread.since(last.maintainer).since(previous)) > 0",
        "latest(last.translate, last.proofread).task == 'proofread'",
        "latest(report).n > latest(last.translate, last.maintainer).n",
        "latest(all.maintainer.filter(m, has(m.state))).words == ''",
        "size(latest(all.proofread).points('finding')) > 0",
        "latest(last.translate, all.proofread, []).task == 'proofread'",
        "all.proofread.since(last.translate).points('finding').exists(p, p.severity == 'high')",
        "(all.translate + all.proofread).points('finding').all(p, p.id != '')",
        "all.proofread.filter(r, r.n > 1).points('finding') == []",
    ] {
        let guarded = TRANSLATION.replace("size(wrong) > 0 && size(all.proofread) < 10", guard);

        parse(&format!("{guarded}{POINTS}"));
    }
}

#[test]
fn an_id_taken_twice_is_told_at_its_second_place() {
    let text = TRANSLATION
        .replace("Draft", "Zebra")
        .replace("\"T2\"", "\"T1\"");

    assert_eq!(problems(&text), "14: the id \"T1\" is already taken");
}

#[test]
fn a_workflow_that_the_disk_does_not_tell_is_an_error() {
    use std::fs;
    use std::os::unix::fs::PermissionsExt;

    let workflows = tempfile::tempdir().expect("a folder");
    let folder = workflows.path().join("hidden");

    fs::create_dir(&folder).expect("a folder");
    fs::write(folder.join("workflow.toml"), "").expect("it writes");
    fs::set_permissions(&folder, fs::Permissions::from_mode(0o000)).expect("it is closed");

    // Root reads it all the same: there is nothing to test then.
    let closed = fs::metadata(folder.join("workflow.toml")).is_err();
    let found = flow_core::workflow::find(workflows.path(), "hidden");

    fs::set_permissions(&folder, fs::Permissions::from_mode(0o755)).expect("it is open");

    if closed {
        let error = found.expect_err("the disk does not tell");

        assert_eq!(error.kind(), std::io::ErrorKind::PermissionDenied);
    }

    let none = flow_core::workflow::find(workflows.path(), "none").expect("the disk tells");

    assert!(none.is_none());
}

/// A kind of point with a key of the form `id`, named `name`.
fn kind_with_id(name: &str) -> String {
    format!(
        "\n[points.{name}]\nabout = \"x\"\nkeys.id = \"id: Its name.\"\nkeys.text = \"text: x\"\n"
    )
}

/// The prefix of the ids of each kind of `kinds`, when the workflow declares them all with a key `id`, and a
/// `follow_up` with none.
fn prefixes(kinds: &[&str]) -> BTreeMap<String, Option<String>> {
    let declared: String = kinds.iter().map(|name| kind_with_id(name)).collect();
    let follow_up = "\n[points.follow_up]\nabout = \"x\"\nkeys.text = \"text: x\"\n";
    let workflow = parse(&format!("{TRANSLATION}{declared}{follow_up}"));
    let kinds = workflow.points.kinds().iter();

    kinds
        .map(|(name, kind)| (name.clone(), kind.prefix.clone()))
        .collect()
}

#[test]
fn a_kind_with_an_id_has_the_shortest_prefix_that_tells_it_apart() {
    for (kinds, expected) in [
        (vec!["finding"], vec![("finding", "F")]),
        (
            vec!["finding", "family"],
            vec![("family", "FA"), ("finding", "FI")],
        ),
        (
            vec!["fix", "fixed"],
            vec![("fix", "FIX"), ("fixed", "FIXE")],
        ),
        (
            vec!["finding", "fixed", "note"],
            vec![("finding", "FIN"), ("fixed", "FIX"), ("note", "N")],
        ),
    ] {
        let mut expected: BTreeMap<String, Option<String>> = expected
            .into_iter()
            .map(|(name, prefix)| (name.to_owned(), Some(prefix.to_owned())))
            .collect();

        // Neither flow's `question` nor a kind with no `id` has one.
        expected.insert("follow_up".to_owned(), None);
        expected.insert("question".to_owned(), None);
        assert_eq!(prefixes(&kinds), expected, "{kinds:?}");
    }
}

#[test]
fn an_id_that_can_be_left_out_or_two_ids_are_refused() {
    let first = TRANSLATION.lines().count();
    let optional = "[points.finding]\nabout = \"x\"\nkeys.id = \"id?: Its name.\"\n";

    assert_eq!(
        problems(&format!("{TRANSLATION}{optional}")),
        format!(
            "{}: \"id\": an `id` can always be left out, as flow gives it: write `id`",
            first + 3
        )
    );

    let twice =
        "[points.finding]\nabout = \"x\"\nkeys.id = \"id: Its name.\"\nkeys.name = \"id: x\"\n";

    assert_eq!(
        problems(&format!("{TRANSLATION}{twice}")),
        format!(
            "{}: \"finding\" has 2 keys of the form `id`: a kind has one at most, the name of its points",
            first + 1
        )
    );
}

/// The agent reads that flow gives the id of a new point.
#[test]
fn the_prompt_says_that_flow_gives_the_id() {
    let workflow = parse(&format!("{TRANSLATION}{}", kind_with_id("finding")));

    assert!(
        workflow.points.prompt().contains(
            "  - `id` (optional: leave it out for a new `finding`, and flow gives it; or the id of a `finding` \
             already reported in a report that ended its task, when it is the same one): Its name.\n"
        ),
        "{}",
        workflow.points.prompt()
    );
}

/// `TRANSLATION` with a `finding` that has a key of the form `id`, and an `answer` with `keys`.
fn with_answer(keys: &str) -> String {
    format!(
        "{TRANSLATION}{}\n[points.answer]\nabout = \"x\"\n{keys}",
        kind_with_id("finding")
    )
}

/// What the page draws of the kinds of points: each with its keys and their forms, by name, and no `question`.
#[test]
fn the_detail_of_a_workflow_gives_its_kinds_of_points() {
    let detail = parse(&with_answer(
        "keys.fixes = \"ref finding: The finding.\"\nkeys.level = \"high | low?: How much.\"\n",
    ))
    .detail("translation");
    let key = |name: &str, about: &str, required: bool, form: Form| WorkflowKey {
        name: name.to_owned(),
        about: about.to_owned(),
        required,
        form,
    };

    assert_eq!(
        detail.points,
        [
            WorkflowPoint {
                name: "answer".to_owned(),
                about: "x".to_owned(),
                keys: vec![
                    key(
                        "fixes",
                        "The finding.",
                        true,
                        Form::Ref("finding".to_owned())
                    ),
                    key(
                        "level",
                        "How much.",
                        false,
                        Form::OneOf(vec!["high".to_owned(), "low".to_owned()])
                    ),
                ],
            },
            WorkflowPoint {
                name: "finding".to_owned(),
                about: "x".to_owned(),
                keys: vec![
                    key("id", "Its name.", true, Form::Id),
                    key("text", "x", true, Form::Text),
                ],
            },
        ]
    );
}

#[test]
fn a_key_names_a_point_of_a_kind_with_an_id() {
    let workflow = parse(&with_answer(
        "keys.fixes = \"ref finding: The finding.\"\nkeys.also = \"refs finding?: Others.\"\n\
         keys.id = \"id: Its name.\"\nkeys.again = \"ref answer?: An earlier answer.\"\n",
    ));
    let answer = &workflow.points.kinds()["answer"];

    assert_eq!(answer.keys["fixes"].form, Form::Ref("finding".to_owned()));
    assert!(answer.keys["fixes"].is_required);
    assert_eq!(answer.keys["also"].form, Form::Refs("finding".to_owned()));
    assert!(!answer.keys["also"].is_required);
    assert_eq!(answer.keys["again"].form, Form::Ref("answer".to_owned()));

    // A kind that a key names has a key `id`: `question` has none, nor `answer` here.
    let first = TRANSLATION.lines().count() + kind_with_id("finding").lines().count();

    assert_eq!(
        problems(&with_answer(
            "keys.fixes = \"ref findng: x\"\nkeys.asks = \"refs question: x\"\nkeys.again = \"ref answer?: x\"\n"
        )),
        [
            format!(
                "{}: \"fixes\": no kind \"findng\" with a key of the form `id`",
                first + 4
            ),
            format!(
                "{}: \"asks\": no kind \"question\" with a key of the form `id`",
                first + 5
            ),
            format!(
                "{}: \"again\": no kind \"answer\" with a key of the form `id`",
                first + 6
            ),
        ]
        .join("\n")
    );
}

/// The agent reads which kind a key names.
#[test]
fn the_prompt_says_what_a_key_names() {
    let workflow = parse(&with_answer(
        "keys.fixes = \"ref finding: The finding.\"\nkeys.also = \"refs finding?: Others.\"\n",
    ));
    let prompt = workflow.points.prompt();

    for line in [
        "  - `fixes` (the id of a `finding` already reported in a report that ended its task): The finding.\n",
        "  - `also` (a list of ids of `finding` points already reported in reports that ended their task, \
         optional): Others.\n",
    ] {
        assert!(prompt.contains(line), "{prompt}");
    }
}

/// A task with a text for the forge has no agent: flow does it, and nothing an agent would read has a place in it.
#[test]
fn a_task_with_a_text_for_the_forge_has_no_agent() {
    let with = |task: &str| {
        TRANSLATION.replacen(
            r#"proofread = { prompt = "proofread.md", agent = "writer" }"#,
            task,
            1,
        )
    };
    let workflow = parse(&with(r#"proofread = { forge = "publish.md" }"#));
    let task = &workflow.tasks["proofread"];

    assert_eq!((task.prompt.as_str(), &task.agent), ("publish.md", &None));
    assert!(workflow.is_published("proofread"));
    assert!(!workflow.is_published("translate"));

    let detail = workflow.detail("translation");
    let agents: Vec<_> = detail.states.iter().map(|state| &state.agent).collect();
    let json = serde_json::to_value(&detail.tasks[0]).expect("it writes");

    assert_eq!(agents, [&Some("writer".to_owned()), &None, &None]);
    assert_eq!(json, serde_json::json!({ "name": "proofread", "asks": [] }));

    for (task, expected) in [
        (
            r#"proofread = { forge = "publish.md", prompt = "a.md", agent = "writer", about = "x", asks = { translate = 1 } }"#,
            ["about", "agent", "asks", "prompt"]
                .map(|key| {
                    format!(
                        "28: the task \"proofread\" has `forge`, so no agent does it: leave `{key}` out"
                    )
                })
                .join("\n"),
        ),
        (
            r#"proofread = { prompt = "a.md" }"#,
            "28: the task \"proofread\" has no `agent`: a task has both `prompt` and `agent`, or `forge` alone"
                .to_owned(),
        ),
        (
            r#"proofread = { agent = "writer" }"#,
            "28: the task \"proofread\" has no `prompt`: a task has both `prompt` and `agent`, or `forge` alone"
                .to_owned(),
        ),
        (
            r#"proofread = { prompt = "a.md", agent = "writer", asks = { publish = 1 } }
publish = { forge = "publish.md" }"#,
            "28: the task \"publish\", which \"proofread\" asks, has no agent to answer".to_owned(),
        ),
    ] {
        assert_eq!(problems(&with(task)), expected, "{task}");
    }
}
