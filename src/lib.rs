//! `rustc --print=cfg` of every target of every stable Rust release since
//! 1.30.0, as the releases print it.
//!
//! Tools which evaluate `cfg(...)` predicates without running a compiler,
//! such as a dependency resolver deciding which `[target.'cfg(...)']`
//! dependencies a platform activates, need the cfg values rustc would
//! compile with. Those values change between releases: 1.83 added
//! `target_has_atomic="128"` on 64-bit targets, 1.84 changed the default
//! `target_feature`s of wasm and 1.97 added
//! `target_has_atomic_primitive_alignment` to nearly every target; of the
//! 104 releases from 1.30.0 to 1.100.1, 42 changed the
//! output of some target. The tables here are recorded from each release's
//! own `rustc`, for every target of its `--print=target-list`, so a lookup is
//! what that release prints and nothing has to be derived or kept in step by
//! hand.
//!
//! ```
//! let cfgs = rustc_cfgs::cfgs("1.100.1", "x86_64-unknown-linux-gnu").unwrap();
//! assert_eq!(cfgs.target_os(), "linux");
//! assert_eq!(cfgs.target_vendor(), Some("unknown"));
//! assert!(cfgs.target_features().any(|feature| feature == "sse2"));
//! assert!(cfgs.has("unix"));
//! // The same, by name, for a predicate read at runtime.
//! assert_eq!(cfgs.get("target_os"), Some("linux"));
//! assert!(cfgs.values("target_has_atomic").any(|width| width == "64"));
//! ```
//!
//! [`Cfgs`] is the set for one target of one release, sorted by name then
//! value, with no duplicates, and dereferences to a slice of [`Cfg`], one per
//! line. The named accessors cover the keys every stable release has printed;
//! a key a release did not print yet (`target_vendor` before 1.33, `panic`
//! and `target_has_atomic` before 1.60, `target_abi` before 1.78) is `None`
//! or empty there, as it is for a target without it. Formatted with
//! [`Display`](core::fmt::Display) a [`Cfg`] is the line rustc printed and a
//! [`Cfgs`] is the whole output of `rustc --print=cfg --target=<target>` of
//! that release, which is a function of the release alone and identical on
//! every host.

#![forbid(unsafe_code)]

use core::fmt;

#[rustfmt::skip]
mod data;

/// One entry of `rustc --print=cfg`: a bare name such as `unix`, or a name
/// with a value such as `target_os="linux"`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Cfg {
    name: &'static str,
    value: Option<&'static str>,
}

impl Cfg {
    /// A cfg with `name` and, when it has one, `value`, for looking up or
    /// comparing: `Cfg::new("target_os", Some("linux"))`, `Cfg::new("unix", None)`.
    pub const fn new(name: &'static str, value: Option<&'static str>) -> Self {
        Self { name, value }
    }

    /// The name: `target_os` of `target_os="linux"`, `unix` of `unix`.
    pub const fn name(&self) -> &'static str {
        self.name
    }

    /// The value: `linux` of `target_os="linux"`, `None` for `unix`.
    pub const fn value(&self) -> Option<&'static str> {
        self.value
    }
}

/// The line as rustc prints it: `unix` or `target_os="linux"`.
impl fmt::Display for Cfg {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.value {
            Some(value) => write!(f, "{}=\"{}\"", self.name, value),
            None => f.write_str(self.name),
        }
    }
}

/// The cfgs of one target of one release: `rustc --print=cfg --target=<target>`,
/// one [`Cfg`] per line, sorted by name then value.
///
/// Dereferences to the slice. The named accessors answer for the keys rustc
/// prints; [`get`](Self::get), [`values`](Self::values) and
/// [`has`](Self::has) answer for any name, including one a future release
/// adds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Cfgs(&'static [Cfg]);

impl Cfgs {
    /// The cfgs as a slice, sorted by name then value.
    pub const fn as_slice(&self) -> &'static [Cfg] {
        self.0
    }

    /// Whether any cfg has `name`, bare or with a value: `has("unix")`,
    /// `has("target_feature")`.
    pub fn has(&self, name: &str) -> bool {
        self.named(name).next().is_some()
    }

    /// The value of the cfg `name`, or `None` when there is none or it is
    /// bare. For a key with several values, such as `target_feature`, the
    /// first; see [`values`](Self::values).
    pub fn get(&self, name: &str) -> Option<&'static str> {
        self.named(name).find_map(Cfg::value)
    }

    /// Every value of the cfg `name`, sorted: `values("target_feature")`.
    pub fn values<'a>(&self, name: &'a str) -> impl Iterator<Item = &'static str> + 'a {
        self.named(name).filter_map(Cfg::value)
    }

    /// The architecture: `target_arch="x86_64"`.
    pub fn target_arch(&self) -> &'static str {
        self.required("target_arch")
    }

    /// The operating system: `target_os="linux"`, `target_os="none"`.
    pub fn target_os(&self) -> &'static str {
        self.required("target_os")
    }

    /// The environment: `target_env="gnu"`, often `target_env=""`.
    pub fn target_env(&self) -> &'static str {
        self.required("target_env")
    }

    /// The endianness: `target_endian="little"` or `"big"`.
    pub fn target_endian(&self) -> &'static str {
        self.required("target_endian")
    }

    /// The pointer width in bits, as printed: `target_pointer_width="64"`.
    pub fn target_pointer_width(&self) -> &'static str {
        self.required("target_pointer_width")
    }

    /// The vendor: `target_vendor="apple"`. Printed since 1.33; `None` before.
    pub fn target_vendor(&self) -> Option<&'static str> {
        self.get("target_vendor")
    }

    /// The ABI: `target_abi="eabihf"`, often `target_abi=""`. Printed since
    /// 1.78; `None` before.
    pub fn target_abi(&self) -> Option<&'static str> {
        self.get("target_abi")
    }

    /// The panic strategy: `panic="unwind"` or `"abort"`. Printed since 1.60;
    /// `None` before.
    pub fn panic(&self) -> Option<&'static str> {
        self.get("panic")
    }

    /// The families: `target_family="unix"`, possibly several
    /// (`"wasm"` and `"unix"`), possibly none.
    pub fn target_families(&self) -> impl Iterator<Item = &'static str> {
        self.values("target_family")
    }

    /// The features enabled by default: `target_feature="sse2"`.
    pub fn target_features(&self) -> impl Iterator<Item = &'static str> {
        self.values("target_feature")
    }

    /// The atomic widths: `target_has_atomic="64"`, `"ptr"`. Printed since
    /// 1.60; empty before.
    pub fn target_has_atomic(&self) -> impl Iterator<Item = &'static str> {
        self.values("target_has_atomic")
    }

    /// The cfgs with `name`, in order. The table is `'static`, so the
    /// iterator borrows only `name`.
    fn named<'a>(&self, name: &'a str) -> impl Iterator<Item = &'static Cfg> + 'a {
        // Sorted by name, so the matches are one run; the slices are short.
        let start = self.0.partition_point(|cfg| cfg.name < name);
        self.0[start..]
            .iter()
            .take_while(move |cfg| cfg.name == name)
    }

    /// The value of `name`, which every release prints for every target.
    fn required(&self, name: &str) -> &'static str {
        // Checked for every recorded set by the tests.
        self.get(name).unwrap_or("")
    }
}

impl core::ops::Deref for Cfgs {
    type Target = [Cfg];

    fn deref(&self) -> &[Cfg] {
        self.0
    }
}

impl IntoIterator for Cfgs {
    type Item = &'static Cfg;
    type IntoIter = core::slice::Iter<'static, Cfg>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

impl<'a> IntoIterator for &'a Cfgs {
    type Item = &'a Cfg;
    type IntoIter = core::slice::Iter<'a, Cfg>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

/// The output of `rustc --print=cfg`: one line per cfg.
impl fmt::Display for Cfgs {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for cfg in self.0 {
            writeln!(f, "{cfg}")?;
        }
        Ok(())
    }
}

/// Every release covered, oldest first, as `major.minor.patch`.
pub fn releases() -> impl Iterator<Item = &'static str> {
    data::RELEASES.iter().map(|(release, _)| *release)
}

/// The targets of `release` (its `rustc --print=target-list`), sorted, or
/// `None` for a release not covered. A target that release's `rustc` errors
/// on, as 1.76.0 does on `aarch64-apple-watchos`, is left out: that release
/// cannot print cfgs for it, or build for it.
pub fn targets(release: &str) -> Option<impl Iterator<Item = &'static str>> {
    release_targets(release).map(|targets| targets.iter().map(|(target, _)| *target))
}

/// `rustc --print=cfg --target=<target>` of `release`, or `None` when the
/// release is not covered, has no such target, or errors on it (see
/// [`targets`]).
pub fn cfgs(release: &str, target: &str) -> Option<Cfgs> {
    let targets = release_targets(release)?;
    let index = targets
        .binary_search_by_key(&target, |(target, _)| target)
        .ok()?;
    Some(Cfgs(data::SETS[usize::from(targets[index].1)]))
}

/// The covered release to use for a `rustc` of `version`, as `rustc --version`
/// or `cargo -vV` report it: `1.100.1`, `1.101.0-beta.3`, `1.102.0-nightly`
/// or a full line such as `rustc 1.100.1 (20ddd0171 2026-11-25)`.
///
/// An exact release is itself. Anything else maps to the newest covered
/// release below it: a pre-release of `1.102.0` is the newest `1.101.x`, which
/// differs from the pre-release only in the unstable cfgs it prints, and a
/// point release not recorded yet maps to its predecessor. `None` when nothing
/// covered is old enough, or `version` is not a version.
pub fn release_for(version: &str) -> Option<&'static str> {
    let version = version
        .split_whitespace()
        .find(|word| word.chars().next().is_some_and(|c| c.is_ascii_digit()))?;
    let (number, pre) = match version.split_once('-') {
        Some((number, pre)) => (number, Some(pre)),
        None => (version, None),
    };
    let mut parts = number.split('.').map(|part| part.parse::<u32>().ok());
    let key = (parts.next()??, parts.next()??, parts.next()??);
    if parts.next().is_some() {
        return None;
    }
    let mut best = None;
    for (release, _) in data::RELEASES {
        let candidate = parse_release(release);
        if candidate == key && pre.is_none() {
            return Some(release);
        }
        if candidate < key {
            best = Some(*release);
        }
    }
    best
}

/// `Cfg::new(name, None)`, for the generated tables.
pub(crate) const fn n(name: &'static str) -> Cfg {
    Cfg::new(name, None)
}

/// `Cfg::new(name, Some(value))`, for the generated tables.
pub(crate) const fn v(name: &'static str, value: &'static str) -> Cfg {
    Cfg::new(name, Some(value))
}

fn release_targets(release: &str) -> Option<&'static [(&'static str, u16)]> {
    data::RELEASES
        .iter()
        .find(|(candidate, _)| *candidate == release)
        .map(|(_, targets)| *targets)
}

fn parse_release(release: &str) -> (u32, u32, u32) {
    let mut parts = release.split('.').map(|part| part.parse::<u32>().unwrap());
    (
        parts.next().unwrap(),
        parts.next().unwrap(),
        parts.next().unwrap(),
    )
}

#[cfg(test)]
mod test {
    use super::*;

    #[test]
    fn releases_are_sorted_and_unique() {
        let releases: Vec<_> = releases().map(parse_release).collect();
        assert!(releases.windows(2).all(|w| w[0] < w[1]), "{releases:?}");
        assert_eq!(releases.first(), Some(&(1, 30, 0)));
    }

    #[test]
    fn targets_are_sorted_and_name_valid_sets() {
        for (release, targets) in data::RELEASES {
            assert!(
                targets.windows(2).all(|w| w[0].0 < w[1].0),
                "{release} targets are sorted"
            );
            for (target, set) in *targets {
                assert!(
                    usize::from(*set) < data::SETS.len(),
                    "{release} {target} names set {set}"
                );
            }
        }
    }

    #[test]
    fn sets_are_sorted_unique_and_used() {
        let mut used = vec![false; data::SETS.len()];
        for (_, targets) in data::RELEASES {
            for (_, set) in *targets {
                used[usize::from(*set)] = true;
            }
        }
        assert!(used.iter().all(|used| *used), "every set is referenced");
        for set in data::SETS {
            assert!(set.windows(2).all(|w| w[0] < w[1]), "{set:?}");
        }
        let mut sorted: Vec<_> = data::SETS.to_vec();
        sorted.sort();
        sorted.dedup();
        assert_eq!(sorted.len(), data::SETS.len(), "no set is stored twice");
    }

    #[test]
    fn lookups() {
        let linux = cfgs("1.100.1", "x86_64-unknown-linux-gnu").unwrap();
        assert!(linux.contains(&v("target_arch", "x86_64")));
        assert!(linux.contains(&v("target_os", "linux")));
        assert!(linux.contains(&v("target_env", "gnu")));
        assert!(linux.contains(&n("unix")));
        assert!(!linux.contains(&n("windows")));
        assert!(cfgs("1.100.1", "not-a-target").is_none());
        assert!(cfgs("1.0.0", "x86_64-unknown-linux-gnu").is_none());
        assert!(targets("1.100.1")
            .unwrap()
            .any(|target| target == "wasm32-unknown-unknown"));
        let old = cfgs("1.30.0", "x86_64-unknown-linux-gnu").unwrap();
        assert!(old.contains(&v("target_os", "linux")));
        assert!(!old.iter().any(|cfg| cfg.name() == "target_vendor"));
    }

    #[test]
    fn every_set_has_the_required_keys_once() {
        let once = [
            "target_arch",
            "target_os",
            "target_env",
            "target_endian",
            "target_pointer_width",
        ];
        let at_most_once = ["target_vendor", "target_abi", "panic"];
        for set in data::SETS {
            let set = Cfgs(set);
            for name in once {
                assert_eq!(set.values(name).count(), 1, "{name} in {set}");
            }
            for name in at_most_once {
                assert!(set.values(name).count() <= 1, "{name} in {set}");
            }
            // The bare names mirror the family.
            assert_eq!(
                set.has("unix"),
                set.target_families().any(|f| f == "unix"),
                "{set}"
            );
            assert_eq!(
                set.has("windows"),
                set.target_families().any(|f| f == "windows"),
                "{set}"
            );
        }
    }

    #[test]
    fn accessors() {
        let new = cfgs("1.100.1", "x86_64-unknown-linux-gnu").unwrap();
        assert_eq!(new.target_arch(), "x86_64");
        assert_eq!(new.target_os(), "linux");
        assert_eq!(new.target_env(), "gnu");
        assert_eq!(new.target_endian(), "little");
        assert_eq!(new.target_pointer_width(), "64");
        assert_eq!(new.target_vendor(), Some("unknown"));
        assert_eq!(new.target_abi(), Some(""));
        assert_eq!(new.panic(), Some("unwind"));
        assert_eq!(new.target_families().collect::<Vec<_>>(), ["unix"]);
        assert!(new.target_features().any(|f| f == "sse2"));
        assert!(new.target_has_atomic().any(|w| w == "ptr"));
        assert!(new.has("debug_assertions"));
        assert!(!new.has("windows"));
        assert_eq!(new.get("unix"), None, "a bare name has no value");
        assert_eq!(new.get("nonexistent"), None);
        assert_eq!(new.len(), new.as_slice().len());
        assert_eq!(new.to_string().lines().count(), new.len());
        assert!(new.to_string().contains("target_os=\"linux\"\n"));

        let old = cfgs("1.30.0", "x86_64-unknown-linux-gnu").unwrap();
        assert_eq!(old.target_os(), "linux");
        assert_eq!(
            old.target_vendor(),
            None,
            "1.30 did not print target_vendor"
        );
        assert_eq!(old.panic(), None);
        assert_eq!(old.target_has_atomic().count(), 0);

        let bare = cfgs("1.100.1", "x86_64-unknown-none").unwrap();
        assert_eq!(bare.target_os(), "none");
        assert_eq!(bare.target_families().count(), 0);
        assert!(!bare.has("unix"));
    }

    #[test]
    fn display_is_the_line_rustc_printed() {
        assert_eq!(n("unix").to_string(), "unix");
        assert_eq!(v("target_os", "linux").to_string(), r#"target_os="linux""#);
        assert_eq!(v("target_abi", "").to_string(), r#"target_abi="""#);
    }

    #[test]
    fn release_for_versions() {
        let newest = releases().last().unwrap();
        assert_eq!(release_for("1.100.1"), Some("1.100.1"));
        assert_eq!(
            release_for("rustc 1.100.1 (20ddd0171 2026-11-25)"),
            Some("1.100.1")
        );
        assert_eq!(release_for("1.99.1"), Some("1.99.1"));
        assert_eq!(release_for("1.30.0"), Some("1.30.0"));
        // A pre-release maps below its own version.
        assert_eq!(release_for("1.86.0-beta.3"), Some("1.85.1"));
        assert_eq!(release_for("1.30.0-nightly"), None);
        assert_eq!(release_for("1.29.2"), None);
        // Newer than anything covered: the newest covered release.
        assert_eq!(release_for("1.999.0"), Some(newest));
        assert_eq!(release_for("1.999.0-nightly"), Some(newest));
        assert_eq!(release_for("rustc"), None);
        assert_eq!(release_for("1.100"), None);
    }

    #[test]
    fn every_cfg_parses_as_cargo_reads_it() {
        for set in data::SETS {
            for cfg in *set {
                let line = cfg.to_string();
                let parsed = line
                    .parse::<cargo_platform::Cfg>()
                    .unwrap_or_else(|e| panic!("{line}: {e}"));
                match (parsed, cfg.value()) {
                    (cargo_platform::Cfg::Name(name), None) => assert!(name == cfg.name()),
                    (cargo_platform::Cfg::KeyPair(name, value), Some(expected)) => {
                        assert!(name == cfg.name());
                        assert_eq!(value, expected, "{line}");
                    }
                    (parsed, _) => panic!("{line} parsed as {parsed:?}"),
                }
            }
        }
    }

    #[test]
    fn recorded_drift() {
        // 1.97 added `target_has_atomic_primitive_alignment`; 1.96 lacks it.
        let old = cfgs("1.96.1", "x86_64-unknown-linux-gnu").unwrap();
        let new = cfgs("1.97.0", "x86_64-unknown-linux-gnu").unwrap();
        let name = "target_has_atomic_primitive_alignment";
        assert!(!old.iter().any(|c| c.name() == name));
        assert!(new.iter().any(|c| c.name() == name));
    }
}
