//! The handle between two parts that the user resizes: a line, and the thumb over it.
//!
//! Modified from nsh `v0.12.0`, Apache 2.0, Copyright 2026 Longbridge, whose licence is in `nsh-LICENSE-APACHE`:
//! `examples/nsh-gallery-ui/look/workspace.tsx`.

use nsh_core::element::StyleRefinement;
use nsh_core::prelude::*;

use crate::theme::colour;

/// The shape of the thumb of a handle: none at rest, a faint pill under the pointer, and a long solid one while the
/// user pulls the handle, or has the keyboard on it.
pub(crate) const THUMB: &str = "h-11 w-[3px] rounded-full opacity-0 scale-y-0 transition duration-150 ease-out \
    group-hover:opacity-40 group-hover:scale-y-[0.45] \
    group-focus-visible:opacity-90 group-focus-visible:scale-y-100 \
    group-active:opacity-90 group-active:scale-y-100";

/// The thumb of a handle, in `quiet`, whose shape is [`THUMB`].
pub(crate) fn thumb(style: StyleRefinement) -> StyleRefinement {
    style.bg(colour(|theme| theme.quiet))
}

/// The line of a handle, in `line`, as thin as nsh draws it: a point.
pub(crate) fn hairline(style: StyleRefinement) -> StyleRefinement {
    style.bg(colour(|theme| theme.line))
}
