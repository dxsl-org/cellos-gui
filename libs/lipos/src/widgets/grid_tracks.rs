// SPDX-License-Identifier: MIT OR Apache-2.0
//! Track sizing for [`Grid`](super::Grid): pure, so it is tested without
//! nodes.

extern crate alloc;
use alloc::{vec, vec::Vec};

/// One cell's place and wanted size along one axis: its first track, how
/// many tracks it spans, and the size it wants.
#[derive(Copy, Clone, Debug, PartialEq)]
pub(crate) struct Span {
    pub start: usize,
    pub len: usize,
    pub want: f32,
}

/// The sizes of `count` tracks separated by `gap`: each track is as big as
/// its biggest one-track cell; a cell spanning several tracks that do not
/// add up to its size grows them evenly; then `extra` room (if positive) goes
/// to track `stretch`, if any.
pub(crate) fn sizes(
    count: usize,
    gap: f32,
    cells: &[Span],
    stretch: Option<usize>,
    room: f32,
) -> Vec<f32> {
    let mut tracks = vec![0.0_f32; count];
    for c in cells.iter().filter(|c| c.len == 1 && c.start < count) {
        tracks[c.start] = tracks[c.start].max(c.want.max(0.0));
    }
    let mut spanning: Vec<&Span> = cells
        .iter()
        .filter(|c| c.len > 1 && c.start < count)
        .collect();
    // Narrow spans first: they settle the tracks wider ones then add to.
    spanning.sort_by_key(|c| c.len);
    for c in spanning {
        let end = (c.start + c.len).min(count);
        let n = end - c.start;
        let have: f32 = tracks[c.start..end].iter().sum::<f32>() + gap * (n - 1) as f32;
        let short = c.want - have;
        if short > 0.0 {
            for t in &mut tracks[c.start..end] {
                *t += short / n as f32;
            }
        }
    }
    if let Some(s) = stretch.filter(|&s| s < count) {
        let used = total(&tracks, gap);
        if room.is_finite() && room > used {
            tracks[s] += room - used;
        }
    }
    tracks
}

/// The tracks and the gaps between them.
pub(crate) fn total(tracks: &[f32], gap: f32) -> f32 {
    tracks.iter().sum::<f32>() + gap * tracks.len().saturating_sub(1) as f32
}

/// Where each track starts, from `origin`.
pub(crate) fn starts(origin: f32, tracks: &[f32], gap: f32) -> Vec<f32> {
    let mut at = origin;
    tracks
        .iter()
        .map(|t| {
            let start = at;
            at += t + gap;
            start
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cell(start: usize, len: usize, want: f32) -> Span {
        Span { start, len, want }
    }

    #[test]
    fn a_track_is_as_big_as_its_biggest_cell() {
        let t = sizes(
            2,
            4.0,
            &[cell(0, 1, 30.0), cell(0, 1, 50.0), cell(1, 1, 20.0)],
            None,
            500.0,
        );
        assert_eq!(t, [50.0, 20.0]);
        assert_eq!(total(&t, 4.0), 74.0);
        assert_eq!(starts(10.0, &t, 4.0), [10.0, 64.0]);
    }

    #[test]
    fn a_spanning_cell_grows_its_tracks_evenly_only_when_they_are_short() {
        let cells = [cell(0, 1, 20.0), cell(1, 1, 20.0), cell(0, 2, 64.0)];
        assert_eq!(sizes(2, 4.0, &cells, None, 500.0), [30.0, 30.0]);
        let fits = [cell(0, 1, 40.0), cell(1, 1, 40.0), cell(0, 2, 60.0)];
        assert_eq!(sizes(2, 4.0, &fits, None, 500.0), [40.0, 40.0]);
    }

    #[test]
    fn room_left_goes_to_the_stretching_track_only() {
        let cells = [cell(0, 1, 50.0), cell(1, 1, 100.0)];
        assert_eq!(sizes(2, 10.0, &cells, Some(1), 300.0), [50.0, 240.0]);
        assert_eq!(
            sizes(2, 10.0, &cells, Some(1), 100.0),
            [50.0, 100.0],
            "no room: no shrink"
        );
        assert_eq!(
            sizes(2, 10.0, &cells, Some(1), f32::INFINITY),
            [50.0, 100.0]
        );
    }

    #[test]
    fn spans_past_the_end_and_negative_sizes_do_no_harm() {
        let cells = [cell(1, 5, 90.0), cell(0, 1, -10.0), cell(7, 1, 30.0)];
        let t = sizes(2, 0.0, &cells, Some(9), 50.0);
        assert_eq!(t, [0.0, 90.0]);
        assert!(t.iter().all(|x| *x >= 0.0));
    }
}
