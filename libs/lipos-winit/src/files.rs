// SPDX-License-Identifier: MIT OR Apache-2.0
//! File drag and drop: winit reports one event per file; Lipos gets one
//! event per drag step, with every path.

use std::path::Path;

use lipos::event::Event;
use lipos::layout::Point;

/// What winit reported since the last flush, in order.
enum Step {
    Hover(Vec<String>),
    Drop(Vec<String>),
    Cancel,
}

/// File drag events waiting for the end of the event-loop turn.
#[derive(Default)]
pub(crate) struct FileBatch {
    steps: Vec<Step>,
}

fn text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

impl FileBatch {
    pub(crate) fn hovered(&mut self, path: &Path) {
        match self.steps.last_mut() {
            Some(Step::Hover(paths)) => paths.push(text(path)),
            _ => self.steps.push(Step::Hover(vec![text(path)])),
        }
    }

    pub(crate) fn dropped(&mut self, path: &Path) {
        match self.steps.last_mut() {
            Some(Step::Drop(paths)) => paths.push(text(path)),
            _ => self.steps.push(Step::Drop(vec![text(path)])),
        }
    }

    pub(crate) fn cancelled(&mut self) {
        self.steps.push(Step::Cancel);
    }

    /// The events for what was reported, in order: consecutive files of one
    /// step make one event. `at`: where the pointer is, if known (winit does
    /// not report where a drag is, and the pointer was outside the window
    /// when the drag started elsewhere).
    pub(crate) fn take(&mut self, at: Option<Point>) -> Vec<Event> {
        self.steps
            .drain(..)
            .map(|step| match step {
                Step::Hover(paths) => Event::FileHover { pos: at, paths },
                Step::Drop(paths) => Event::FileDrop { pos: at, paths },
                Step::Cancel => Event::FileHoverCancel,
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::FileBatch;
    use lipos::event::Event;
    use std::path::Path;

    #[test]
    fn dropped_files_batched_into_one_event() {
        let mut batch = FileBatch::default();
        batch.hovered(Path::new("/tmp/a.png"));
        batch.hovered(Path::new("/tmp/b.txt"));
        batch.dropped(Path::new("/tmp/a.png"));
        batch.dropped(Path::new("/tmp/b.txt"));
        let events = batch.take(None);
        assert_eq!(events.len(), 2);
        assert!(matches!(&events[1], Event::FileDrop { pos: None, paths } if paths.len() == 2));
        assert!(batch.take(None).is_empty(), "taken once");
    }

    #[test]
    fn a_drop_then_the_next_hover_keep_their_order() {
        let mut batch = FileBatch::default();
        batch.dropped(Path::new("/tmp/a"));
        batch.hovered(Path::new("/tmp/b"));
        batch.cancelled();
        let events = batch.take(None);
        assert!(matches!(
            events[..],
            [
                Event::FileDrop { .. },
                Event::FileHover { .. },
                Event::FileHoverCancel
            ]
        ));
    }
}
