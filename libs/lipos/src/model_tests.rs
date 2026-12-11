// SPDX-License-Identifier: MIT OR Apache-2.0
use super::*;
use alloc::rc::Rc;
use core::cell::RefCell;

fn recorder(model: &ModelRc<i32>) -> (Rc<RefCell<Vec<ModelEvent>>>, SubscriptionHandle) {
    let seen = Rc::new(RefCell::new(Vec::new()));
    let s = Rc::clone(&seen);
    let handle = model
        .model()
        .notify()
        .subscribe(move |e| s.borrow_mut().push(*e));
    (seen, handle)
}

#[test]
fn a_vec_model_reports_each_edit_and_keeps_its_count() {
    let model = ModelRc::from(alloc::vec![1, 2]);
    let (seen, _handle) = recorder(&model);
    let count = model.count();
    model.push(3);
    model.set(0, 10);
    model.insert(1, 5);
    model.remove(3);
    model.clear();
    assert_eq!(
        *seen.borrow(),
        [
            ModelEvent::Inserted(2, 1),
            ModelEvent::Changed(0),
            ModelEvent::Inserted(1, 1),
            ModelEvent::Removed(3, 1),
            ModelEvent::Removed(0, 3),
        ]
    );
    assert_eq!(*count.get(), 0);
    assert!(model.is_empty());
}

#[test]
fn out_of_range_edits_change_nothing() {
    let model = ModelRc::from(alloc::vec![1]);
    let (seen, _handle) = recorder(&model);
    model.set(5, 0);
    model.remove(5);
    model.insert(9, 0);
    assert!(seen.borrow().is_empty());
    assert_eq!(model.get(0), Some(1));
    assert_eq!(model.get(1), None);
}

#[test]
fn a_dropped_subscription_hears_nothing() {
    let model = ModelRc::from(alloc::vec![1]);
    let (seen, handle) = recorder(&model);
    drop(handle);
    model.push(2);
    assert!(seen.borrow().is_empty());
}

#[test]
fn length_follows_edits_and_a_replaced_model() {
    let models = Signal::new(ModelRc::from(alloc::vec![1, 2]));
    let length = ModelRc::length_of(&models);
    assert_eq!(*length.get(), 2);
    models.get().push(3);
    assert_eq!(*length.get(), 3);
    let old = models.get().clone();
    models.set(ModelRc::from(alloc::vec![7]));
    assert_eq!(*length.get(), 1);
    old.push(4);
    assert_eq!(*length.get(), 1, "the old model no longer counts");
    models.get().clear();
    assert_eq!(*length.get(), 0);
}

#[test]
fn the_revision_changes_on_every_row_edit_and_a_replaced_model() {
    let models = Signal::new(ModelRc::from(alloc::vec![1, 2]));
    let revision = ModelRc::revision_of(&models);
    let mut last = *revision.get();
    let mut changed = |what: &str| {
        let now = *revision.get();
        assert_ne!(now, last, "{what} changes the revision");
        last = now;
    };
    models.get().set(0, 5);
    changed("setting a row");
    models.get().push(3);
    changed("adding a row");
    models.get().remove(0);
    changed("removing a row");
    let old = models.get().clone();
    models.set(ModelRc::from(alloc::vec![7]));
    changed("a new model");
    old.push(4);
    assert_eq!(*revision.get(), last, "the old model no longer counts");
}

#[test]
fn a_value_derived_from_the_length_follows_after_the_length_signal_is_dropped() {
    // Generated code keeps only `length_of(..).map(..)`, inside a widget.
    let models = Signal::new(ModelRc::from(alloc::vec![1]));
    let empty = ModelRc::length_of(&models).map(|n| *n == 0);
    assert!(!*empty.get());
    models.set(ModelRc::from(alloc::vec![]));
    assert!(*empty.get(), "a replaced model reaches the derived value");
    models.get().push(5);
    assert!(!*empty.get(), "an edit reaches it too");
}
