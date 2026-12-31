//! The time that the age of a run counts to, which the root moves on each minute.

use std::time::Duration;

use nsh_core::prelude::*;
use nsh_core::time::unix_ms;

/// The minutes that the root has counted, which what reads [`now_ms`] follows.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Minutes(u64);

/// Now, in milliseconds since the epoch. What reads it is drawn again each minute.
pub(crate) fn now_ms() -> f64 {
    global::<Minutes>().with(|_| ());
    unix_ms()
}

/// Moves the time on each minute, for as long as the view that calls it is there.
pub(crate) fn tick() {
    spawn(async {
        loop {
            timer(Duration::from_secs(60)).await;
            global::<Minutes>().update(|minutes| minutes.0 += 1);
        }
    });
}
