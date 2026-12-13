I found three problems in the build log.

**1. Missing feature flag**

The crate is built without `std`, but `App::channel` needs it:

    error[E0599]: no method named `channel` found for struct `App`

Add the feature in `Cargo.toml`:

```toml
[dependencies]
lipos = { version = "0.3", features = ["std"] }
```

**2. Lifetime of the handle**

Keep the `SubscriptionHandle` alive — dropping it unsubscribes:

* store it in a struct field, *or*
* call `signal.keep(handle)`.

**3. Flaky test**

`frames_match_golden` fails on CI only. Likely causes, most likely first:

1) system fonts on the runner differ from the bundled ones;
2) the DPI scale is 1.25 instead of 1.0;
3) a race in the image decoder.

<details>
<summary>Full log (trimmed)</summary>

thread 'frames_match_golden' panicked at examples/tests/apps.rs:42:5

</details>

Setext titles still work:

Summary
=======

Everything else looks fine. Escaped markup stays literal: \*not bold\*, 1\. not a list, and a
hard break here\
continues on the next line. Entities: &copy; 2026 &mdash; &#x1F600;.

Image for reference: ![build graph](https://example.com/graph.png "graph").
