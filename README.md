# rustc-cfgs

`rustc --print=cfg` of every target of every stable Rust release since
1.30.0, recorded from the releases themselves, as a crate with no
dependencies.

```toml
[dependencies]
rustc-cfgs = "0.1"
```

```rust
let release = rustc_cfgs::release_for("rustc 1.100.1 (20ddd0171 2026-11-25)").unwrap();
let cfgs = rustc_cfgs::cfgs(release, "aarch64-apple-darwin").unwrap();
assert_eq!(cfgs.target_os(), "macos");
assert!(cfgs.target_features().any(|feature| feature == "neon"));
assert_eq!(cfgs.get("target_vendor"), Some("apple"));
```

## Why

A tool which evaluates `cfg(...)` predicates without running a compiler, a
dependency resolver deciding which `[target.'cfg(...)']` dependencies a
platform activates for example, needs the cfg values rustc would compile
with. Cargo gets them by running `rustc --print=cfg`. Without a rustc at
hand there are two choices: derive them from the triple, which misses
everything that is not a function of the triple, or record what each
release prints. The output changes between releases: 1.83 added
`target_has_atomic="128"` on 64-bit targets, 1.84 changed the default
`target_feature`s of wasm, 1.97 added `target_has_atomic_primitive_alignment`
to nearly every target, and of the 104 releases from 1.30.0 to
1.100.1, 42 changed the output of at least one target. Deriving
cannot follow that;
recording does, and the recording is mechanical, so a machine does it.

For a given release and target the output is identical on every host, which
is what makes a lookup usable in place of the compiler: a resolution
computed on macOS and one computed on Linux see the same cfgs.

## What is recorded

For each stable release from 1.30.0 on, `data/<release>.json` holds the
sorted, deduplicated lines of `rustc --print=cfg --target=<target>` for
every target of that release's `rustc --print=target-list`, recorded with
the release's own `rustc` component from static.rust-lang.org, checked
against the hash in the release manifest. A target that `rustc` errors on,
which happens once, `aarch64-apple-watchos` in 1.76.0, is listed in the file
as unavailable with the error and left out of the tables, as that release
can neither print cfgs for it nor build for it. Nothing about the recording
host is written. `src/data.rs` is generated from those files with every distinct
output stored once; it is what the crate ships.

The API is three functions: `releases()`, `targets(release)` and
`cfgs(release, target)`, which returns the `Cfgs` of that target: named
accessors for the keys rustc prints (`target_os()`, `target_features()`,
`target_vendor()`, ...), `get(name)` and `values(name)` for any key, and a
slice of `Cfg`, each a `name()` with an optional `value()` which `Display`s as
the line rustc printed. Plus `release_for(version)`, which maps what
`rustc --version` or `cargo -vV` report onto a recorded release. An exact
stable release is itself; a beta or nightly maps to the newest release below
it, which differs from the pre-release only in unstable cfgs.

## Versions

The crate version is semver and independent of the Rust releases covered.
Recording a new release adds tables and nothing else, so it is a minor bump.
A correction to tables already covered is a patch. The major moves only when
the API does. Cargo treats `0.x` minors as incompatible, so while the crate
is `0.x` each Rust release is a one-line dependency bump; from `1.0` on,
`cargo update` brings it to anyone depending on `"1"`. `releases()` says what
a given version covers; `0.1.0` covers 1.30.0 through 1.100.1.

## Automation

Nothing here is recorded by hand.

- `release.yml` runs daily. When the current stable release has no file
  under `data/`, it records the release on Linux, macOS and Windows,
  requires the three recordings to be byte-identical, rebuilds the tables,
  bumps the minor version and opens a pull request from `release/<release>`. The
  pull request merges itself once the required checks pass when the
  repository variable `SYNC_AUTO_MERGE` is `true`.
- `ci.yml` runs on every push and pull request: the hooks in
  `.pre-commit-config.yaml` (ruff, mypy, taplo, shellcheck, rustfmt, clippy)
  must pass, the tables must match `data/`, the crate must test and package,
  the newest
  recorded release is recorded again on each of the three hosts and
  compared with the file in `data/`, and `tests/parity.rs` runs the real
  `rustc` of 1.30.0, 1.50.0, 1.70.0 and the newest release and checks that
  every target it lists and every cfg it prints is what the crate returns.
- `parity.yml` runs that check for every covered release, weekly and on
  demand.
- `publish.yml` runs on pushes to `main`: when the version is not on
  crates.io it publishes it and tags `v<version>`, after approval in the
  `crates-io` environment and only while the repository variable
  `PUBLISH_ENABLED` is `true`. A push publishes on its own only when every
  commit since the last release is the bot's, so a recording lands on
  crates.io by itself when it follows a release or other recordings. Once a
  person has changed `main`, the bot's minor bump may not be the right
  version for that change, so the release pull request says so and
  publishing waits for a maintainer to check the version and run the
  Publish workflow by hand, which publishes whatever `main` carries.

Pull requests opened with `GITHUB_TOKEN` get no CI, so the bot needs a real
identity. The names are the ones cargo-extracted uses, so the organization's
secrets serve both repositories.

| Variable | Effect |
|---|---|
| `SYNC_APP_ID` | the GitHub App's id |
| `SYNC_AUTO_MERGE` | `true` lets release pull requests merge themselves once required checks pass |
| `PUBLISH_ENABLED` | `true` allows the publish job to run |

| Secret | Where | What |
|---|---|---|
| `SYNC_APP_PRIVATE_KEY` | repository or organization | the app's key; the app needs Contents and Pull requests read/write and is installed on the repository |
| `SYNC_TOKEN` | repository or organization | alternative: a fine-grained PAT with the same permissions, used when `SYNC_APP_ID` is unset |
| `CARGO_REGISTRY_TOKEN` | `crates-io` environment | a crates.io token; leave unset to use trusted publishing |

Settings: allow squash merging and auto-merge; let Actions create pull
requests; a ruleset on `main` requiring a pull request and the checks
`lint`, `crate`, `reproduce (ubuntu-latest)`, `reproduce (macos-latest)`,
`reproduce (windows-latest)`, `parity (1.30.0)`, `parity (1.50.0)`,
`parity (1.70.0)` and `parity (newest)` (`release.yml` skips auto-merge on a branch
without required checks); environment `crates-io`, with required reviewers
if a person should approve each publish, without them for a release to
reach crates.io with no one involved.

## Recording by hand

```sh
python3 -I tools/rustc_cfgs.py record 1.100.1   # data/1.100.1.json, downloads ~85 MB
python3 -I tools/rustc_cfgs.py table            # src/data.rs
cargo test
RUSTC_CFGS_PARITY_RUSTC=$(python3 -I tools/rustc_cfgs.py fetch 1.30.0) cargo test --test parity
```

`record` takes any stable release; the backfill was the same command over
every release `stable-releases` prints, which is every one since 1.30.0.
`fetch` downloads a release's `rustc` and prints its path, for the parity
test. Standard library Python 3.11 or newer, no packages. `pip install
pre-commit && pre-commit install` runs the same checks as CI before each
commit.

## License

Licensed under either of Apache License, Version 2.0 or MIT license at your
option.
