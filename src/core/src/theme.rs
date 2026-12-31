//! The reader of `theme.toml`, the colours that a maintainer gives the window and the page in place of flow's.

use std::collections::BTreeMap;
use std::iter;

use flow_api::Theme;
use serde::Deserialize;
use serde::de::value::MapDeserializer;
use toml::de::Error;
use toml::{Spanned, Value};

use crate::problems::{Finder, Problems};

/// Reads a theme from `text`, the content of its TOML file: each name it gives a colour, and flow's for the others.
///
/// # Errors
///
/// Every unknown name and every value that is not a colour written `#rrggbb`, each at the line of its name. When the
/// text is not TOML, only its first problem: the parser stops there.
pub fn read(text: &str) -> Result<Theme, Problems> {
    let mut finder = Finder::new(text);

    let entries: BTreeMap<Spanned<String>, Value> = match toml::from_str(text) {
        Ok(entries) => entries,
        Err(error) => {
            let at = error.span().map_or(0, |span| span.start);

            return Err(finder.only(at, error.message()));
        }
    };

    // One entry at a time, so that each wrong one is its own problem: serde would stop at the first.
    for (name, value) in &entries {
        let one = iter::once((name.get_ref().as_str(), value.clone()));

        if let Err(error) = Theme::deserialize(MapDeserializer::<_, Error>::new(one)) {
            let problem = format!("{}: {}", name.get_ref(), error.message());

            finder.add(name.span().start, problem);
        }
    }

    finder.finish(())?;

    let all = entries
        .into_iter()
        .map(|(name, value)| (name.into_inner(), value));
    let theme = Theme::deserialize(MapDeserializer::<_, Error>::new(all));

    Ok(theme.expect("each entry passed alone above, and a TOML table names nothing twice"))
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
        let text = "ground = \"#abc\"\ntext = \"#f4f2ee\"\nshade = \"#000000\"\nwell = \"black\"\nline = 3\n[edge]\nwidth = 1\n";
        let problems = read(text).expect_err("five problems");
        let found: Vec<_> = problems
            .iter()
            .map(|problem| (problem.line, problem.text.as_str()))
            .collect();

        assert_eq!(found.len(), 5, "{problems}");
        assert_eq!(found[0].0, 1);
        assert!(found[0].1.starts_with("ground: "), "{}", found[0].1);
        assert!(found[0].1.contains("#abc"), "{}", found[0].1);
        assert_eq!(found[1].0, 3);
        assert!(found[1].1.starts_with("shade: "), "{}", found[1].1);
        assert!(found[1].1.contains("unknown field"), "{}", found[1].1);
        assert_eq!(found[2].0, 4);
        assert!(found[2].1.starts_with("well: "), "{}", found[2].1);
        assert!(found[2].1.contains("black"), "{}", found[2].1);
        assert_eq!(found[3].0, 5);
        assert!(found[3].1.starts_with("line: "), "{}", found[3].1);
        assert_eq!(found[4].0, 6);
        assert!(found[4].1.starts_with("edge: "), "{}", found[4].1);
    }

    #[test]
    fn a_text_that_is_not_toml_is_one_problem_at_its_place() {
        let problems = read("ground = \"#17181b\"\nwell = \nline = \n").expect_err("a problem");
        let lines: Vec<_> = problems.iter().map(|problem| problem.line).collect();

        assert_eq!(lines, [2]);
    }
}
