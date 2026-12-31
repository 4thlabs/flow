//! The main line of a map: the longest way from the first state to an end.

/// How many steps the search of the main line takes at most. The longest simple path is hard to find in a large graph,
/// and the detail comes over the wire: past this, the longest found is kept, and the page never hangs.
const STEPS: u32 = 100_000;

/// The states of the main line, in order, as indices of `next`: the longest simple path from `first` to a state with no
/// way out, or from `first` at all when no end can be reached.
///
/// `next` gives the states that each state goes to, in the order of its ways out, which the file's author chose: the
/// search tries them in that order and keeps the first longest found, so that the same workflow always gives the same
/// line.
pub(crate) fn main_line(next: &[Vec<usize>], first: usize) -> Vec<usize> {
    let mut path = vec![first];
    let mut tried = vec![0];
    let mut on_path = vec![false; next.len()];
    let mut to_end = if next[first].is_empty() {
        path.clone()
    } else {
        Vec::new()
    };
    let mut longest = path.clone();
    let mut steps = 0;

    on_path[first] = true;

    while let (Some(&state), Some(tried_here)) = (path.last(), tried.last_mut()) {
        let Some(&to) = next[state].get(*tried_here).filter(|_| steps < STEPS) else {
            on_path[state] = false;
            path.pop();
            tried.pop();
            continue;
        };

        *tried_here += 1;

        if on_path[to] {
            continue;
        }

        steps += 1;
        on_path[to] = true;
        path.push(to);
        tried.push(0);

        if next[to].is_empty() && path.len() > to_end.len() {
            to_end.clone_from(&path);
        }

        if path.len() > longest.len() {
            longest.clone_from(&path);
        }
    }

    if to_end.is_empty() { longest } else { to_end }
}

#[cfg(test)]
mod tests {
    use super::main_line;

    #[test]
    fn the_longest_way_to_an_end_wins_over_a_longer_loop() {
        // 0 → 1 → 3 (end), 0 → 2 → 1 → 3, and 3 is the end; 2 also goes to 4, which loops back to 2.
        let next = vec![vec![1, 2], vec![3], vec![1, 4], vec![], vec![2]];

        assert_eq!(main_line(&next, 0), vec![0, 2, 1, 3]);
    }

    #[test]
    fn with_no_end_the_longest_way_is_kept() {
        let next = vec![vec![1], vec![2, 0], vec![0]];

        assert_eq!(main_line(&next, 0), vec![0, 1, 2]);
    }

    #[test]
    fn the_first_of_two_equal_ways_is_kept() {
        let next = vec![vec![1, 2], vec![3], vec![3], vec![]];

        assert_eq!(main_line(&next, 0), vec![0, 1, 3]);
    }
}
