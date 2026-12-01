//! Parity with a real `rustc`: every target it lists, and every cfg it prints
//! for each, must be what the crate returns for that release, and nothing
//! else. A target rustc itself errors on (1.76.0's `aarch64-apple-watchos`)
//! must be absent from the crate.
//!
//! Skipped unless `RUSTC_CFGS_PARITY_RUSTC` names a `rustc` binary of a
//! covered stable release; `tools/rustc_cfgs.py fetch <release>` prints one.
//!
//! ```sh
//! RUSTC_CFGS_PARITY_RUSTC=$(python3 -I tools/rustc_cfgs.py fetch 1.30.0) cargo test --test parity
//! ```

use std::collections::BTreeSet;
use std::ffi::OsString;
use std::process::Command;

fn try_run(rustc: &OsString, args: &[&str]) -> Result<String, String> {
    let output = Command::new(rustc)
        .args(args)
        .output()
        .unwrap_or_else(|e| panic!("running {rustc:?}: {e}"));
    if output.status.success() {
        Ok(String::from_utf8(output.stdout).expect("rustc prints UTF-8"))
    } else {
        Err(String::from_utf8_lossy(&output.stderr).into_owned())
    }
}

fn run(rustc: &OsString, args: &[&str]) -> String {
    try_run(rustc, args)
        .unwrap_or_else(|stderr| panic!("`rustc {}` failed:\n{stderr}", args.join(" ")))
}

#[test]
fn matches_rustc() {
    let Some(rustc) = std::env::var_os("RUSTC_CFGS_PARITY_RUSTC") else {
        eprintln!("RUSTC_CFGS_PARITY_RUSTC is unset; nothing to compare with");
        return;
    };
    let version = run(&rustc, &["--version"]);
    let version = version.trim();
    let release = rustc_cfgs::release_for(version)
        .unwrap_or_else(|| panic!("`{version}` is older than anything covered"));
    assert!(
        version.split_whitespace().any(|word| word == release),
        "`{version}` is not a covered release; the nearest is {release}"
    );

    let list = run(&rustc, &["--print=target-list"]);
    let mut actual = BTreeSet::new();
    let mut printed_by_target = Vec::new();
    for target in list.split_whitespace() {
        match try_run(&rustc, &["--print=cfg", &format!("--target={target}")]) {
            Ok(output) => {
                printed_by_target.push((target.to_owned(), output));
                actual.insert(target.to_owned());
            }
            Err(stderr) => {
                eprintln!(
                    "{release}: rustc cannot print cfgs for {target}, so the crate must lack it: {}",
                    stderr.trim()
                );
                assert!(
                    rustc_cfgs::cfgs(release, target).is_none(),
                    "{release} has {target}, which its rustc errors on"
                );
            }
        }
    }
    let expected: BTreeSet<String> = rustc_cfgs::targets(release)
        .unwrap()
        .map(str::to_owned)
        .collect();
    assert_eq!(expected, actual, "targets of {release}");

    let mut failures = Vec::new();
    for (target, output) in &printed_by_target {
        let printed: BTreeSet<String> = output
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .map(str::to_owned)
            .collect();
        let recorded: BTreeSet<String> = rustc_cfgs::cfgs(release, target)
            .unwrap()
            .iter()
            .map(ToString::to_string)
            .collect();
        if printed != recorded {
            let missing: Vec<_> = printed.difference(&recorded).collect();
            let extra: Vec<_> = recorded.difference(&printed).collect();
            failures.push(format!(
                "{target}: rustc prints {missing:?} which the crate lacks; the crate has {extra:?} which rustc does not print"
            ));
        }
    }
    assert!(
        failures.is_empty(),
        "{release}: {} of {} targets differ:\n{}",
        failures.len(),
        actual.len(),
        failures.join("\n")
    );
    eprintln!("{release}: {} targets match `{version}`", actual.len());
}
