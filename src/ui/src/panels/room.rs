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
/// the split where a line was pulled keeps what shows once it is let go: a group that took its size back would move it.
pub(crate) fn given(
    kept: &DockAreaLayout,
    changed: &DockAreaLayout,
    room: Size<Points>,
) -> DockAreaLayout {
    let chosen = splits(&kept.center);
    let shown = splits(&fitted(kept, room).center);
    let before: Vec<_> = chosen.into_iter().zip(shown).collect();
    let mut given = changed.clone();

    give_back(&mut given.center, &before);
    given
}

/// A place of a split: what is in it, and its size.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Slot {
    id: Option<NodeId>,
    /// None for the last one of its split, which takes what the others leave.
    size: Option<Points>,
}

impl Slot {
    /// Whether both are of the same group, at the same size.
    fn is_same(&self, other: &Self) -> bool {
        let has_same_size = match (self.size, other.size) {
            (Some(one), Some(other)) => (one - other).0.abs() < SAME,
            (one, other) => one == other,
        };

        self.id.is_some() && self.id == other.id && has_same_size
    }
}

/// The places of `children`, which have these `sizes`.
fn slots(children: &[DockNode], sizes: &[Option<Points>]) -> Vec<Slot> {
    children
        .iter()
        .enumerate()
        .map(|(at, child)| Slot {
            id: child.id(),
            size: (sizes.get(at).copied().flatten()).filter(|_| at + 1 < children.len()),
        })
        .collect()
}

/// The places of each split under `node`, split by split.
fn splits(node: &DockNode) -> Vec<Vec<Slot>> {
    let DockNode::Split {
        children, sizes, ..
    } = node
    else {
        return Vec::new();
    };

    [slots(children, sizes)]
        .into_iter()
        .chain(children.iter().flat_map(splits))
        .collect()
}

/// Gives each place under `node` the size that the user chose for it, where it still has the one that showed. `before`
/// has the places of each split as the user chose them, then as they showed.
fn give_back(node: &mut DockNode, before: &[(Vec<Slot>, Vec<Slot>)]) {
    let DockNode::Split {
        children, sizes, ..
    } = node
    else {
        return;
    };

    leave_last(sizes, children.len());

    let now = slots(children, sizes);
    let is_pulled = before.iter().any(|(_, shown)| {
        now.iter()
            .map(|slot| slot.id)
            .eq(shown.iter().map(|slot| slot.id))
            && !now.iter().zip(shown).all(|(now, shown)| now.is_same(shown))
    });

    if !is_pulled {
        for (size, now) in sizes.iter_mut().zip(&now) {
            let chosen = (before.iter())
                .flat_map(|(chosen, shown)| chosen.iter().zip(shown))
                .find(|(_, shown)| shown.is_same(now))
                .and_then(|(chosen, _)| chosen.size);

            *size = chosen.or(*size);
        }
    }

    for child in children {
        give_back(child, before);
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

    leave_last(sizes, children.len());
    *sizes = cut(sizes, room.along(*axis).0);

    for (child, room) in children.iter_mut().zip(rooms(*axis, sizes, room)) {
        fit(child, room);
    }
}

/// Makes `sizes` those of `count` groups, the last one with none. Once a line is pulled, nsh gives the last one the
/// size that it has then, which is wrong in another room, and which nsh shares when a panel is dropped beside it.
fn leave_last(sizes: &mut Vec<Option<Points>>, count: usize) {
    sizes.truncate(count.saturating_sub(1));
    sizes.resize(count, None);
}

/// The room of each group of a split along `axis`, which has this `room`: its size, and an even part of what is left
/// for those that have none.
fn rooms(axis: Axis, sizes: &[Option<Points>], room: Size<Points>) -> Vec<Size<Points>> {
    let taken: f32 = sizes.iter().flatten().map(|size| size.0).sum();
    let lines = LINE * sizes.len().saturating_sub(1) as f32;
    let sharing = sizes.iter().filter(|size| size.is_none()).count().max(1);
    let left = px((room.along(axis).0 - taken - lines).max(0.0) / sharing as f32);

    sizes
        .iter()
        .map(|along| match axis {
            Axis::Horizontal => size(along.unwrap_or(left), room.height),
            Axis::Vertical => size(room.width, along.unwrap_or(left)),
        })
        .collect()
}

/// `sizes`, those of a split that has `all` points, cut so that its last group, which has none, has its room.
fn cut(sizes: &[Option<Points>], all: f32) -> Vec<Option<Points>> {
    let mut sizes = sizes.to_vec();
    let others = sizes.len().saturating_sub(1);
    let taken: f32 = sizes[..others]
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

    sizes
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

    /// The sizes of the groups, split by split, without those that have none. The last one of a split never has one.
    fn heights(layout: &DockAreaLayout) -> Vec<f32> {
        fn under(node: &DockNode) -> Vec<f32> {
            let DockNode::Split {
                children, sizes, ..
            } = node
            else {
                return Vec::new();
            };
            let own = sizes.iter().flatten().map(|size| size.0);

            own.chain(children.iter().flat_map(under)).collect()
        }

        under(&layout.center)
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

    /// The split under `node` at `at`, one of its children, whose sizes become `to`.
    fn pulled_in(layout: &DockAreaLayout, at: usize, to: &[f32]) -> DockAreaLayout {
        let mut layout = layout.clone();

        if let DockNode::Split { children, .. } = &mut layout.center
            && let DockNode::Split { sizes, .. } = &mut children[at]
        {
            *sizes = to.iter().map(|&size| Some(px(size))).collect();
        }

        layout
    }

    /// Side by side: the map over the story, then three groups.
    fn two_columns() -> DockAreaLayout {
        let tabs = |panel: Panel| DockLayout::tabs().panel(panel.id());
        let left = DockLayout::v_split()
            .child(tabs(Panel::Map), Some(px(700.0)))
            .child(tabs(Panel::Story), None);
        let right = DockLayout::v_split()
            .child(tabs(Panel::Changes), Some(px(300.0)))
            .child(tabs(Panel::Findings), Some(px(300.0)))
            .child(tabs(Panel::Details), None);

        DockAreaLayout::new(
            DockLayout::h_split()
                .child(left, Some(px(350.0)))
                .child(right, None),
        )
    }

    #[test]
    fn a_line_pulled_in_a_column_leaves_the_heights_of_the_other_one() {
        let (kept, low) = (two_columns(), room(700.0));
        let shown = fitted(&kept, low);

        assert_eq!(heights(&shown), [350.0, 539.0, 300.0, 238.0]);

        // The second one of the right would take more than it shows, if it was given back.
        let changed = pulled_in(&shown, 1, &[200.0, 238.0, 260.0]);
        let given_back = given(&kept, &changed, low);

        assert_eq!(heights(&given_back), [350.0, 700.0, 200.0, 238.0]);

        // As the line between the columns is pulled, neither of them is.
        let changed = pulled(&shown, &[200.0, 499.0]);

        assert_eq!(
            heights(&given(&kept, &changed, low)),
            [200.0, 700.0, 300.0, 300.0]
        );
    }

    #[test]
    fn a_split_in_a_split_keeps_its_sizes_as_its_own_room_changes() {
        let tabs = |panel: Panel| DockLayout::tabs().panel(panel.id());
        let side_by_side = DockLayout::h_split()
            .child(tabs(Panel::Changes), Some(px(300.0)))
            .child(tabs(Panel::Findings), None);
        let right = DockLayout::v_split()
            .child(side_by_side, Some(px(200.0)))
            .child(tabs(Panel::Details), None);
        let kept = DockAreaLayout::new(
            DockLayout::h_split()
                .child(tabs(Panel::Map), Some(px(350.0)))
                .child(right, None),
        );
        let low = room(700.0);
        let shown = fitted(&kept, low);

        assert_eq!(heights(&shown), [350.0, 200.0, 188.0]);

        // The line of the map goes to the left: what gave way there has more room, and no line of it was pulled.
        let changed = pulled(&shown, &[250.0, 449.0]);

        assert_eq!(heights(&given(&kept, &changed, low)), [250.0, 200.0, 300.0]);
    }

    #[test]
    fn the_last_group_has_no_size_in_what_is_kept_and_in_what_shows() {
        // As nsh writes it once a line was pulled, and as a UI may have kept it.
        let old = pulled(&split(Axis::Vertical, &[200.0]), &[200.0, 300.0]);
        let all = room(900.0);

        for layout in [fitted(&old, all), given(&old, &old, all)] {
            assert_eq!(heights(&layout), [200.0]);
        }
    }
}
