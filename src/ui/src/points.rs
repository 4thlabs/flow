//! The rules of the UI on the points of a run, with no view: what the panel of the findings shows of each kind of point
//! that the workflow declares, from the finished reports of the journal, and what a value of a point says as one text.
//! They name no kind and no key: all comes from the kinds, as flow gives them.

use flow_api::{Entry, Form, Point, Said, What, WorkflowKey, WorkflowPoint};

/// How much a value of a key of the form `OneOf` weighs, by its place among the values of its key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Tone {
    /// The first value: drawn in `attention`.
    Attention,
    /// The second: drawn in `text`.
    Text,
    /// The others: drawn in `quiet`.
    Quiet,
}

/// A kind of point, with what the reports told of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Told {
    /// Its name.
    pub(crate) name: String,
    /// What it is.
    pub(crate) about: String,
    /// Its points, in the order they were first told.
    pub(crate) points: Vec<Shown>,
}

/// A point as the panel shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Shown {
    /// The values of its keys of the form `OneOf`, in the order of the keys, each with its weight.
    pub(crate) levels: Vec<(String, Tone)>,
    /// Its id, the value of its key of the form `id`, when its kind has one.
    pub(crate) id: Option<String>,
    /// Its first required text, when it has one.
    pub(crate) title: Option<String>,
    /// The ids of the points that it names, by its keys of the forms `ref` and `refs`, in the order of the keys.
    pub(crate) names: Vec<String>,
    /// Its other texts, each after the name of its key: the required ones first, then the others.
    pub(crate) texts: Vec<(String, String)>,
    /// What became of it: each point of a later report that names it, as its kind and its first required text.
    pub(crate) became: Vec<String>,
}

/// What the reports of `entries` told of each kind of `kinds`, in the order of the kinds. Only a finished report
/// counts, as only its points are in the memory of the run. A kind with a key of the form `id` gives each point once,
/// by its id, as the last report that told it gives it; a kind with none gives each of its points.
pub(crate) fn fold(kinds: &[WorkflowPoint], entries: &[Entry]) -> Vec<Told> {
    let told: Vec<(i64, &Point)> = entries
        .iter()
        .filter_map(|entry| match &entry.what {
            What::Report { report, .. } if report.outcome.is_finished() => {
                Some(report.points.iter().map(move |point| (entry.n, point)))
            }
            _ => None,
        })
        .flatten()
        .collect();

    kinds
        .iter()
        .map(|kind| Told {
            name: kind.name.clone(),
            about: kind.about.clone(),
            points: points_of(kind, kinds, &told),
        })
        .collect()
}

/// The points of `kind` in `told`, each with the place of its report, as the panel shows them.
fn points_of(kind: &WorkflowPoint, kinds: &[WorkflowPoint], told: &[(i64, &Point)]) -> Vec<Shown> {
    let own = told.iter().filter(|(_, point)| point.kind == kind.name);
    let id_key = kind.keys.iter().find(|key| key.form == Form::Id);
    // Each point once by its id, at the place it was first told, as the last report gives it.
    let mut kept: Vec<(Option<&str>, i64, &Point)> = Vec::new();

    for &(n, point) in own {
        let id = id_key.and_then(|key| point.text(&key.name));
        let again = id.and_then(|id| kept.iter().position(|(known, ..)| *known == Some(id)));

        match again {
            Some(at) => kept[at] = (id, n, point),
            None => kept.push((id, n, point)),
        }
    }

    kept.into_iter()
        .map(|(id, n, point)| {
            let became = id.map(|id| became(&kind.name, id, n, kinds, told));

            shown(kind, point, id, became.unwrap_or_default())
        })
        .collect()
}

/// What a point of `kind` shows, with its `id` and what `became` of it.
fn shown(kind: &WorkflowPoint, point: &Point, id: Option<&str>, became: Vec<String>) -> Shown {
    let levels = kind.keys.iter().filter_map(|key| {
        let Form::OneOf(values) = &key.form else {
            return None;
        };
        let value = point.text(&key.name)?;
        let tone = match values.iter().position(|known| known == value) {
            Some(0) => Tone::Attention,
            Some(1) => Tone::Text,
            _ => Tone::Quiet,
        };

        Some((value.to_owned(), tone))
    });
    let names = kind.keys.iter().flat_map(|key| {
        let said = matches!(key.form, Form::Ref(_) | Form::Refs(_))
            .then(|| point.keys.get(&key.name))
            .flatten();

        match said {
            Some(Said::Text(id)) => vec![id.clone()],
            Some(Said::Texts(ids)) => ids.clone(),
            None => Vec::new(),
        }
    });
    let mut texts = texts(kind, point);
    let title = texts
        .first()
        .filter(|(key, _)| key.required)
        .is_some()
        .then(|| texts.remove(0).1);

    Shown {
        levels: levels.collect(),
        id: id.map(str::to_owned),
        title,
        names: names.collect(),
        texts: texts
            .into_iter()
            .map(|(key, text)| (key.name.clone(), text))
            .collect(),
        became,
    }
}

/// What `said`, the value of a key, says as one text: a list is its texts, joined.
pub(crate) fn one_text(said: &Said) -> String {
    match said {
        Said::Text(text) => text.clone(),
        Said::Texts(texts) => texts.join(", "),
    }
}

/// The texts that `point` gives, each with its key, the required ones first, then the others, each group in the order
/// of the keys.
fn texts<'a>(kind: &'a WorkflowPoint, point: &Point) -> Vec<(&'a WorkflowKey, String)> {
    let mut keys: Vec<&WorkflowKey> = kind
        .keys
        .iter()
        .filter(|key| matches!(key.form, Form::Text | Form::Texts))
        .collect();

    keys.sort_by_key(|key| !key.required);
    keys.into_iter()
        .filter_map(|key| {
            let said = point.keys.get(&key.name)?;

            Some((key, one_text(said)))
        })
        .collect()
}

/// The points told after the report `n` whose key of the form `ref <of>` or `refs <of>` names `id`, a point of the kind
/// `of`: each as its kind, then its first required text.
fn became(
    of: &str,
    id: &str,
    n: i64,
    kinds: &[WorkflowPoint],
    told: &[(i64, &Point)],
) -> Vec<String> {
    let later = told.iter().filter(|(at, _)| *at > n);

    later
        .filter_map(|(_, point)| {
            let kind = kinds.iter().find(|kind| kind.name == point.kind)?;
            let names = kind
                .keys
                .iter()
                .any(|key| match (&key.form, point.keys.get(&key.name)) {
                    (Form::Ref(named), Some(Said::Text(text))) => named == of && text == id,
                    (Form::Refs(named), Some(Said::Texts(texts))) => {
                        named == of && texts.iter().any(|text| text == id)
                    }
                    _ => false,
                });
            let first = texts(kind, point)
                .into_iter()
                .find(|(key, _)| key.required)
                .map(|(_, text)| text);

            names.then(|| match first {
                Some(first) => format!("{}: {first}", kind.name),
                None => kind.name.clone(),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use flow_api::Outcome;

    use super::*;
    use crate::scene::{entry, kinds};

    fn text(said: &str) -> Said {
        Said::Text(said.to_owned())
    }

    fn issue(id: &str, level: &str, said: &str) -> Point {
        Point::new(
            "issue",
            [
                ("id", text(id)),
                ("level", text(level)),
                ("text", text(said)),
                ("where", text("a place")),
            ],
        )
    }

    #[test]
    fn a_point_found_again_is_shown_once_as_it_was_last_told() {
        let entries = [
            entry(
                1,
                Outcome::Done,
                vec![issue("I1", "small", "First."), issue("I2", "big", "Other.")],
            ),
            entry(2, Outcome::Done, vec![issue("I1", "some", "Again.")]),
        ];
        let told = fold(&kinds(), &entries);
        let issues: Vec<_> = told[0]
            .points
            .iter()
            .map(|point| (point.title.as_deref(), point.levels.clone()))
            .collect();

        assert_eq!(
            issues,
            [
                (Some("Again."), vec![("some".to_owned(), Tone::Text)]),
                (Some("Other."), vec![("big".to_owned(), Tone::Attention)]),
            ]
        );
    }

    #[test]
    fn a_point_of_a_kind_with_no_id_is_shown_each_time() {
        let note = |said: &str| Point::new("note", [("text", text(said))]);
        let entries = [
            entry(1, Outcome::Done, vec![note("Seen.")]),
            entry(2, Outcome::NothingToDo, vec![note("Seen.")]),
        ];
        let told = fold(&kinds(), &entries);

        assert_eq!(told[1].name, "note");
        assert_eq!(told[1].points.len(), 2);
        assert!(told[2].points.is_empty());
    }

    #[test]
    fn what_became_of_a_point_is_each_later_point_that_names_it() {
        let reply = |keys: Vec<(&'static str, Said)>| Point::new("reply", keys);
        let entries = [
            entry(
                1,
                Outcome::Done,
                vec![issue("I1", "big", "Broken."), issue("I2", "small", "Slow.")],
            ),
            entry(
                2,
                Outcome::Done,
                vec![
                    reply(vec![("issue", text("I1")), ("text", text("Mended."))]),
                    reply(vec![
                        (
                            "issues",
                            Said::Texts(vec!["I1".to_owned(), "I2".to_owned()]),
                        ),
                        ("text", text("Both tested.")),
                    ]),
                ],
            ),
        ];
        let told = fold(&kinds(), &entries);
        let became: Vec<_> = told[0]
            .points
            .iter()
            .map(|point| point.became.clone())
            .collect();
        let names: Vec<_> = told[2]
            .points
            .iter()
            .map(|point| point.names.clone())
            .collect();

        assert_eq!(
            became,
            [
                vec![
                    "reply: Mended.".to_owned(),
                    "reply: Both tested.".to_owned()
                ],
                vec!["reply: Both tested.".to_owned()],
            ]
        );
        assert_eq!(
            names,
            [
                vec!["I1".to_owned()],
                vec!["I1".to_owned(), "I2".to_owned()]
            ]
        );
        assert_eq!(told[0].points[0].id.as_deref(), Some("I1"));
        assert!(told[2].points[0].id.is_none());
    }

    #[test]
    fn what_a_point_found_again_became_is_what_came_after_it() {
        let entries = [
            entry(1, Outcome::Done, vec![issue("I1", "big", "Broken.")]),
            entry(
                2,
                Outcome::Done,
                vec![Point::new(
                    "reply",
                    [("issue", text("I1")), ("text", text("Mended."))],
                )],
            ),
            entry(3, Outcome::Done, vec![issue("I1", "big", "Still broken.")]),
        ];
        let told = fold(&kinds(), &entries);

        assert_eq!(told[0].points.len(), 1);
        assert!(told[0].points[0].became.is_empty());
    }

    #[test]
    fn a_report_that_did_not_finish_is_left_out() {
        let entries = [
            entry(
                1,
                Outcome::NeedsDecision,
                vec![issue("I1", "big", "Asked.")],
            ),
            entry(2, Outcome::Failed, vec![issue("I2", "big", "Failed.")]),
            entry(3, Outcome::NeedsAnswer, vec![issue("I3", "big", "Asks.")]),
        ];

        assert!(fold(&kinds(), &entries)[0].points.is_empty());
    }

    #[test]
    fn the_levels_weigh_by_their_place_and_the_texts_come_required_first() {
        let mut point = issue("I1", "small", "Last level.");

        point.keys.insert("aside".to_owned(), text("By the way."));

        let told = fold(&kinds(), &[entry(1, Outcome::Done, vec![point])]);
        let shown = &told[0].points[0];

        assert_eq!(shown.levels, [("small".to_owned(), Tone::Quiet)]);
        assert_eq!(shown.title.as_deref(), Some("Last level."));
        assert_eq!(
            shown.texts,
            [
                ("where".to_owned(), "a place".to_owned()),
                ("aside".to_owned(), "By the way.".to_owned()),
            ]
        );
    }
}
