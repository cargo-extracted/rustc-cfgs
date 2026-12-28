#!/usr/bin/env python3
"""Record `rustc --print=cfg` of a Rust release and build the crate's tables.

    tools/rustc_cfgs.py record 1.100.1        # writes data/1.100.1.json
    tools/rustc_cfgs.py fetch 1.30.0          # prints the path of that release's rustc
    tools/rustc_cfgs.py stable-releases       # prints every stable release since 1.30.0
    tools/rustc_cfgs.py table                 # writes src/data.rs from data/*.json
    tools/rustc_cfgs.py table --check         # fails when src/data.rs is stale
    tools/rustc_cfgs.py latest-stable         # prints the current stable release
    tools/rustc_cfgs.py next-version          # prints Cargo.toml's version with the minor bumped

`record` downloads the release's `rustc` component for this host from
static.rust-lang.org, checks it against the hash in the release manifest,
runs it for every target of its `--print=target-list` and writes the lines
sorted and deduplicated. A target that release's rustc errors on is listed
under "unavailable" with the error instead. Nothing host-specific is written: the file is
byte-identical whichever host records it, and CI records the newest release
on Linux, macOS and Windows to prove it. Standard library only.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import platform
import re
import shutil
import subprocess
import sys
import tarfile
import tomllib
import urllib.request
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from typing import Any

Manifest = dict[str, Any]

ROOT = Path(__file__).resolve().parent.parent
DATA = ROOT / "data"
TABLE = ROOT / "src" / "data.rs"
CACHE = ROOT / ".cache"
DIST = "https://static.rust-lang.org/dist"
USER_AGENT = "rustc-cfgs-tooling (https://github.com/cargo-extracted/rustc-cfgs)"

HOSTS = {
    ("linux", "x86_64"): "x86_64-unknown-linux-gnu",
    ("linux", "aarch64"): "aarch64-unknown-linux-gnu",
    ("darwin", "arm64"): "aarch64-apple-darwin",
    ("darwin", "x86_64"): "x86_64-apple-darwin",
    ("win32", "amd64"): "x86_64-pc-windows-msvc",
    ("win32", "arm64"): "aarch64-pc-windows-msvc",
}


def host_triple() -> str:
    """Return the Rust triple of this machine, for picking a `rustc` archive."""
    key = (sys.platform, platform.machine().lower())
    try:
        return HOSTS[key]
    except KeyError:
        raise SystemExit(f"no known Rust host for {key}; pass --host") from None


def fetch(url: str) -> bytes:
    """Download `url`, which is on static.rust-lang.org or named by a manifest there."""
    if not url.startswith("https://"):
        raise SystemExit(f"refusing to fetch {url}: not https")
    request = urllib.request.Request(url, headers={"User-Agent": USER_AGENT})  # noqa: S310 - https only
    with urllib.request.urlopen(request, timeout=300) as response:  # noqa: S310 - https only
        content: bytes = response.read()
    return content


def release_manifest(release: str) -> Manifest:
    """Return the parsed release manifest `channel-rust-<release>.toml`."""
    return tomllib.loads(fetch(f"{DIST}/channel-rust-{release}.toml").decode())


FIRST_RELEASE = "1.30.0"


def stable_releases(since: str = FIRST_RELEASE) -> list[str]:
    """Return every stable release from `since` on, oldest first.

    From static.rust-lang.org's list of manifests, which repeats a release
    whose manifest was republished.
    """
    found = set()
    for line in fetch("https://static.rust-lang.org/manifests.txt").decode().splitlines():
        match = re.search(r"/channel-rust-(\d+\.\d+\.\d+)\.toml$", line)
        if match and release_key(match.group(1)) >= release_key(since):
            found.add(match.group(1))
    return sorted(found, key=release_key)


def latest_stable() -> str:
    """Return the version of the current stable release."""
    manifest = tomllib.loads(fetch(f"{DIST}/channel-rust-stable.toml").decode())
    return str(manifest["pkg"]["rustc"]["version"]).split()[0]


def next_version() -> str:
    """Return `Cargo.toml`'s version with the minor bumped: `1.3.1` -> `1.4.0`.

    A new release's tables are additive, so recording one is a minor bump.
    """
    current = str(tomllib.loads((ROOT / "Cargo.toml").read_text())["package"]["version"])
    major, minor, _patch = current.split(".")
    return f"{major}.{int(minor) + 1}.0"


def component(manifest: Manifest, pkg: str, host: str, keep: bool) -> Path:
    """Download and unpack component `pkg` of a release for `host`.

    Returns:
        The unpacked directory.
    """
    release = str(manifest["pkg"][pkg]["version"]).split()[0]
    target = manifest["pkg"][pkg]["target"].get(host)
    if not target or not target.get("available", False):
        raise SystemExit(f"Rust {release} has no {pkg} for {host}")
    url: str = target["xz_url"]
    expected: str = target["xz_hash"]
    CACHE.mkdir(exist_ok=True)
    archive = CACHE / url.rsplit("/", 1)[1]
    unpacked = CACHE / archive.name.removesuffix(".tar.xz")
    if unpacked.exists():
        return unpacked
    if not archive.exists() or hashlib.sha256(archive.read_bytes()).hexdigest() != expected:
        print(f"downloading {url}", file=sys.stderr)
        content = fetch(url)
        digest = hashlib.sha256(content).hexdigest()
        if digest != expected:
            raise SystemExit(f"{url}: sha256 {digest}, manifest says {expected}")
        archive.write_bytes(content)
    print(f"unpacking {archive.name}", file=sys.stderr)
    # The archive is checked against the release manifest above. `filter`
    # exists from 3.11.4/3.12 on and is required from 3.14.
    with tarfile.open(archive, "r:xz") as tar:
        if hasattr(tarfile, "data_filter"):
            tar.extractall(CACHE, filter="data")
        else:
            tar.extractall(CACHE)  # noqa: S202
    if not keep:
        archive.unlink()
    return unpacked


def rustc_for(release: str, host: str, keep: bool) -> tuple[Path, Path]:
    """Download and unpack the `rustc` component of `release` for `host`.

    Returns:
        The unpacked directory and the `rustc` binary inside it.
    """
    manifest = release_manifest(release)
    unpacked = component(manifest, "rustc", host, keep)
    exe = ".exe" if "windows" in host else ""
    rustc = unpacked / "rustc" / "bin" / f"rustc{exe}"
    if not rustc.exists():
        raise SystemExit(f"{unpacked.name} has no {rustc.relative_to(unpacked)}")
    probe = probe_rustc(rustc)
    if probe.returncode != 0:
        # 1.32.0 shipped librustc_codegen_ssa in rust-std instead of rustc, so
        # the bare rustc cannot load its codegen backend. The two components
        # install into one prefix, so merging rust-std's lib tree in is what
        # an installation would have.
        print(
            f"{rustc.relative_to(CACHE)} does not run on its own; adding rust-std", file=sys.stderr
        )
        std = component(manifest, "rust-std", host, keep)
        shutil.copytree(
            std / f"rust-std-{host}" / "lib", unpacked / "rustc" / "lib", dirs_exist_ok=True
        )
        probe = probe_rustc(rustc)
        if probe.returncode != 0:
            raise SystemExit(f"rustc {release} for {host} does not run:\n{probe.stderr}")
    return unpacked, rustc


def probe_rustc(rustc: Path) -> subprocess.CompletedProcess[str]:
    """Run `rustc --print=target-list` to see whether `rustc` runs at all."""
    return subprocess.run(  # noqa: S603 - the binary is the one just unpacked and checked
        [str(rustc), "--print=target-list"], capture_output=True, text=True, check=False
    )


class RustcFailed(Exception):
    """`rustc` exited with an error; the message is its stderr."""


def run(rustc: Path, *args: str) -> str:
    """Run `rustc` with `args` and return its stdout."""
    result = subprocess.run(  # noqa: S603
        [str(rustc), *args], capture_output=True, text=True, check=False
    )
    if result.returncode != 0:
        raise RustcFailed(f"`{rustc.name} {' '.join(args)}` failed:\n{result.stderr}")
    return result.stdout


def record(release: str, host: str, out: Path, keep: bool) -> None:
    """Write `rustc --print=cfg` of every target of `release` to `out`."""
    unpacked, rustc = rustc_for(release, host, keep)
    version = run(rustc, "--version").strip()
    if release not in version.split():
        raise SystemExit(f"asked for {release}, got `{version}`")
    targets = sorted(set(run(rustc, "--print=target-list").split()))

    def cfgs(target: str) -> tuple[str, list[str] | str]:
        try:
            lines = run(rustc, "--print=cfg", f"--target={target}").splitlines()
        except RustcFailed as failure:
            # 1.76.0's aarch64-apple-watchos has a broken target spec; rustc
            # of that release cannot print its cfgs, or build for it.
            return target, str(failure).split("\n", 1)[1].strip()
        return target, sorted({line.strip() for line in lines if line.strip()})

    with ThreadPoolExecutor(max_workers=os.cpu_count() or 4) as pool:
        results = dict(sorted(pool.map(cfgs, targets)))
    table = {target: lines for target, lines in results.items() if isinstance(lines, list)}
    unavailable = {target: error for target, error in results.items() if isinstance(error, str)}
    if not table:
        raise SystemExit(
            f"rustc {release} printed cfgs for no target:\n" + "\n".join(unavailable.values())
        )
    out.parent.mkdir(parents=True, exist_ok=True)
    document = {"release": release, "rustc": version, "targets": table}
    if unavailable:
        document["unavailable"] = unavailable
    # `newline` keeps Windows from writing CRLF, which made its recording
    # differ from the other two hosts.
    out.write_text(json.dumps(document, indent=1) + "\n", encoding="utf-8", newline="\n")
    note = f", {len(unavailable)} unavailable" if unavailable else ""
    print(f"{out}: {len(table)} targets from `{version}`{note}", file=sys.stderr)
    if not keep:
        shutil.rmtree(unpacked, ignore_errors=True)


def release_key(release: str) -> tuple[int, ...]:
    """Sort key of a `major.minor.patch` release."""
    return tuple(int(part) for part in release.split("."))


def rust_str(text: str) -> str:
    """Return `text` as a Rust string literal."""
    return json.dumps(text)


def cfg_parts(line: str) -> tuple[str, str | None]:
    """Split a cfg line into name and value: `target_os="linux"` is `target_os`, `linux`."""
    name, equals, value = line.partition("=")
    if not equals:
        return name, None
    if (
        len(value) < 2
        or value[0] != '"'
        or value[-1] != '"'
        or '"' in value[1:-1]
        or "\\" in value[1:-1]
    ):
        raise SystemExit(
            f"{line!r}: a value is a plain double-quoted string; widen the parser if rustc changed"
        )
    return name, value[1:-1]


def rust_cfg(name: str, value: str | None) -> str:
    """Return the Rust expression of a cfg in the tables: `n("unix")`, `v("target_os", "linux")`."""
    if value is None:
        return f"n({rust_str(name)})"
    return f"v({rust_str(name)}, {rust_str(value)})"


def build_table() -> str:
    """Return the contents of `src/data.rs` for the files in `data/`."""
    files = sorted(DATA.glob("*.json"), key=lambda path: release_key(path.stem))
    if not files:
        raise SystemExit(f"no release recorded under {DATA}")
    sets: dict[tuple[tuple[str, str | None], ...], int] = {}
    releases: list[tuple[str, list[tuple[str, int]]]] = []
    for path in files:
        document = json.loads(path.read_text())
        if document["release"] != path.stem:
            raise SystemExit(f"{path} records {document['release']}")
        entries = []
        for target, lines in sorted(document["targets"].items()):
            if lines != sorted(set(lines)):
                raise SystemExit(f"{path}: {target} is not sorted and unique")
            # The crate orders by name then value; `None` sorts first so a
            # bare name precedes any valued cfg of the same name.
            key = tuple(
                sorted(
                    (cfg_parts(line) for line in lines),
                    key=lambda c: (c[0], c[1] is not None, c[1] or ""),
                )
            )
            entries.append((target, sets.setdefault(key, len(sets))))
        releases.append((path.stem, entries))

    lines = [
        "// Generated by `tools/rustc_cfgs.py table` from `data/*.json`. Do not edit.",
        "",
        "use crate::{n, v, Cfg};",
        "",
        "/// Every distinct `rustc --print=cfg` output, sorted by name then value.",
        "pub(crate) static SETS: &[&[Cfg]] = &[",
    ]
    for key, index in sorted(sets.items(), key=lambda item: item[1]):
        lines.append(f"    // {index}")
        lines.append("    &[" + ", ".join(rust_cfg(name, value) for name, value in key) + "],")
    lines += [
        "];",
        "",
        "/// Each release, oldest first, with the index into `SETS` of every target.",
        "pub(crate) static RELEASES: &[(&str, &[(&str, u16)])] = &[",
    ]
    for release, entries in releases:
        lines.append(f"    ({rust_str(release)}, &[")
        lines += [f"        ({rust_str(target)}, {index})," for target, index in entries]
        lines.append("    ]),")
    lines.append("];")
    if len(sets) > 0xFFFF:
        raise SystemExit("more than u16::MAX distinct sets; widen the index")
    return "\n".join(lines) + "\n"


def main(argv: list[str]) -> int:
    """Entry point."""
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    commands = parser.add_subparsers(dest="command", required=True)
    rec = commands.add_parser("record", help="record a release's cfgs into data/")
    rec.add_argument("release", help="a stable release, such as 1.100.1")
    rec.add_argument("--host", help="the Rust triple of this machine (detected)")
    rec.add_argument("--out", type=Path, help="write here instead of data/<release>.json")
    rec.add_argument("--keep", action="store_true", help="keep the download under .cache/")
    get = commands.add_parser("fetch", help="download a release's rustc and print its path")
    get.add_argument("release", help="a stable release, such as 1.30.0")
    get.add_argument("--host", help="the Rust triple of this machine (detected)")
    tab = commands.add_parser("table", help="write src/data.rs from data/*.json")
    tab.add_argument("--check", action="store_true", help="only compare with src/data.rs")
    commands.add_parser("latest-stable", help="print the current stable release")
    lst = commands.add_parser("stable-releases", help="print every stable release, oldest first")
    lst.add_argument(
        "--since", default=FIRST_RELEASE, help=f"the oldest to print (default {FIRST_RELEASE})"
    )
    commands.add_parser("next-version", help="print Cargo.toml's version with the minor bumped")
    args = parser.parse_args(argv)

    if args.command == "record":
        if not re.fullmatch(r"\d+\.\d+\.\d+", args.release):
            raise SystemExit(f"{args.release} is not a release; pass major.minor.patch")
        out = args.out or DATA / f"{args.release}.json"
        if args.out is None and not out.parent.exists():
            out.parent.mkdir(parents=True)
        if args.out and args.out.is_dir():
            out = args.out / f"{args.release}.json"
        try:
            record(args.release, args.host or host_triple(), out, args.keep)
        except RustcFailed as failure:
            raise SystemExit(str(failure)) from None
    elif args.command == "fetch":
        if not re.fullmatch(r"\d+\.\d+\.\d+", args.release):
            raise SystemExit(f"{args.release} is not a release; pass major.minor.patch")
        _unpacked, rustc = rustc_for(args.release, args.host or host_triple(), keep=True)
        print(rustc)
    elif args.command == "table":
        text = build_table()
        if args.check:
            if not TABLE.exists() or TABLE.read_text() != text:
                print(f"{TABLE.relative_to(ROOT)} is out of date; run tools/rustc_cfgs.py table")
                return 1
            print(f"{TABLE.relative_to(ROOT)} is up to date")
        else:
            TABLE.write_text(text, encoding="utf-8", newline="\n")
            print(f"wrote {TABLE.relative_to(ROOT)}")
    elif args.command == "latest-stable":
        print(latest_stable())
    elif args.command == "stable-releases":
        print("\n".join(stable_releases(args.since)))
    elif args.command == "next-version":
        print(next_version())
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
