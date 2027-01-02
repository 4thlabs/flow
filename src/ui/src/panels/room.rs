//! The sizes of the groups of the dock, as they show: those that the user chose, where the dock has the room, and less
//! where it has not.

use nsh_base::dock::{DockAreaLayout, DockNode, NodeId};
use nsh_core::geometry::{Along, Axis};
use nsh_core::prelude::*;

/// The least that nsh gives a group.
const LEAST: f32 = 100.0;

/// What the last group of a split keeps, which takes what the others leave: half of the split, where it is less.
const LAST: f32 = 160.0;

/// The room that nsh leaves between two groups, where the line shows.
const LINE: f32 = 1.0;

/// Under this, two sizes are the same one on the screen: nsh measures a group once it is laid out.
const SAME: f32 = 0.5;

/// `kept` as it shows in a dock with this `room`. In a split that lacks some, the last group that has a size gives way
/// first, then the one before it, each down to its least. nsh would leave the last group of the split its least alone.
pub(crate) fn fitted(kept: &DockAreaLayout, room: Size<Points>) -> DockAreaLayout {
    let mut fitted = kept.clone();

    fit(&mut fitted.center, room);
    fitted
}

/// The layout to keep once the user has changed the one that shows of `kept`, in this `room`, to `changed`. A group
/// whose size is still the one that showed keeps the size that the user chose for it: it only gave way to the room. But
/// where a line was pulled, what shows once it is let go stays as it is.
pub(crate) fn given(
    kept: &DockAreaLayout,
    changed: &DockAreaLayout,
    room: Size<Points>,
) -> DockAreaLayout {
    let (chosen, shown) = (slots(&kept.center), slots(&fitted(kept, room).center));
    let mut given = changed.clone();

    give_back(&mut given.center, &chosen, &shown);

    let (now, next) = (slots(&changed.center), slots(&fitted(&given, room).center));
    let has_same_groups = now
        .iter()
        .map(|slot| slot.id)
        .eq(chosen.iter().map(|slot| slot.id));

    if has_same_groups && !now.iter().zip(&next).all(|(now, next)| now.is_same(next)) {
        return changed.clone();
    }

    given
}

/// A place of a split: what is in it, and its size.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Slot {
    id: Option<NodeId>,
    /// None for the last one of its split: it takes what the others leave, whatever its size.
    size: Option<Points>,
}

impl Slot {
    /// Whether both show at the same size.
    fn is_same(&self, other: &Self) -> bool {
        match (self.size, other.size) {
            (Some(one), Some(other)) => (one - other).0.abs() < SAME,
            (one, other) => one == other,
        }
    }
}

/// Every place of the splits under `node`, in their order.
fn slots(node: &DockNode) -> Vec<Slot> {
    let DockNode::Split {
        children, sizes, ..
    } = node
    else {
        return Vec::new();
    };
    let last = children.len().saturating_sub(1);

    children
        .iter()
        .enumerate()
        .flat_map(|(at, child)| {
            let size = sizes.get(at).copied().flatten().filter(|_| at < last);
            let id = child.id();

            [Slot { id, size }].into_iter().chain(slots(child))
        })
        .collect()
}

/// Gives each place under `node` its size of `chosen`, where it still has the one of `shown`.
fn give_back(node: &mut DockNode, chosen: &[Slot], shown: &[Slot]) {
    let DockNode::Split {
        children, sizes, ..
    } = node
    else {
        return;
    };

    for (child, size) in children.iter().zip(sizes) {
        let (id, now) = (child.id(), *size);
        let chosen = chosen.iter().zip(shown).find_map(|(chosen, shown)| {
            let is_it = id.is_some() && shown.id == id && shown.is_same(&Slot { id, size: now });

            is_it.then_some(chosen.size).flatten()
        });

        *size = chosen.or(now);
    }

    for child in children {
        give_back(child, chosen, shown);
    }
}

/// Cuts the sizes under `node` to what this `room` holds.
fn fit(node: &mut DockNode, room: Size<Points>) {
    let DockNode::Split {
        axis,
        children,
        sizes,
        ..
    } = node
    else {
        return;
    };
    let all = room.along(*axis).0;
    let Some(last) = children.len().checked_sub(1) else {
        return;
    };

    sizes.resize(children.len(), None);
    cut(&mut sizes[..last], all);

    let taken: f32 = sizes[..last].iter().flatten().map(|size| size.0).sum();
    let sharing = 1 + sizes[..last].iter().filter(|size| size.is_none()).count();
    let left = (all - taken - LINE * last as f32).max(0.0) / sharing as f32;

    for (at, child) in children.iter_mut().enumerate() {
        let along = sizes[at].filter(|_| at < last).unwrap_or(px(left));
        let room = match axis {
            Axis::Horizontal => size(along, room.height),
            Axis::Vertical => size(room.width, along),
        };

        fit(child, room);
    }
}

/// Cuts `sizes`, those of a split that has `all` points but the one of its last group, so that it has its room.
fn cut(sizes: &mut [Option<Points>], all: f32) {
    let taken: f32 = sizes
        .iter()
        .map(|size| size.map_or(LEAST, |size| size.0.max(LEAST)) + LINE)
        .sum();
    let mut over = taken + LAST.min(all / 2.0) - all;

    for size in sizes.iter_mut().rev().flatten() {
        let gives = over.min(size.0 - LEAST);

        if gives > 0.0 {
            *size = px(size.0 - gives);
            over -= gives;
        }
    }
}

#[cfg(test)]
mod tests {
    use nsh_base::dock::DockLayout;

    use super::*;
    use crate::panels::Panel;

    /// Groups of one panel each, along `axis`, each of its size but the last one.
    fn split(axis: Axis, heights: &[f32]) -> DockAreaLayout {
        let sizes = heights.iter().map(|&height| Some(px(height))).chain([None]);
        let split = match axis {
            Axis::Horizontal => DockLayout::h_split(),
            Axis::Vertical => DockLayout::v_split(),
        };

        DockAreaLayout::new(
            Panel::SHOWN
                .into_iter()
                .zip(sizes)
                .fold(split, |split, (panel, size)| {
                    split.child(DockLayout::tabs().panel(panel.id()), size)
                }),
        )
    }

    fn heights(layout: &DockAreaLayout) -> Vec<f32> {
        let slots = slots(&layout.center).into_iter();

        slots.filter_map(|slot| Some(slot.size?.0)).collect()
    }

    /// `layout` once the user pulled its lines to these `heights`, which nsh reports for every group.
    fn pulled(layout: &DockAreaLayout, heights: &[f32]) -> DockAreaLayout {
        let mut layout = layout.clone();

        if let DockNode::Split { sizes, .. } = &mut layout.center {
            *sizes = heights.iter().map(|&height| Some(px(height))).collect();
        }

        layout
    }

    fn room(all: f32) -> Size<Points> {
        size(px(all), px(all))
    }

    #[test]
    fn the_groups_that_have_a_size_leave_the_last_one_its_room() {
        for (kept, all, shown) in [
            (vec![204.0], 800.0, vec![204.0]),
            (vec![700.0], 861.0, vec![700.0]),
            (vec![700.0], 800.0, vec![639.0]),
            (vec![700.0], 320.0, vec![159.0]),
            (vec![700.0], 300.0, vec![149.0]),
            (vec![700.0], 180.0, vec![100.0]),
            // The one nearest to the last one gives way first.
            (vec![300.0, 300.0], 700.0, vec![300.0, 238.0]),
            (vec![300.0, 300.0], 500.0, vec![238.0, 100.0]),
            // One smaller than nsh shows it gives nothing.
            (vec![300.0, 60.0], 400.0, vec![138.0, 60.0]),
        ] {
            for axis in [Axis::Horizontal, Axis::Vertical] {
                assert_eq!(
                    heights(&fitted(&split(axis, &kept), room(all))),
                    shown,
                    "{kept:?} in {all}"
                );
            }
        }
    }

    #[test]
    fn a_split_in_another_one_has_the_room_of_its_place() {
        let inner = DockLayout::v_split()
            .child(DockLayout::tabs().panel(Panel::Story.id()), Some(px(500.0)))
            .child(DockLayout::tabs().panel(Panel::Details.id()), None);
        let layout = DockAreaLayout::new(
            DockLayout::v_split()
                .child(DockLayout::tabs().panel(Panel::Map.id()), Some(px(200.0)))
                .child(inner, None),
        );

        // Whether nsh joins the two splits or not, the last group has its room.
        let shown = heights(&fitted(&layout, room(600.0)));

        assert_eq!(shown.iter().sum::<f32>(), 600.0 - 2.0 - LAST, "{shown:?}");
    }

    #[test]
    fn what_only_gave_way_keeps_the_size_that_the_user_chose() {
        let kept = split(Axis::Vertical, &[300.0, 300.0]);
        let low = room(600.0);
        let shown = fitted(&kept, low);

        assert_eq!(heights(&shown), [300.0, 138.0]);

        // Another tab, or another panel in front: no size changed.
        assert_eq!(heights(&given(&kept, &shown, low)), [300.0, 300.0]);

        for (to, to_keep) in [
            // The line of the second one is pulled, and the first one stays.
            ([300.0, 118.0, 180.0], [300.0, 118.0]),
            // The one of the first, which pushes the second.
            ([250.0, 188.0, 160.0], [250.0, 188.0]),
            // The second one would take more than it shows, if it was given back.
            ([200.0, 138.0, 260.0], [200.0, 138.0]),
        ] {
            let pulled = pulled(&shown, &to);

            assert_eq!(heights(&given(&kept, &pulled, low)), to_keep, "{to:?}");
            assert_eq!(
                heights(&fitted(&given(&kept, &pulled, low), low)),
                to[..2],
                "it does not move once it is let go"
            );
        }
    }
}
