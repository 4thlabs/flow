//! The reader of `theme.toml`, the colours that a maintainer gives the window and the page in place of flow's.

use std::collections::BTreeMap;
use std::iter;

use flow_api::Theme;
use serde::Deserialize;
use serde::de::value::{Error, MapDeserializer};
use toml::Spanned;

use crate::problems::{Finder, Problems};

/// Reads a theme from `text`, the content of its TOML file: each name it gives a colour, and flow's for the others.
///
/// # Errors
///
/// Every unknown name and every colour that is not `#rrggbb`, each at the line of its name. When the form of the file is
/// wrong, only the first problem of it: serde stops there.
pub fn read(text: &str) -> Result<Theme, Problems> {
    let mut finder = Finder::new(text);

    let entries: BTreeMap<Spanned<String>, Spanned<String>> = match toml::from_str(text) {
        Ok(entries) => entries,
        Err(error) => {
            let at = error.span().map_or(0, |span| span.start);

            return Err(finder.only(at, error.message()));
        }
    };

    // One entry at a time, so that each wrong one is its own problem: serde would stop at the first.
    for entry in &entries {
        let one = MapDeserializer::<_, Error>::new(iter::once(as_str(entry)));

        if let Err(error) = Theme::deserialize(one) {
            let name = entry.0;

            finder.add(name.span().start, format!("{}: {error}", name.get_ref()));
        }
    }

    finder.finish(())?;

    let all = MapDeserializer::<_, Error>::new(entries.iter().map(as_str));
    let theme = Theme::deserialize(all);

    Ok(theme.expect("each entry passed alone above, and a TOML table names nothing twice"))
}

/// An entry of the file, as serde reads it.
fn as_str<'a>((name, colour): (&'a Spanned<String>, &'a Spanned<String>)) -> (&'a str, &'a str) {
    (name.get_ref(), colour.get_ref())
}

#[cfg(test)]
mod tests {
    use flow_api::Colour;

    use super::*;

    fn colour(text: &str) -> Colour {
        text.parse().expect("a colour")
    }

    #[test]
    fn a_name_takes_its_colour_and_the_others_flows() {
        let theme = read("attention = \"#FF0000\"\n").expect("a theme");
        let expected = Theme {
            attention: colour("#ff0000"),
            ..Theme::default()
        };

        assert_eq!(theme, expected);
    }

    #[test]
    fn an_empty_file_is_flows_theme() {
        assert_eq!(read(""), Ok(Theme::default()));
    }

    #[test]
    fn each_wrong_entry_is_a_problem_at_its_name() {
        let text = "ground = \"#abc\"\ntext = \"#f4f2ee\"\nshade = \"#000000\"\nwell = \"black\"\n";
        let problems = read(text).expect_err("three problems");
        let found: Vec<_> = problems
            .iter()
            .map(|problem| (problem.line, problem.text.as_str()))
            .collect();

        assert_eq!(found.len(), 3, "{problems}");
        assert_eq!(found[0].0, 1);
        assert!(found[0].1.starts_with("ground: "), "{}", found[0].1);
        assert!(found[0].1.contains("#abc"), "{}", found[0].1);
        assert_eq!(found[1].0, 3);
        assert!(found[1].1.starts_with("shade: "), "{}", found[1].1);
        assert!(found[1].1.contains("unknown field"), "{}", found[1].1);
        assert_eq!(found[2].0, 4);
        assert!(found[2].1.starts_with("well: "), "{}", found[2].1);
        assert!(found[2].1.contains("black"), "{}", found[2].1);
    }

    #[test]
    fn a_wrong_form_is_one_problem_at_its_place() {
        let problems = read("ground = \"#17181b\"\nwell = 3\n").expect_err("a problem");
        let lines: Vec<_> = problems.iter().map(|problem| problem.line).collect();

        assert_eq!(lines, [2]);
    }
}
