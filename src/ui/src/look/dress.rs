//! What nsh draws by itself, in the colours of the theme: the parts of a text in Markdown that it styles, its scroll
//! bars, and what it may draw with its tokens later.
//!
//! nsh's components take their own colours from its tokens, as shadcn/ui names them: each of them is one of the theme
//! here, so that a theme changes them as it changes the rest.

use flow_api::{Colour, Theme};
use nsh_base::{
    CodeHighlighter, ScrollbarLook, ScrollbarMode, ScrollbarTheme, set_scrollbar_theme,
};
use nsh_core::element::StyleRefinement;
use nsh_core::prelude::*;

use crate::fonts;
use crate::theme::colour;

/// A token of nsh, and the colour of the theme that it takes.
type Token = (&'static str, fn(&Theme) -> Colour);

/// The tokens of nsh that it draws with, and those that go with them.
const TOKENS: [Token; 21] = [
    ("background", |theme| theme.ground),
    ("foreground", |theme| theme.text),
    ("card", |theme| theme.panel),
    ("card-foreground", |theme| theme.text),
    ("popover", |theme| theme.panel),
    ("popover-foreground", |theme| theme.text),
    ("muted", |theme| theme.panel),
    ("muted-foreground", |theme| theme.quiet),
    ("secondary", |theme| theme.panel),
    ("secondary-foreground", |theme| theme.text),
    ("accent", |theme| theme.selected),
    ("accent-foreground", |theme| theme.text),
    ("border", |theme| theme.line),
    ("input", |theme| theme.edge),
    ("primary", |theme| theme.working),
    ("primary-foreground", |theme| theme.ground),
    ("brand", |theme| theme.working),
    ("brand-foreground", |theme| theme.ground),
    ("ring", |theme| theme.working),
    ("destructive", |theme| theme.attention),
    ("destructive-foreground", |theme| theme.ground),
];

/// Draws what is made from here on in `theme`: its parts find it by [`colour`], and nsh takes its tokens and its scroll
/// bars from it. The families of the fonts are set with the colours, and again once they are registered: nsh takes its
/// tokens whole, so that one of the two alone could take the other away.
pub(crate) fn dress(theme: Theme) {
    provide_context(theme);
    // Code is all in `text`, as in the changes of a run: the web runtime brings nsh's own palette of a syntax.
    provide_context(CodeHighlighter::new(|_| Vec::new()));

    let colours = TOKENS.map(|(name, pick)| (name, colour(pick)));

    effect(move || {
        let families = fonts::families().get();
        let mut drawn = Tokens::clone(&untracked(tokens));

        for (name, colour) in colours {
            drawn.set_color(name, colour);
        }

        for (name, family) in families {
            drawn.set_font(name, family);
        }

        set_tokens(drawn);
    });

    set_scrollbar_theme(Some(bars("right-0")));
}

/// The scroll bars of a column whose right edge the user pulls: nsh's handle takes the mouse on its last 4 points, and
/// the bar is beside them.
pub(crate) fn bars_by_a_line() -> ScrollbarTheme {
    bars("right-[4px]")
}

/// The scroll bars: a thin thumb in `quiet`, seen while what it is on scrolls, and while the pointer is where it is: a
/// mouse whose wheel goes one way finds it there, and drags it. `right` is the class that places the upright one.
fn bars(right: &str) -> ScrollbarTheme {
    let thumb = StyleRefinement::default()
        .rounded_full()
        .bg(colour(|theme| theme.quiet).opacity(0.5));
    let look = |class: String| {
        let mut look = ScrollbarLook::default();

        look.class = Some(SharedString::from(class));
        look.thumb_style = thumb.clone().into();
        look
    };
    let mut bars = ScrollbarTheme::default();

    bars.mode = ScrollbarMode::Hover;
    bars.motion.idle = 1000.0;
    bars.motion.exit = 300.0;
    bars.vertical = Some(look(format!("absolute inset-y-0 {right} w-2 p-[2px]")));
    bars.horizontal = Some(look("absolute inset-x-0 bottom-0 h-2 p-[2px]".to_owned()));
    bars
}
