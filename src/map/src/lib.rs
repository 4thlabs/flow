//! The layout of a workflow as a metro map, a pure function with no window: its states are stations, and its ways out
//! are lines with right angles and round corners.
//!
//! The longest way from the first state to an end is the main line, straight, from left to right. A way that skips
//! states goes above it, one that goes back goes below, a state off it on one of those sides, between its neighbours,
//! and no line crosses a station that it does not serve. The tasks that the task of a state may ask are stops, in a
//! column on the left of its station, each tied to it. The UI measures the texts, as only it knows their font, and
//! draws what [`lay_out`] gives. The map names no state, task or workflow: it follows from the
//! [`WorkflowDetail`](flow_api::WorkflowDetail) alone.

mod error;
mod geometry;
mod layout;
mod main_line;
mod off_line;
mod stops;
mod words;

pub use error::{MapError, Problem};
pub use geometry::{Point, Rect, Size};
pub use layout::{Line, Map, Side, Station, Stop, Text, lay_out};
