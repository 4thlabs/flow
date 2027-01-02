//! The panels of the open run: what each one is called, how they are laid out at first, and where one that the user
//! closed comes back.

mod room;

use nsh_base::dock::{DockAreaLayout, DockLayout, DockNode, DockRegion, DockTarget, PanelId};
use nsh_core::overlay::Placement;
use nsh_core::prelude::*;

pub(crate) use room::{fitted, given};

/// How high the map is at first, and as it comes back, its tab included.
const MAP: f32 = 204.0;

/// How wide the place of the chat is, at the right of the other panels.
const CHAT: f32 = 320.0;

/// A panel of the open run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Panel {
    /// The map of its workflow.
    Map,
    /// What its journal tells, entry by entry.
    Story,
    /// What its branch changes.
    Changes,
    /// What its reports told, point by point.
    Findings,
    /// What flow knows of it.
    Details,
    /// The chat with its agent. It has no screen: it keeps its place, and shows nowhere.
    Chat,
}

impl Panel {
    /// Those that the user opens and closes, in the order of their menu.
    pub(crate) const SHOWN: [Self; 5] = [
        Self::Map,
        Self::Story,
        Self::Changes,
        Self::Findings,
        Self::Details,
    ];

    /// The key and the name of the panel. The storage keeps the key.
    const fn names(self) -> (&'static str, &'static str) {
        match self {
            Self::Map => ("map", "Map"),
            Self::Story => ("story", "Story"),
            Self::Changes => ("changes", "Changes"),
            Self::Findings => ("findings", "Findings"),
            Self::Details => ("details", "Details"),
            Self::Chat => ("chat", "Chat"),
        }
    }

    /// What the user reads on its tab.
    pub(crate) const fn name(self) -> &'static str {
        self.names().1
    }

    /// What nsh's dock knows it by.
    pub(crate) fn id(self) -> PanelId {
        PanelId::new(self.names().0)
    }

    /// The one that the dock knows by `id`, among those that the user opens and closes.
    pub(crate) fn of(id: &PanelId) -> Option<Self> {
        Self::SHOWN
            .into_iter()
            .find(|panel| panel.names().0 == id.as_str())
    }
}

/// The layout to begin with: the map on top, and below it the other panels in one group, which shows the story.
pub(crate) fn first() -> DockAreaLayout {
    let below = [
        Panel::Story,
        Panel::Changes,
        Panel::Findings,
        Panel::Details,
    ];
    let below = below
        .into_iter()
        .fold(DockLayout::tabs(), |group, panel| group.panel(panel.id()));
    let mut layout = DockAreaLayout::new(
        DockLayout::v_split()
            .child(DockLayout::tabs().panel(Panel::Map.id()), Some(px(MAP)))
            .child(below, None),
    );

    layout.right = Some(chat());
    layout
}

/// The place of the chat, in the dock at the right.
pub(crate) fn chat() -> DockRegion {
    let mut chat = DockRegion::new(DockLayout::tabs().panel(Panel::Chat.id()));

    chat.size = Some(px(CHAT));
    chat
}

/// The panels under `node`, group by group, each group with the id that nsh gave it.
fn groups(node: &DockNode) -> Vec<(Option<u64>, &[PanelId])> {
    match node {
        DockNode::Split { children, .. } => children.iter().flat_map(groups).collect(),
        DockNode::Tabs { id, panels, .. } => vec![(id.map(|id| id.as_u64()), panels)],
    }
}

/// The panels under `node`, in their order.
pub(crate) fn under(node: &DockNode) -> impl Iterator<Item = &PanelId> {
    groups(node).into_iter().flat_map(|(_, panels)| panels)
}

/// The panels open in `layout`, in their order: those in its middle, as the chat alone is beside it.
pub(crate) fn open(layout: &DockAreaLayout) -> impl Iterator<Item = &PanelId> {
    under(&layout.center)
}

/// Whether `panel` is open in `layout`.
pub(crate) fn is_open(layout: &DockAreaLayout, panel: Panel) -> bool {
    open(layout).any(|open| Panel::of(open) == Some(panel))
}

/// Whether the user can close `panel`, open in `layout`: the last one open stays.
pub(crate) fn closes(layout: &DockAreaLayout, panel: Panel) -> bool {
    is_open(layout, panel) && open(layout).count() > 1
}

/// Whether `layout` still has the `group`, by the id that nsh gave it.
pub(crate) fn has_group(layout: &DockAreaLayout, group: u64) -> bool {
    groups(&layout.center)
        .iter()
        .any(|(id, _)| *id == Some(group))
}

/// Where `panel` comes back in `layout`, which lacks it: the map on top of the others, in a group of its own, and
/// another one in the group that has one of those it was beside at first, else in the first group. None in a layout
/// that nsh has not laid out, whose groups have no ids.
pub(crate) fn place(layout: &DockAreaLayout, panel: Panel) -> Option<DockTarget> {
    let mut place = DockTarget::default();

    if panel == Panel::Map {
        place.group = layout.center.id()?.as_u64();
        place.side = Some(Placement::Top);
        place.size = Some(px(MAP));
        return Some(place);
    }

    let groups = groups(&layout.center);
    let is_beside = |panels: &[PanelId]| {
        panels
            .iter()
            .filter_map(Panel::of)
            .any(|panel| panel != Panel::Map)
    };
    let (group, _) = groups
        .iter()
        .find(|(_, panels)| is_beside(panels))
        .or(groups.first())?;

    place.group = (*group)?;
    Some(place)
}
