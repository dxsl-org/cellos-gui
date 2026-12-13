// SPDX-License-Identifier: MIT OR Apache-2.0
//! `Value<T>` — what a widget property accepts: a constant, a `Signal<T>`
//! shared with the app, or a `Computed<T>` derived from another signal.

extern crate alloc;
use alloc::{string::String, vec::Vec};
use core::ops::Deref;

use crate::canvas::{Bitmap, Color, Paint};
use crate::signal::{Computed, Link, Signal};
use crate::widgets::text::TextSpan;
use alloc::rc::Rc;

/// A widget property. It reads like the `Signal<T>` it wraps (`get`, `set`,
/// `subscribe`, `clone`), so widget code does not care where the value came
/// from. A constant becomes a signal nobody else holds, so it never changes
/// unless the widget itself writes it (a checkbox toggling its own state).
pub struct Value<T: 'static> {
    signal: Signal<T>,
    /// Keeps a `Computed` tracking its source for as long as the widget lives.
    _source: Option<Rc<Link>>,
}

impl<T: 'static> Value<T> {
    /// A value that never changes on its own.
    pub fn constant(value: T) -> Self {
        Self {
            signal: Signal::new(value),
            _source: None,
        }
    }

    /// The signal and the computation keeping it updated, if any.
    pub(crate) fn into_parts(self) -> (Signal<T>, Option<Rc<Link>>) {
        (self.signal, self._source)
    }
}

impl<T: 'static> Deref for Value<T> {
    type Target = Signal<T>;

    fn deref(&self) -> &Signal<T> {
        &self.signal
    }
}

impl<T: 'static> From<Signal<T>> for Value<T> {
    fn from(signal: Signal<T>) -> Self {
        Self {
            signal,
            _source: None,
        }
    }
}

impl<T: 'static> From<&Signal<T>> for Value<T> {
    fn from(signal: &Signal<T>) -> Self {
        signal.clone().into()
    }
}

impl<T: 'static> From<Computed<T>> for Value<T> {
    fn from(computed: Computed<T>) -> Self {
        let (signal, source) = computed.into_parts();
        Self {
            signal,
            _source: Some(source),
        }
    }
}

/// Constants of the property types widgets take.
macro_rules! constant_from {
    ($($from:ty => $to:ty),* $(,)?) => {$(
        impl From<$from> for Value<$to> {
            fn from(value: $from) -> Self {
                Self::constant(value.into())
            }
        }
    )*};
}

constant_from! {
    &str => String,
    String => String,
    f32 => f32,
    i32 => i32,
    bool => bool,
    Vec<String> => Vec<String>,
    Vec<TextSpan> => Vec<TextSpan>,
    Paint => Paint,
    Color => Paint,
    Color => Color,
    Bitmap => Option<Bitmap>,
    Option<Bitmap> => Option<Bitmap>,
    crate::math::Affine => crate::math::Affine,
}

#[cfg(test)]
mod tests {
    use super::Value;
    use crate::signal::Signal;
    use alloc::string::String;

    #[test]
    fn computed_values_keep_tracking_their_source() {
        let count = Signal::new(1);
        let text: Value<String> = count.map(|n| alloc::format!("{n}")).into();
        count.set(2);
        assert_eq!(&*text.get(), "2");
    }

    #[test]
    fn shared_signals_stay_shared_and_constants_stay_put() {
        let shared = Signal::new(0.5f32);
        let value: Value<f32> = (&shared).into();
        shared.set(0.75);
        assert_eq!(*value.get(), 0.75);

        let constant: Value<String> = "Hi".into();
        assert_eq!(&*constant.get(), "Hi");
    }
}
