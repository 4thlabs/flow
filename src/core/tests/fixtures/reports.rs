//! The points that the tests of the engine make up, of the kinds of `POINTS`.

use flow_api::{Point, Said};

/// A finding of `POINTS`, whose `severity` is `high` or `low`.
pub fn finding(id: &str, severity: &str, again: Option<&str>) -> Point {
    let keys = [
        ("text", Said::from("x")),
        ("id", id.into()),
        ("severity", severity.into()),
        ("where", "a.rs:1".into()),
    ];
    let mut point = Point::new("finding", keys);

    if let Some(again) = again {
        point.keys.insert("again".to_owned(), again.into());
    }

    point
}
