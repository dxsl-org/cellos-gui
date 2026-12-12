// SPDX-License-Identifier: MIT OR Apache-2.0
//! Settings from the XDG desktop portal (`org.freedesktop.portal.Settings`)
//! on the session bus. zbus is async only: each caller drives its calls on
//! its own thread with `zbus::block_on`.

use std::future::poll_fn;
use std::pin::pin;
use std::time::Duration;

use futures_core::Stream;
use zbus::message::Type;
use zbus::{connection, Connection, MatchRule, MessageStream, OwnedVariant, Variant};

const DESTINATION: &str = "org.freedesktop.portal.Desktop";
const PATH: &str = "/org/freedesktop/portal/desktop";
const INTERFACE: &str = "org.freedesktop.portal.Settings";
/// A portal that does not answer within this is treated as absent.
const TIMEOUT: Duration = Duration::from_millis(500);

/// The portal's own appearance settings.
pub(crate) const APPEARANCE: &str = "org.freedesktop.appearance";
/// GNOME's interface settings (text size, UI font, animations, theme).
pub(crate) const GNOME_INTERFACE: &str = "org.gnome.desktop.interface";

/// A setting: its namespace, key and value.
pub(crate) type Setting = (String, String, OwnedVariant);

async fn connect() -> Option<Connection> {
    connection::Builder::session()
        .method_timeout(TIMEOUT)
        .build()
        .await
        .ok()
}

async fn read(bus: &Connection, namespace: &str, key: &str) -> Option<OwnedVariant> {
    // `ReadOne` is portal version 2; the older `Read` wraps the value in one
    // more variant.
    let args = (namespace, key);
    for method in ["ReadOne", "Read"] {
        let call = bus.call_method(Some(DESTINATION), PATH, Some(INTERFACE), method, &args);
        if let Ok(reply) = call.await {
            return unwrap(reply.body().deserialize().ok()?);
        }
    }
    None
}

fn unwrap(value: OwnedVariant) -> Option<OwnedVariant> {
    match &*value {
        Variant::Variant(inner) => inner.try_to_owned().ok(),
        _ => Some(value),
    }
}

/// The value of `namespace` / `key`, if the portal has it. Blocks the
/// calling thread for at most a few timeouts.
pub(crate) fn read_now(namespace: &str, key: &str) -> Option<OwnedVariant> {
    zbus::block_on(async {
        let bus = connect().await?;
        read(&bus, namespace, key).await
    })
}

/// Call `report` once with the current values of `keys` (those the portal
/// has, in that order), then with each change the portal announces, until
/// the session bus goes away. Blocks the calling thread for that long.
pub(crate) fn watch(keys: &[(&str, &str)], mut report: impl FnMut(&[Setting])) {
    zbus::block_on(async {
        let Some(bus) = connect().await else {
            return;
        };
        // Subscribe before reading, so no change falls in between.
        let rule = MatchRule::builder()
            .msg_type(Type::Signal)
            .sender(DESTINATION)
            .path(PATH)
            .interface(INTERFACE)
            .member("SettingChanged")
            .build();
        let Ok(rule) = rule else {
            return;
        };
        let Ok(changes) = MessageStream::for_match_rule(rule, &bus, None).await else {
            return;
        };
        let mut current = Vec::with_capacity(keys.len());
        for &(namespace, key) in keys {
            if let Some(value) = read(&bus, namespace, key).await {
                current.push((namespace.to_owned(), key.to_owned(), value));
            }
        }
        report(&current);
        let mut changes = pin!(changes);
        while let Some(message) = poll_fn(|cx| changes.as_mut().poll_next(cx)).await {
            let Ok(message) = message else {
                continue;
            };
            let body = message.body();
            if let Ok((namespace, key, value)) =
                body.deserialize::<(String, String, OwnedVariant)>()
            {
                if let Some(value) = unwrap(value) {
                    report(&[(namespace, key, value)]);
                }
            }
        }
    });
}
