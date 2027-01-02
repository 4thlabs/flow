//! The panels of the open run, in nsh's dock, which the user lays out as they want: they pull a tab to another group,
//! or to an edge of one, pull a line, and close a panel. The button `Panels`, in the heading, opens one again.

use std::cell::Cell;
use std::collections::BTreeMap;
use std::rc::Rc;

use flow_api::Run;
use nsh_base::dock::{
    DockArea, DockAreaApi, DockAreaLayout, DockPanel, DockPanelOptions, DockTab, dock_area,
};
use nsh_core::element::after_render;
use nsh_core::platform::InputModality;
use nsh_core::prelude::*;

use super::changes::changes;
use super::details::details;
use super::findings::findings;
use super::map::map;
use super::story::story;
use crate::components::{Opened, Viewed};
use crate::layout::Layout;
use crate::panels::{self, Panel};
use crate::{look, store};

/// The height that the dock always has: the column scrolls in a window too low for it.
const LEAST: f32 = 240.0;

/// The panels of the open run, laid out as `layout` says where the dock has the room, which `area` reaches. Another run
/// keeps the dock, the tabs that show among it, and takes a new content, which begins at its top. What a panel reads of
/// flow on its own, it reads only while `is_seen` and while it shows. Once a key has closed a panel, the keys go on
/// from the cross of its group, or from `menu`, the button that opens it again, where no group is left.
pub(super) fn dock(
    area: ComponentRef<DockArea>,
    menu: ElementRef,
    layout: Layout,
    is_seen: Memo<bool>,
) -> impl IntoElement {
    let run = computed(|| store::open_run().map(|run| run.name));
    // The room of the dock, once it is laid out: none shows but the one that the user chose until then.
    let room = signal(None::<Size<Points>>);
    let shown = computed(move || {
        layout.panels.with(|kept| match room.get() {
            Some(room) => panels::fitted(kept, room),
            None => kept.clone(),
        })
    });
    let change = move |changed: &DockAreaLayout| {
        let given = layout
            .panels
            .with_untracked(|kept| match room.get_untracked() {
                Some(room) => panels::given(kept, changed, room),
                None => changed.clone(),
            });

        layout.set_panels(given);
    };
    let crosses = Crosses {
        area,
        menu,
        layout,
        by_group: stored(BTreeMap::new()),
    };
    let mut chat = DockPanelOptions::new(Panel::Chat.id());

    chat.visible = Some(false);

    let panels = look::dock(dock_area())
        .component_ref(&area)
        .layout(move || Some(shown.get()))
        .on_layout_change(change)
        .panels(vec![chat])
        .handle_accessibility_label("Resize the panels")
        .render_tab(|tab: &DockTab| look::tab(named(tab), tab.active))
        .render_toolbar(move |tab: &DockTab| {
            look::bar_end(tab.closable.then(|| crosses.cross(tab)))
        })
        .render_drag_preview(|tab: &DockTab| look::dragged(named(tab)))
        .render_panel(move |panel: &DockPanel| {
            Panel::of(&panel.id).map_or_else(view, |panel| content(panel, run, is_seen))
        })
        .flex_1();

    // Out of the flow, the panels give the dock no height: groups with a height, in columns below the map, would hold it
    // open in a lower window, and its room is what cuts them.
    view()
        .test_id("dock")
        .relative()
        .flex_1()
        .min_h(px(LEAST))
        .border_t_1()
        .border_t_color(crate::theme::colour(|theme| theme.line))
        .child(
            view()
                .absolute()
                .inset_0()
                .on_layout(move |bounds: &Bounds<Points>| {
                    // A column that does not show has no room, and gives its groups no other size.
                    if bounds.size.height > px(0.0) && bounds.size.width > px(0.0) {
                        room.set(Some(bounds.size));
                    }
                })
                .child(panels),
        )
}

/// The crosses at the end of the rows of tabs, each of which closes the panel that shows in its group.
#[derive(Clone, Copy)]
struct Crosses {
    area: ComponentRef<DockArea>,
    menu: ElementRef,
    layout: Layout,
    /// The cross of each group that has one, by the id of the group.
    by_group: Stored<BTreeMap<u64, ElementRef>>,
}

impl Crosses {
    /// The cross of the group of `tab`, its panel that shows: made again as another one shows.
    fn cross(self, tab: &DockTab) -> impl IntoElement + use<> {
        let (panel, group) = (tab.panel.clone(), tab.group);
        let cross = element_ref();

        self.by_group.with(|crosses| crosses.insert(group, cross));

        look::close(format!("Close {}", named(tab)))
            .element_ref(&cross)
            .on_press(move |_: &()| {
                let Some(api) = self.area.api::<DockAreaApi>() else {
                    return;
                };

                self.by_group.with(|crosses| crosses.remove(&group));
                api.close_panel(panel.clone());

                if input_modality() == Some(InputModality::Keyboard) {
                    after_render(move || self.focus(group));
                }
            })
    }

    /// Focuses the cross of `group`, made again once it lost a panel, or the button of the menu.
    fn focus(self, group: u64) {
        let has_group = (self.layout.panels).with_untracked(|kept| panels::has_group(kept, group));
        let cross = self.by_group.with(|crosses| crosses.get(&group).copied());

        cross.filter(|_| has_group).unwrap_or(self.menu).focus();
    }
}

/// What the user reads on `tab`.
fn named(tab: &DockTab) -> &'static str {
    Panel::of(&tab.panel).map_or("", Panel::name)
}

/// What a panel shows of a run: it is drawn again as nsh places the panel elsewhere, where the user moves it or as the
/// dock takes its other form. All that outlives this is held here: the reads of flow, what the user opened, and where
/// the panel is scrolled, or the map is moved and zoomed.
#[derive(Clone)]
struct Shown {
    draw: Rc<dyn Fn() -> AnyElement>,
    /// Where it is scrolled. None for the map, which the user moves in its own way.
    at: Option<Signal<Point<Points>>>,
}

/// The same content, not one that draws the same.
impl PartialEq for Shown {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.draw, &other.draw)
    }
}

impl Shown {
    /// What `panel` shows of `run`, from its top. It reads flow while `is_read`.
    fn new(panel: Panel, run: Run, is_read: Memo<bool>) -> Self {
        let opened = Opened::new();
        let viewed = Viewed::new();
        let draw: Rc<dyn Fn() -> AnyElement> = match panel {
            Panel::Map => Rc::new(move || map(viewed).into_element()),
            Panel::Story => Rc::new(move || story(opened)),
            Panel::Changes => Rc::new(changes(run, is_read)),
            Panel::Findings => Rc::new(findings(run, is_read)),
            Panel::Details => Rc::new(|| details().into_element()),
            Panel::Chat => Rc::new(|| view().into_element()),
        };

        Self {
            draw,
            at: (panel != Panel::Map).then(|| signal(Point::default())),
        }
    }
}

/// What `panel` shows of the run named `run`, made again for another one alone, in a place that the user
/// moves on its own.
///
/// nsh keeps each panel, one that does not show too, hidden, and says which one a group has in front: not which group
/// shows, where one alone does, on a compact window or while it takes the whole dock. A panel hidden takes no room, in
/// every case: its own size says whether it shows.
fn content(panel: Panel, run: Memo<Option<String>>, is_seen: Memo<bool>) -> View {
    let has_room = signal(false);
    let is_read = computed(move || is_seen.get() && has_room.get());
    let shown = computed(move || {
        let name = run.get()?;
        let run = untracked(store::open_run)?;

        Some((name, Shown::new(panel, run, is_read)))
    });

    view()
        .flex_1()
        .min_h(px(0.0))
        .on_layout(move |bounds: &Bounds<Points>| {
            has_room.set(bounds.size.width > px(0.0) && bounds.size.height > px(0.0));
        })
        .child(each(
            move || shown.get().into_iter().collect::<Vec<_>>(),
            |(name, _)| name.clone(),
            move |shown, _| {
                let (_, shown) = shown.get_untracked();

                placed(shown)
            },
        ))
}

/// What `shown` draws, where the user scrolled it: nsh scrolls a new view from its top, and one that it hid may have
/// lost its place, so that it goes back there as it takes its room.
fn placed(shown: Shown) -> AnyElement {
    let Shown { draw, at } = shown;
    let Some(at) = at else { return draw() };

    let scrolled = element_ref();
    let has_room = Cell::new(false);

    scroll()
        .element_ref(&scrolled)
        .flex_1()
        .on_layout(move |bounds: &Bounds<Points>| {
            let had_room = has_room.replace(bounds.size.height > px(0.0));

            if has_room.get() && !had_room {
                scrolled.scroll_to(at.get_untracked(), false);
            }
        })
        .on_scroll(move |event: &ScrollEvent| {
            if event.size.height > px(0.0) {
                at.set(event.offset);
            }
        })
        .child(draw())
        .into_element()
}

/// The button `Panels`, `trigger`, which opens the menu of the panels of `area`: each one, with a mark while it is
/// open, which a press opens or closes, then what gives back the first `layout`. The last panel open stays.
pub(super) fn menu(
    area: ComponentRef<DockArea>,
    trigger: ElementRef,
    layout: Layout,
) -> impl IntoElement {
    // The panel that comes back, until it is in the layout. nsh selects only a panel that its dock holds, which it does
    // once the layout is back from flow. Where one group shows at a time, the one of the panel comes then.
    let back = signal(None::<Panel>);

    effect(move || {
        let Some(panel) = back.get() else { return };

        if layout.panels.with(|layout| panels::is_open(layout, panel))
            && let Some(api) = area.api::<DockAreaApi>()
        {
            api.select_panel(panel.id());
            back.set(None);
        }
    });

    let toggle = move |panel: Panel| {
        let Some(api) = area.api::<DockAreaApi>() else {
            return;
        };

        // Not the one of `layout`: a group has an id only once nsh has laid it out.
        let layout = api.layout();

        if panels::is_open(&layout, panel) {
            api.close_panel(panel.id());
            return;
        }

        if let Some(place) = panels::place(&layout, panel) {
            api.move_panel(panel.id(), place);
            back.set(Some(panel));
        }
    };

    look::opens(look::panels("Panels").element_ref(&trigger))
        .children(Panel::SHOWN.map(|panel| {
            look::item(panel.name(), move || {
                Some(layout.panels.with(|layout| panels::is_open(layout, panel)))
            })
            .disabled(move || {
                layout
                    .panels
                    .with(|layout| panels::is_open(layout, panel) && !panels::closes(layout, panel))
            })
            .on_select(move || toggle(panel))
        }))
        .child(look::apart())
        .child(look::item("Reset the layout", || None).on_select(move || layout.reset()))
}

#[cfg(test)]
mod tests;
