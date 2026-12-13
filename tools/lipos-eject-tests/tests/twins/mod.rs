// SPDX-License-Identifier: MIT OR Apache-2.0
//! Every `.lipos` fixture has a hand-written Rust twin built from the public
//! widget API. Both are run side by side through the same input; they must
//! draw the same pixels and hold the same state after each step.

mod components_twin;
mod controls_twin;
mod data_twin;
mod input_twin;
mod layout_twin;
mod media_twin;
mod menus_twin;
mod motion_twin;
mod pickers_twin;
mod pointer_twin;
mod project_twin;
mod tabs_twin;
mod todo_twin;
mod typography_twin;
mod visuals_twin;
mod widgets_twin;

use lipos::prelude::widget::*;
use lipos::testing::Harness;

use super::{components, counter, project, widgets};

/// One input step, delivered to both trees.
enum Step {
    Click(f32, f32),
    Type(&'static str),
    Press(KeyCode),
    /// Time passing, in milliseconds.
    Advance(u32),
    /// The pointer moving to a point.
    Move(f32, f32),
    /// A right (secondary) click.
    RightClick(f32, f32),
    /// The wheel turned at a point, in lines (positive scrolls up).
    Wheel(f32, f32, f32),
    /// A left-button drag from one point to another.
    Drag((f32, f32), (f32, f32)),
}

/// Clicks a grid over the window, row by row, then types into whatever took
/// focus.
fn sweep(width: f32, height: f32) -> Vec<Step> {
    let mut steps = Vec::new();
    let mut y = 4.0;
    while y < height {
        let mut x = 20.0;
        while x < width {
            steps.push(Step::Click(x, y));
            x += 50.0;
        }
        y += 9.0;
    }
    steps.push(Step::Type("ok"));
    steps.push(Step::Press(KeyCode::Enter));
    steps
}

/// Runs `ejected` and `twin` through `steps`, comparing frames and the state
/// `ejected_state`/`twin_state` read after the build and after every step.
fn assert_twins<S: PartialEq + core::fmt::Debug>(
    size: (u32, u32),
    (ejected, ejected_state): (Box<dyn Node>, impl Fn() -> S),
    (twin, twin_state): (Box<dyn Node>, impl Fn() -> S),
    steps: &[Step],
) {
    let mut a = Harness::new(ejected, size);
    let mut b = Harness::new(twin, size);
    let check = |a: &mut Harness, b: &mut Harness, when: &str| {
        assert_eq!(ejected_state(), twin_state(), "state {when}");
        assert!(a.frame() == b.frame(), "frames differ {when}");
    };
    check(&mut a, &mut b, "after the build");
    for (i, step) in steps.iter().enumerate() {
        for ui in [&mut a, &mut b] {
            match *step {
                Step::Click(x, y) => ui.click(x, y),
                Step::Type(text) => ui.type_text(text),
                Step::Press(key) => ui.press(key),
                Step::Advance(ms) => ui.advance(ms),
                Step::Move(x, y) => ui.send(&[Event::MouseMove {
                    pos: Point::new(x, y),
                }]),
                Step::Drag((x0, y0), (x1, y1)) => {
                    let button = MouseButton::Left;
                    ui.send(&[
                        Event::MousePress {
                            pos: Point::new(x0, y0),
                            button,
                        },
                        Event::MouseMove {
                            pos: Point::new(x1, y1),
                        },
                        Event::MouseRelease {
                            pos: Point::new(x1, y1),
                            button,
                        },
                    ]);
                }
                Step::Wheel(x, y, delta_y) => ui.send(&[Event::Scroll {
                    pos: Point::new(x, y),
                    delta_x: 0.0,
                    delta_y,
                    unit: lipos::event::ScrollUnit::Lines,
                }]),
                Step::RightClick(x, y) => {
                    let (pos, button) = (Point::new(x, y), MouseButton::Right);
                    ui.send(&[
                        Event::MousePress { pos, button },
                        Event::MouseRelease { pos, button },
                    ]);
                }
            }
        }
        check(&mut a, &mut b, &format!("after step {i}"));
    }
}

fn counter_twin() -> (impl IntoNode, Signal<i32>) {
    let count = Signal::new(0);
    let c = count.clone();
    let root = lipos::column![
        Text::new(count.map(|n| format!("Count: {n}"))).color(Color::rgb(255, 255, 255)),
        Button::new("Increment").on_clicked(move || c.update(|n| *n += 1)),
    ]
    .padding(16.0)
    .gap(8.0);
    (root, count)
}

#[test]
fn counter_matches_its_rust_twin() {
    let ejected = counter::Counter::new();
    let ejected_count = ejected.count.clone();
    let (twin, twin_count) = counter_twin();
    assert_twins(
        (160, 120),
        (ejected.into_node(), || *ejected_count.get()),
        (twin.into_node(), || *twin_count.get()),
        &sweep(160.0, 120.0),
    );
    // Clicks on the button changed the count, so the sweep reached it.
    assert!(*twin_count.get() > 0);
}

#[test]
fn widgets_match_their_rust_twin() {
    let ejected = widgets::Widgets::new();
    let e = (
        ejected.level.clone(),
        ejected.enabled.clone(),
        ejected.name.clone(),
        ejected.taps.clone(),
        ejected.size.clone(),
    );
    let (twin, t) = widgets_twin::build();
    let state = |(level, enabled, name, taps, size): &widgets_twin::State| {
        (
            *level.get(),
            *enabled.get(),
            name.get().clone(),
            *taps.get(),
            size.get().clone(),
        )
    };
    assert_twins(
        (320, 960),
        (ejected.into_node(), || state(&e)),
        (twin.into_node(), || state(&t)),
        &sweep(320.0, 960.0),
    );
    // The sweep reached the widgets: some state moved off its defaults.
    assert_ne!(
        state(&t),
        (0.5, true, String::from("Lipos"), 0, String::from("Medium"))
    );
}

/// Where the `Search` at the top of `components.lipos` has its input and its
/// *Go* button (the input is 120 px wide).
const INPUT: (f32, f32) = (8.0, 8.0);
const GO: (f32, f32) = (132.0, 8.0);

#[test]
fn components_match_their_rust_twin() {
    let ejected = components::App::new();
    let e = (ejected.searches.clone(), ejected.level.clone());
    let (twin, (searches, level, _)) = components_twin::app();
    let t = (searches, level);
    let state = |(searches, level): &(Signal<i32>, Signal<f32>)| (*searches.get(), *level.get());
    let mut steps = vec![
        Step::Click(INPUT.0, INPUT.1),
        Step::Type("lipos"),
        Step::Click(GO.0, GO.1),
    ];
    steps.extend(sweep(320.0, 640.0));
    assert_twins(
        (320, 640),
        (ejected.into_node(), || state(&e)),
        (twin.into_node(), || state(&t)),
        &steps,
    );
}

#[test]
fn a_search_reports_through_its_callback() {
    let app = components::App::new();
    let searches = app.searches.clone();
    let mut ui = Harness::new(app, (320, 640));
    ui.click(INPUT.0, INPUT.1);
    ui.type_text("lipos");
    ui.click(GO.0, GO.1);
    assert_eq!(*searches.get(), 1, "the callback ran once");
    let (twin, (twin_searches, _, status)) = components_twin::app();
    let mut expected = Harness::new(twin, (320, 640));
    expected.click(INPUT.0, INPUT.1);
    expected.type_text("lipos");
    expected.click(GO.0, GO.1);
    assert_eq!(*twin_searches.get(), 1);
    assert_eq!(*status.get(), "found");
    assert!(
        ui.frame() == expected.frame(),
        "both show `1 searches, last: found`"
    );
}

#[test]
fn a_two_file_project_matches_its_rust_twin() {
    let ejected = project::App::new();
    let e = (ejected.chosen.clone(), ejected.at.clone());
    let (twin, t) = project_twin::app();
    let state = |(chosen, at): &(Signal<project::Contact>, Signal<project::Point>)| {
        (chosen.value(), at.value().x)
    };
    assert_twins(
        (320, 480),
        (ejected.into_node(), || state(&e)),
        (twin.into_node(), || state(&t)),
        &sweep(320.0, 480.0),
    );
    // The sweep picked Ann, then marked her away.
    let expected = project::Contact {
        name: String::from("Ann"),
        status: project::Status::Away,
    };
    assert_eq!(t.0.value(), expected);
}
