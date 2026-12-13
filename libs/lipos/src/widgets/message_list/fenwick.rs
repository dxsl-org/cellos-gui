// SPDX-License-Identifier: MIT OR Apache-2.0
//! Row heights with O(log n) offsets: a Fenwick (binary indexed) tree.

extern crate alloc;
use alloc::vec::Vec;

/// Heights of rows `0..len`; the top of a row and the row at a y are
/// O(log n).
#[derive(Clone, Debug, Default)]
pub(crate) struct Fenwick {
    /// The tree, 1-based.
    tree: Vec<f32>,
    /// Each row's height.
    values: Vec<f32>,
}

impl Fenwick {
    /// A tree of `heights`, built in O(n).
    pub(crate) fn from_heights(heights: Vec<f32>) -> Self {
        let mut tree = alloc::vec![0.0; heights.len() + 1];
        for (i, &h) in heights.iter().enumerate() {
            let at = i + 1;
            tree[at] += h;
            let up = at + (at & at.wrapping_neg());
            if up < tree.len() {
                tree[up] += tree[at];
            }
        }
        Self {
            tree,
            values: heights,
        }
    }

    pub(crate) fn len(&self) -> usize {
        self.values.len()
    }

    pub(crate) fn get(&self, row: usize) -> f32 {
        self.values[row]
    }

    /// Set row `row`'s height.
    pub(crate) fn set(&mut self, row: usize, height: f32) {
        let delta = height - self.values[row];
        if delta == 0.0 {
            return;
        }
        self.values[row] = height;
        let mut at = row + 1;
        while at < self.tree.len() {
            self.tree[at] += delta;
            at += at & at.wrapping_neg();
        }
    }

    /// Top of row `row`: the heights of rows `0..row`.
    pub(crate) fn prefix(&self, row: usize) -> f32 {
        let mut at = row.min(self.len());
        let mut sum = 0.0;
        while at > 0 {
            sum += self.tree[at];
            at &= at - 1;
        }
        sum
    }

    /// Height of every row.
    pub(crate) fn total(&self) -> f32 {
        self.prefix(self.len())
    }

    /// The row at `y`: the last row whose top is at or above it (clamped to
    /// the rows there are; 0 when there are none).
    pub(crate) fn row_at(&self, y: f32) -> usize {
        let n = self.len();
        if n == 0 {
            return 0;
        }
        let mut step = 1usize << (usize::BITS - 1 - n.leading_zeros());
        let (mut at, mut left) = (0usize, y);
        while step > 0 {
            let next = at + step;
            if next <= n && self.tree[next] <= left {
                at = next;
                left -= self.tree[next];
            }
            step >>= 1;
        }
        at.min(n - 1)
    }
}

#[cfg(test)]
mod tests {
    use super::Fenwick;

    #[test]
    fn fenwick_prefix_and_search() {
        let heights = [10.0, 20.0, 5.0, 40.0, 25.0];
        let mut f = Fenwick::from_heights(heights.to_vec());
        let tops: alloc::vec::Vec<f32> = (0..=5).map(|i| f.prefix(i)).collect();
        assert_eq!(tops, [0.0, 10.0, 30.0, 35.0, 75.0, 100.0]);
        assert_eq!(
            [f.row_at(0.0), f.row_at(9.9), f.row_at(10.0), f.row_at(34.0)],
            [0, 0, 1, 2]
        );
        assert_eq!([f.row_at(99.0), f.row_at(500.0), f.row_at(-3.0)], [4, 4, 0]);
        f.set(1, 2.0);
        assert_eq!((f.prefix(2), f.prefix(5), f.row_at(12.0)), (12.0, 82.0, 2));
        assert_eq!(Fenwick::from_heights(alloc::vec::Vec::new()).row_at(5.0), 0);
    }
}
