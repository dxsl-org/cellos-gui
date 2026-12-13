## Short answer

Use a **bounded channel** with `try_send`, and drop or coalesce events when it is full.
That keeps memory flat even when the producer runs at *1 000 events per second*.

### Why it works

1. The producer never blocks the UI thread.
2. The UI drains at most `N` items per frame:
   - the rest stay queued,
   - so frame time stays bounded.
3. A *latest-value* slot fits telemetry, where only the newest sample matters.

Here is a minimal version:

```rust
use std::sync::mpsc::{sync_channel, TrySendError};

fn main() {
    let (tx, rx) = sync_channel::<u32>(64);
    for i in 0..1_000 {
        match tx.try_send(i) {
            Ok(()) => {}
            Err(TrySendError::Full(_)) => { /* coalesce */ }
            Err(TrySendError::Disconnected(_)) => break,
        }
    }
    drop(tx);
    println!("{}", rx.iter().count());
}
```

| Strategy | Memory | Latency | Loses data |
|:---------|:------:|--------:|------------|
| Unbounded | grows | low | no |
| Bounded + block | flat | **high** | no |
| Bounded + drop | flat | low | yes |
| Latest slot | O(1) | lowest | ~~old~~ stale values |

> **Note:** if every event matters, prefer bounded + block on a worker thread,
> never on the UI thread.

See the [tokio docs](https://docs.rs/tokio/latest/tokio/sync/mpsc/index.html) or
https://doc.rust-lang.org/std/sync/mpsc/ for details.

---

Want me to wire this into your `App::channel` call site?
