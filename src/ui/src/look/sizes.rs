//! The two sizes of every control, for a pointer and for a finger, and the one place that chooses between them.
//!
//! Modified from nsh `v0.12.0`, Apache 2.0, Copyright 2026 Longbridge, whose licence is in `nsh-LICENSE-APACHE`:
//! `examples/nsh-gallery-ui/theme.ts`, `look/button.ts`, `look/field.tsx`, `look/choice.tsx`, `look/surface.tsx`
//! and `look/tabs.tsx`.

use nsh_core::EdgeInsets;
use nsh_core::prelude::*;

/// The width of the edge of a control, which one with no edge of its own has too, for the ring of the keyboard.
pub(super) const EDGE: f32 = 1.0;

/// The corner of a field, of a row and of an entry.
pub(super) const CORNER: f32 = 8.0;

/// The height that a finger reaches.
const FINGER: f32 = 44.0;

/// The height that a press reaches: that of a finger on a touch screen, and no more than what is drawn with a pointer.
pub(crate) fn finger() -> f32 {
    if is_desktop() { 0.0 } else { FINGER }
}

/// The size of a control of one line, in points.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Control {
    /// How high it is drawn.
    pub(super) height: f32,
    /// The size of its text.
    pub(super) text: f32,
    /// The space at the left and at the right of what it shows.
    pub(super) pad: f32,
}

impl Control {
    /// How far around it a press still reaches it: on a touch screen, what it lacks of the height of a finger.
    pub(super) fn slop(self) -> EdgeInsets {
        let lacks = (finger() - self.height).max(0.0);

        EdgeInsets::all(px(lacks / 2.0))
    }
}

/// The sizes of the UI, in points: [`sizes`] gives those of the device.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Sizes {
    /// A button.
    pub(super) button: Control,
    /// A button among the texts of a column.
    pub(super) small: Control,
    /// A field, and the trigger of a choice.
    pub(super) field: Control,
    /// A count between its two buttons, each as wide as `pad`.
    pub(super) stepper: Control,
    /// An option, and a row that opens a region.
    pub(super) option: Control,
    /// An item of the list that a choice opens.
    pub(super) item: Control,
    /// An entry of the side bar.
    pub(super) entry: Control,
    /// A tab.
    pub(super) tab: Control,
    /// The capsule of a count.
    pub(super) badge: Control,
    /// The space between an icon and its label.
    pub(super) gap: f32,
    /// The side of an icon.
    pub(super) icon: f32,
    /// The side of the ring of an option.
    pub(super) ring: f32,
    /// The side of the dot in the ring of the option checked.
    pub(super) dot: f32,
    /// The line of a text in a field of several lines.
    pub(super) line: f32,
    /// The title of a page.
    pub(super) title: f32,
    /// The title of a panel.
    pub(super) heading: f32,
    /// The name of a thing, and the text beside it.
    pub(super) body: f32,
    /// The title of a section, such as a group of a list.
    pub(super) section: f32,
    /// What is smaller still.
    pub(super) note: f32,
    /// The space inside a surface.
    pub(super) surface: f32,
    /// The corner of a surface.
    pub(super) corner: f32,
}

/// With a pointer and a keyboard: compact.
const POINTER: Sizes = Sizes {
    button: control(28.0, 13.0, 12.0),
    small: control(24.0, 12.0, 8.0),
    field: control(32.0, 14.0, 10.0),
    stepper: control(32.0, 14.0, 32.0),
    option: control(40.0, 14.0, 12.0),
    item: control(30.0, 14.0, 8.0),
    entry: control(28.0, 13.0, 9.0),
    tab: control(30.0, 13.0, 8.0),
    badge: control(16.0, 10.0, 5.0),
    gap: 6.0,
    icon: 14.0,
    ring: 16.0,
    dot: 6.0,
    line: 18.0,
    title: 20.0,
    heading: 17.0,
    body: 13.0,
    section: 12.0,
    note: 12.0,
    surface: 14.0,
    corner: 10.0,
};

/// On a touch screen: roomier.
const TOUCH: Sizes = Sizes {
    button: control(40.0, 15.0, 16.0),
    small: control(36.0, 14.0, 12.0),
    field: control(46.0, 15.0, 14.0),
    stepper: control(44.0, 15.0, 44.0),
    option: control(44.0, 15.0, 12.0),
    item: control(44.0, 15.0, 10.0),
    entry: control(44.0, 15.0, 12.0),
    tab: control(40.0, 13.0, 8.0),
    badge: control(20.0, 12.0, 6.0),
    gap: 8.0,
    icon: 16.0,
    ring: 22.0,
    dot: 8.0,
    line: 20.0,
    title: 24.0,
    heading: 20.0,
    body: 15.0,
    section: 13.0,
    note: 13.0,
    surface: 16.0,
    corner: 16.0,
};

/// A control `height` points high, its text at `text`, `pad` points in.
const fn control(height: f32, text: f32, pad: f32) -> Control {
    Control { height, text, pad }
}

/// The sizes of the device: those of a pointer on a desktop, a browser's included, and those of a finger elsewhere.
pub(super) fn sizes() -> &'static Sizes {
    if is_desktop() { &POINTER } else { &TOUCH }
}
