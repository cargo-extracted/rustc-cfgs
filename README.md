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
output stored once; it is what the crate ships. Every release's own `rustc`
is run against the crate in CI to confirm the two agree.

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

## Staying current

Nothing here is recorded by hand. A workflow records each new stable Rust
release the day after it ships, on three hosts which must agree, and
publishes a new minor version. How that works, and how to record or check a
release yourself, is in [CONTRIBUTING.md](CONTRIBUTING.md).

## License

Licensed under either of Apache License, Version 2.0 or MIT license at your
option.
