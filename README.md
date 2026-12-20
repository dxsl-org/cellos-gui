# Cellos GUI

The graphical stack of [Cellos](https://github.com/dxsl-org/cellos): the
compositor, the Lipos toolkit, and every graphical app and demo. The Cellos core
(kernel, HAL, terminal SDK and CLI cells) lives in its own repository and
includes this one as a git submodule at `gui/`.

## Getting the source

This workspace builds only inside a core checkout: its crates use the core
through path dependencies on `../libs/*`, and the core's toolchain pin, cargo
config, image scripts and admission gates apply to it.

```sh
git clone --recurse-submodules git@github.com:dxsl-org/cellos.git
cd cellos/gui            # this repository
```

In an existing core clone: `git submodule update --init --recursive`.
Without the submodule the core is a CLI-only tree; its image scripts and gates
skip the graphical cells.

`--recursive` also fetches doomgeneric (a submodule of this repository, at
`cells/demos/doom/src/c/doomgeneric`), which only the doom demo needs.

## Layout

```text
libs/            lipos, lipos-raster, lipos-text, lipos-fonts, lipos-cellos, lipos-winit (desktop,
                 own std workspace), lipos-macros, dom-arena,
                 ocel-pdf-proto, ocel-service-proto
cells/services/  compositor, activator, ocel-js, ocel-quickjs, ocel-pdf
cells/apps/      desktop, terminal, files, ocel, chrome, fb-console, robot-dashboard
cells/demos/     doom, tetris, tetris-c, tetris-lua, viui-demo
cells/tests/     window-policy-probe
tools/           lipos-compiler, lipos-build (standalone host workspaces, excluded
                 from Cargo.toml)
scripts/         GUI image/test helpers (qemu-phase04-gui-test.sh,
                 qemu-tetris-c-port.sh, package-ocel-profile.py)
run-desktop.sh   x86_64 QEMU desktop launcher (and --rebuild fixture builder)
run-gui.ps1      riscv64 QEMU graphical launcher
```

## Dependency rule

Edges point one way only: GUI → core.

- GUI crates use core crates through path dependencies on `../libs/*`: `ostd`
  with its `display` feature, `abi`, `wire`, `display-proto`,
  `text-engine`, `terminal` (the terminal SDK), `vitui` and the others.
  `tetris-lua` also compiles the core's Lua sources
  (`cells/runtimes/lua`), and the C demos use the core's `tools/` wrappers.
- No core package may depend on anything here, and the core workspace excludes
  `gui`. The core's `scripts/check-gui-boundary.py` enforces both rules.
- The kernel learns GUI cell names only through its `gui-apps` feature
  (core ADR-0038). `--no-default-features` builds a CLI-only kernel.

## Building

Run cargo from the core root and pass the shared target directory, so
artifacts land where the image scripts expect them
(`target/<triple>/release/<bin>`):

```sh
cargo build --release --manifest-path gui/Cargo.toml --target-dir target \
    -p desktop --target riscv64gc-unknown-none-elf -Z build-std=core,alloc
```

The core image builders (`scripts/gen-disk-ci.sh`, `gen_disk.ps1`,
`scripts/assemble-x86-image.py`, `scripts/build-aarch64-cells.ps1`) build the
GUI cells this way, as a second cargo run after the core cells. Desktop QEMU
launchers and GUI-only proof helpers live in this repository
(`gui/run-desktop.sh`, `gui/run-gui.ps1`, `gui/scripts/qemu-phase04-gui-test.sh`,
`gui/scripts/qemu-tetris-c-port.sh`, `gui/scripts/package-ocel-profile.py`) and
resolve the parent core checkout automatically.

Lint and test the workspace as CI does (from the core root):

```sh
cargo fmt --all --check --manifest-path gui/Cargo.toml
cargo clippy --manifest-path gui/Cargo.toml --target-dir target --workspace \
    --exclude doom --exclude tetris-c --exclude tetris-lua \
    --target riscv64gc-unknown-none-elf -Z build-std=core,alloc -- -D warnings
cargo test --manifest-path gui/Cargo.toml --target-dir target \
    -p lipos -p service-compositor -p service-activator --target x86_64-unknown-linux-gnu
```

`Cargo.lock` is tracked. Cells under `cells/` are subject to the core's F1
admission gate (`scripts/cellos-sign --check`) and Tier-1 closure
(`scripts/gen-tier1-closure.py` reads both workspaces). The reviewed
`unsafe` allowlist and the closure file live in the core
(`scripts/unsafe-allowlist.toml`, `scripts/tier1-closure.generated.toml`): a
change here that adds `unsafe`, a dependency or a cell needs the matching
core change, landed together with the submodule bump.

## Working on both repositories

1. Commit and push the change here.
2. In the core: `git -C gui fetch && git -C gui checkout <commit>`, then
   `git add gui` and commit the submodule bump together with any core change
   it needs (allowlist, closure, scripts).

CI here checks this repository out as `gui/` inside the core's `main`
(`.github/workflows/ci.yml`).

## Licences

The default licence is `Apache-2.0 OR MIT`. Lipos is MIT. Two copyleft leaves
live here: `cells/demos/doom` (GPL-2.0) and `cells/services/ocel-pdf` (AGPL,
vendored MuPDF). Under ADR-0030 nothing may depend on them, and the core's
`scripts/check-copyleft-leaves.sh` checks this. See `LICENSE` and `NOTICE`.
