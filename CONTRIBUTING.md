# Contributing

The data is recorded, not written: every file under `data/` is the output of
a release's own `rustc`, and `src/data.rs` is generated from those files. To
change what the crate returns for a release, re-record the release; to
change the API, edit `src/lib.rs`.

## Layout

| Path | What it is | Edit? |
|---|---|---|
| `data/<release>.json` | `rustc --print=cfg` of every target of one release, as `tools/rustc_cfgs.py record` writes it | no, record it |
| `src/data.rs` | the tables, generated from `data/` by `tools/rustc_cfgs.py table` | no, regenerate it |
| `src/lib.rs` | the API over the tables | yes |
| `tests/parity.rs` | the crate against a real `rustc`, see below | yes |
| `tools/rustc_cfgs.py` | record, fetch, list releases, build the tables, bump the version | yes |
| `tools/since-release.sh` | whether every commit since the last release is the bot's | yes |

## Recording by hand

```sh
python3 -I tools/rustc_cfgs.py record 1.100.1   # data/1.100.1.json, downloads ~85 MB
python3 -I tools/rustc_cfgs.py table            # src/data.rs
cargo test
```

`record` takes any stable release; the backfill was the same command over
every release `stable-releases` prints, which is every one since 1.30.0.
`latest-stable` prints the current one and `next-version` the crate version
a new recording gets. Standard library Python 3.11 or newer, no packages.

Two releases need care, and the tool knows about both. 1.32.0's `rustc`
tarball lacks a library that shipped in `rust-std`, so the tool merges
`rust-std` in when the bare `rustc` does not start. 1.76.0's `rustc` errors
on `aarch64-apple-watchos`, so a target the release's `rustc` cannot print
cfgs for is written under `unavailable` with the error and left out of the
tables.

A recording is a function of the release alone: the file is byte-identical
whichever host records it, and CI records the newest release on Linux, macOS
and Windows to prove it.

## Testing

`cargo test` runs the unit tests and the doctests. `tests/parity.rs` runs a
real `rustc` against the crate: every target it lists, and every cfg it
prints for each, must be what the crate returns, and a target it errors on
must be absent. It is skipped unless `RUSTC_CFGS_PARITY_RUSTC` names a
`rustc` binary of a covered release; `fetch` downloads one and prints its
path.

```sh
RUSTC_CFGS_PARITY_RUSTC=$(python3 -I tools/rustc_cfgs.py fetch 1.30.0) cargo test --test parity
```

The checks CI runs are the hooks in `.pre-commit-config.yaml`: ruff, mypy,
taplo, shellcheck, rustfmt and clippy. `pip install pre-commit && pre-commit
install` runs them before each commit; `pre-commit run --all-files` runs
them now.

## Versions

The crate version is semver and independent of the Rust releases covered.
Recording a new release adds tables and nothing else, so it is a minor bump,
which the release workflow makes. A correction to tables already covered is
a patch. The major moves only when the API does. When a person has changed
`main`, the bot's minor bump may not be the right version for that change;
see the publish gate below.

## Automation

- `release.yml` runs daily. When the current stable release has no file
  under `data/`, it records the release on Linux, macOS and Windows,
  requires the three recordings to be byte-identical, rebuilds the tables,
  bumps the minor version and opens a pull request from `release/<release>`.
  When the recordings differ it opens an issue for the release instead, or
  comments on the one already open.
  The pull request merges itself once the required checks pass when the
  repository variable `SYNC_AUTO_MERGE` is `true`.
- `ci.yml` runs on every push and pull request: the pre-commit hooks must
  pass, the tables must match `data/`, the crate must test and package, the
  newest recorded release is recorded again on each of the three hosts and
  compared with the file in `data/`, and `tests/parity.rs` runs the real
  `rustc` of 1.30.0, 1.50.0, 1.70.0 and the newest release.
- `parity.yml` runs the parity test for every covered release, weekly and on
  demand.
- `publish.yml` runs on pushes to `main`: when the version is not on
  crates.io it publishes it and tags `v<version>`, after approval in the
  `crates-io` environment and only while the repository variable
  `PUBLISH_ENABLED` is `true`.

A push publishes on its own only when every commit since the last `v*` tag
is the bot's (`tools/since-release.sh`), so a recording lands on crates.io by
itself when it follows a release or other recordings. Once a person has
changed `main`, publishing waits for a maintainer to check the version and
run the Publish workflow by hand, which publishes whatever `main` carries.
The release pull request says which case it is in.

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
| `CARGO_REGISTRY_TOKEN` | `crates-io` environment | a crates.io token with `publish-new` for the first release and `publish-update` after; leave unset to use trusted publishing |

Settings: allow squash merging and auto-merge; let Actions create pull
requests; keep issues enabled (`release.yml` reports there); a ruleset on `main` requiring a pull request and the checks
`lint`, `crate`, `reproduce (ubuntu-latest)`, `reproduce (macos-latest)`,
`reproduce (windows-latest)`, `parity (1.30.0)`, `parity (1.50.0)`,
`parity (1.70.0)` and `parity (newest)` (`release.yml` skips auto-merge on a
branch without required checks); environment `crates-io`, with required
reviewers if a person should approve each publish, without them for a
release to reach crates.io with no one involved.
