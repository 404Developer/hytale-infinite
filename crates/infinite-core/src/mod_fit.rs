//! Whether an instance's mods are made for the Hytale that's installed.
//!
//! A mod's manifest says which versions of Hytale it is made for (`"ServerVersion": "^0.8.0"`).
//! Hytale loads a mod made for another version all the same, with no more than a line in its log,
//! and the mod then breaks on whatever Hytale changed: the player can be thrown out of their world
//! the moment they use it. So the launcher looks first ([`check`]), and the player decides what
//! happens to mods that don't fit ([`MisfitChoice`]).
//!
//! A mod that doesn't say what it's made for, or says it in a way Hytale can't read, always fits.

use std::collections::BTreeSet;
use std::fs;

use semver::{BuildMetadata, Prerelease, Version};
use serde::{Deserialize, Serialize};

use crate::all_mods;
use crate::instance::{Instance, InstanceStore};
use crate::modfile::{self, ModMetadata};

/// The Hytale an instance's mods are about to run on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Game<'a> {
    /// This version or a newer one: the official launcher hasn't had the chance to update it yet.
    /// Mods that need a newer Hytale aren't held against it.
    AtLeast(&'a str),
    /// Exactly this version.
    Exactly(&'a str),
}

impl<'a> Game<'a> {
    pub fn version(self) -> &'a str {
        match self {
            Game::AtLeast(v) | Game::Exactly(v) => v,
        }
    }
}

/// A mod that doesn't fit the installed Hytale.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Misfit {
    /// Its Hytale id (`Group:Name`), or its file name if it has none.
    pub id: String,
    /// Its key in the instance's list of mods, if it's there.
    pub key: Option<String>,
    pub name: String,
    pub version: Option<String>,
    pub why: Why,
    /// The Hytale it's made for or needs, or the name of the mod it needs.
    pub detail: String,
}

/// Why a mod doesn't fit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Why {
    /// Made for an older Hytale.
    Older,
    /// Needs a newer Hytale.
    Newer,
    /// Needs a mod that doesn't fit.
    NeedsMisfit,
}

/// Whether to play with the mods that don't fit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PlayMisfits {
    /// Play with them all the same.
    With,
    /// Leave them out of every world until they fit (see [`crate::world_mods`]).
    Without,
}

/// What the player chose to do about mods that don't fit. It holds until Hytale changes, or a mod
/// it isn't about doesn't fit either.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MisfitChoice {
    /// The version of Hytale it's for.
    pub game: String,
    /// The mods it's about, by [`Misfit::id`].
    pub mods: BTreeSet<String>,
    pub play: PlayMisfits,
}

impl MisfitChoice {
    pub fn new(game: &str, misfits: &[Misfit], play: PlayMisfits) -> Self {
        Self { game: game.to_string(), mods: misfits.iter().map(|m| m.id.clone()).collect(), play }
    }

    /// Whether it says what to do about all of these, with Hytale `game`.
    pub fn covers(&self, game: &str, misfits: &[Misfit]) -> bool {
        self.game == game && misfits.iter().all(|m| self.mods.contains(&m.id))
    }
}

/// The mods (by [`Misfit::id`]) to leave out of the instance's worlds, as the player chose.
pub fn left_out(inst: &Instance, game: &str, misfits: &[Misfit]) -> BTreeSet<String> {
    let choice = inst.misfit_choice.as_ref().filter(|c| c.game == game && c.play == PlayMisfits::Without);
    misfits.iter().map(|m| &m.id).filter(|id| choice.is_some_and(|c| c.mods.contains(*id))).cloned().collect()
}

/// Whether nothing needs asking before the instance plays: its mods fit, or the player has chosen
/// what to do about those that don't.
pub fn is_settled(inst: &Instance, game: &str, misfits: &[Misfit]) -> bool {
    misfits.is_empty() || inst.misfit_choice.as_ref().is_some_and(|c| c.covers(game, misfits))
}

/// A mod the instance runs.
struct Running {
    id: String,
    key: Option<String>,
    name: String,
    meta: ModMetadata,
}

impl Running {
    fn misfit(&self, why: Why, detail: String) -> Misfit {
        Misfit {
            id: self.id.clone(),
            key: self.key.clone(),
            name: self.name.clone(),
            version: self.meta.version.clone(),
            why,
            detail,
        }
    }
}

fn running_mods(store: &InstanceStore, inst: &Instance) -> Vec<Running> {
    let Ok(entries) = fs::read_dir(store.mods_dir(&inst.id)) else { return Vec::new() };
    entries
        .flatten()
        .filter(|e| !e.file_name().to_string_lossy().starts_with('.'))
        // The All mods row is the launcher's own, made for the game before each launch.
        .filter(|e| !all_mods::is_row(&e.path()) && modfile::is_mod_candidate(&e.path()))
        .filter_map(|e| {
            let file_name = e.file_name().to_string_lossy().into_owned();
            let meta = modfile::read_metadata(&e.path())?;
            let listed = inst.mods.iter().find(|m| m.file_name.eq_ignore_ascii_case(&file_name));
            Some(Running {
                id: meta.hytale_id().unwrap_or_else(|| file_name.clone()),
                key: listed.map(|m| m.key.clone()),
                name: listed.map(|m| m.name.clone()).or_else(|| meta.name.clone()).unwrap_or(file_name),
                meta,
            })
        })
        .collect()
}

/// The mods the instance runs that don't fit Hytale `game`, by name. One that needs another that
/// doesn't fit counts too, since Hytale can't run it without.
pub fn check(store: &InstanceStore, inst: &Instance, game: Game) -> Vec<Misfit> {
    let mods = running_mods(store, inst);
    let mut misfits: Vec<Misfit> = mods
        .iter()
        .filter_map(|m| match fit(m.meta.server_version.as_deref()?, game.version()) {
            Fit::Fits => None,
            Fit::Older(made_for) => Some(m.misfit(Why::Older, made_for)),
            Fit::Newer(_) if matches!(game, Game::AtLeast(_)) => None,
            Fit::Newer(needs) => Some(m.misfit(Why::Newer, needs)),
        })
        .collect();
    loop {
        let stranded: Vec<Misfit> = mods
            .iter()
            .filter(|m| !misfits.iter().any(|x| x.id == m.id))
            .filter_map(|m| {
                let needed = misfits.iter().find(|x| m.meta.dependencies.contains(&x.id))?;
                Some(m.misfit(Why::NeedsMisfit, needed.name.clone()))
            })
            .collect();
        if stranded.is_empty() {
            break;
        }
        misfits.extend(stranded);
    }
    misfits.sort_by_key(|m| m.name.to_lowercase());
    misfits
}

/// How the versions a mod is made for compare to the installed Hytale.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fit {
    Fits,
    /// Made for an older Hytale: this one.
    Older(String),
    /// Needs a newer Hytale: this one.
    Newer(String),
}

/// How a mod whose manifest has `"ServerVersion": range` fits Hytale `game`. The same as Hytale's
/// own check (asked of Hytale 0.8.0).
pub fn fit(range: &str, game: &str) -> Fit {
    let (Some(range), Some((game, _))) = (Range::parse(range), parse_version(game)) else { return Fit::Fits };
    if range.allows(&game) {
        return Fit::Fits;
    }
    let starts: Vec<Option<&Version>> = range.0.iter().map(|set| lowest(set)).collect();
    if let Some(needs) = starts.iter().copied().collect::<Option<Vec<_>>>().and_then(|all| all.into_iter().min())
        && age(needs) > age(&game)
    {
        return Fit::Newer(show(needs));
    }
    match starts.into_iter().flatten().filter(|v| age(v) <= age(&game)).max_by_key(|v| age(v)) {
        Some(made_for) => Fit::Older(show(made_for)),
        None => Fit::Older("an older version".into()),
    }
}

/// Sorts versions by age. Hytale's versions were dates (2026.01.24) before they were numbers, so
/// those are older than any other.
fn age(v: &Version) -> (bool, &Version) {
    (!is_date(v), v)
}

fn is_date(v: &Version) -> bool {
    v.major >= 2000
}

/// A version as Hytale shows it.
fn show(v: &Version) -> String {
    if is_date(v) { format!("{}.{:02}.{:02}", v.major, v.minor, v.patch) } else { v.to_string() }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Op {
    Less,
    AtMost,
    Exactly,
    AtLeast,
    More,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Bound {
    op: Op,
    version: Version,
}

impl Bound {
    fn allows(&self, v: &Version) -> bool {
        match self.op {
            Op::Less => *v < self.version,
            Op::AtMost => *v <= self.version,
            Op::Exactly => *v == self.version,
            Op::AtLeast => *v >= self.version,
            Op::More => *v > self.version,
        }
    }
}

/// The lowest version a set of bounds allows, if it has a lower end.
fn lowest(set: &[Bound]) -> Option<&Version> {
    set.iter().filter(|b| matches!(b.op, Op::Exactly | Op::AtLeast | Op::More)).map(|b| &b.version).max()
}

/// Versions of Hytale, as a manifest's `ServerVersion` gives them: those any of these sets of
/// bounds allows. Hytale reads ranges nearly as npm does.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Range(Vec<Vec<Bound>>);

impl Range {
    /// `None` if Hytale couldn't read it either.
    fn parse(s: &str) -> Option<Self> {
        let s = s.trim();
        if s.is_empty() || s == "*" {
            return Some(Self(vec![Vec::new()]));
        }
        s.split("||").map(|set| parse_set(set.trim())).collect::<Option<_>>().map(Self)
    }

    fn allows(&self, v: &Version) -> bool {
        let numbers = |v: &Version| (v.major, v.minor, v.patch);
        self.0.iter().any(|set| {
            // A pre-release only fits a range that names a pre-release of the same version, or `*`.
            let pre_release_ok = v.pre.is_empty()
                || set.is_empty()
                || set.iter().any(|b| !b.version.pre.is_empty() && numbers(&b.version) == numbers(v));
            pre_release_ok && set.iter().all(|b| b.allows(v))
        })
    }
}

fn parse_set(s: &str) -> Option<Vec<Bound>> {
    let bound = |op, version| Bound { op, version };
    let version = |s: &str| parse_version(s.trim());
    if s.is_empty() {
        return None;
    }
    if let Some((from, to)) = s.split_once(" - ") {
        return Some(vec![bound(Op::AtLeast, version(from)?.0), bound(Op::AtMost, version(to)?.0)]);
    }
    if let Some(rest) = s.strip_prefix('^') {
        let (from, _) = version(rest)?;
        let end = match (from.major, from.minor) {
            (0, 0) => Version::new(0, 0, from.patch + 1),
            (0, minor) => Version::new(0, minor + 1, 0),
            (major, _) => Version::new(major + 1, 0, 0),
        };
        return Some(vec![bound(Op::AtLeast, from), bound(Op::Less, end)]);
    }
    if let Some(rest) = s.strip_prefix('~') {
        let (from, given) = version(rest)?;
        let end = next(&from, given);
        return Some(vec![bound(Op::AtLeast, from), bound(Op::Less, end)]);
    }
    if s.starts_with(['<', '>', '=']) {
        return s.split_whitespace().map(parse_bound).collect();
    }
    // On its own, `0.8`, `0.8.0` or `0.8.x` is any 0.8, and `1` or `1.x` any 1. `0.8.1` isn't
    // allowed, and 0 is any version at all.
    let given = s.split_once(['x', '*']).map_or(s, |(given, _)| given).trim_end_matches('.');
    if given.is_empty() {
        return Some(vec![bound(Op::AtLeast, Version::new(0, 0, 0))]);
    }
    let (from, parts) = version(given)?;
    match (parts, from.major, from.patch) {
        (1, 0, _) => Some(vec![bound(Op::AtLeast, from)]),
        (_, _, 0) => {
            let end = next(&from, parts);
            Some(vec![bound(Op::AtLeast, from), bound(Op::Less, end)])
        }
        _ => None,
    }
}

/// The next major version, or the next minor one if that many numbers were `given`.
fn next(v: &Version, given: usize) -> Version {
    if given == 1 { Version::new(v.major + 1, 0, 0) } else { Version::new(v.major, v.minor + 1, 0) }
}

/// `>=0.7.7`: no space after the sign.
fn parse_bound(s: &str) -> Option<Bound> {
    let ops = [(">=", Op::AtLeast), ("<=", Op::AtMost), (">", Op::More), ("<", Op::Less), ("=", Op::Exactly)];
    let (op, version) = ops.into_iter().find_map(|(sign, op)| Some((op, s.strip_prefix(sign)?)))?;
    Some(Bound { op, version: parse_version(version)?.0 })
}

/// A version, and how many of its three numbers are given: `0.8` is 0.8.0, with two of them.
fn parse_version(s: &str) -> Option<(Version, usize)> {
    let s = s.strip_prefix('v').unwrap_or(s);
    let s = s.split_once('+').map_or(s, |(version, _build)| version);
    let (numbers, pre) = s.split_once('-').unwrap_or((s, ""));
    // Not the semver crate's parser: Hytale takes versions with leading zeros (2026.01.24).
    let numbers: Vec<u64> = numbers.split('.').map(|n| n.parse().ok()).collect::<Option<_>>()?;
    if numbers.len() > 3 {
        return None;
    }
    let number = |i: usize| numbers.get(i).copied().unwrap_or(0);
    let version = Version {
        major: number(0),
        minor: number(1),
        patch: number(2),
        pre: Prerelease::new(pre).ok()?,
        build: BuildMetadata::EMPTY,
    };
    Some((version, numbers.len()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::path::Path;

    /// Ranges and the versions of Hytale that fit them, out of `VERSIONS`: the answers Hytale
    /// 0.8.0's own check gives.
    const VERSIONS: [&str; 12] = [
        "0.5.0",
        "0.7.7",
        "0.8.0-pre.1",
        "0.8.0",
        "0.8.1",
        "0.9.0",
        "1.0.0",
        "1.2.0",
        "1.2.5",
        "1.3.0",
        "2.0.0",
        "2026.2.1",
    ];

    fn fitting(range: &str) -> Vec<&'static str> {
        VERSIONS.into_iter().filter(|v| fit(range, v) == Fit::Fits).collect()
    }

    #[test]
    fn reads_ranges_as_hytale_does() {
        let all = VERSIONS.to_vec();
        let released: Vec<&str> = VERSIONS.into_iter().filter(|v| *v != "0.8.0-pre.1").collect();
        for any in ["*", "", " "] {
            assert_eq!(fitting(any), all, "{any:?}");
        }
        for any in ["0", "x", "0.x", "0.*", "*.*", ">=0.0.0"] {
            assert_eq!(fitting(any), released, "{any:?}");
        }
        for v0_7 in ["^0.7.7", "~0.7.7", "0.7.x", ">=0.7.7 <0.8.0", "0.7.7 - 0.7.9", "=0.7.7"] {
            assert_eq!(fitting(v0_7), ["0.7.7"], "{v0_7:?}");
        }
        for v0_8 in
            ["^0.8.0", "^0.8", "~0.8.0", "~0.8", "0.8.0", "0.8", "0.8.x", "0.8.*", "v0.8.0", "^v0.8.0", "^ 0.8.0"]
        {
            assert_eq!(fitting(v0_8), ["0.8.0", "0.8.1"], "{v0_8:?}");
        }
        for pre in ["^0.8.0-pre.1", "0.8.0-pre.1"] {
            assert_eq!(fitting(pre), ["0.8.0-pre.1", "0.8.0", "0.8.1"], "{pre:?}");
        }
        assert_eq!(fitting("=0.8.0"), ["0.8.0"]);
        assert_eq!(fitting("0.8.0+build"), ["0.8.0", "0.8.1"]);
        assert_eq!(fitting("^0.7.7 || ^0.8.0"), ["0.7.7", "0.8.0", "0.8.1"]);
        assert_eq!(fitting("0.7.7 - 0.8"), ["0.7.7", "0.8.0"]);
        assert_eq!(fitting("<=0.8"), ["0.5.0", "0.7.7", "0.8.0"]);
        assert_eq!(fitting("<0.8.0"), ["0.5.0", "0.7.7"]);
        assert_eq!(fitting(">0.8")[..2], ["0.8.1", "0.9.0"]);
        assert_eq!(fitting("^0"), [""; 0]);
        for v1 in ["1", "1.x", "^1", "~1"] {
            assert_eq!(fitting(v1), ["1.0.0", "1.2.0", "1.2.5", "1.3.0"], "{v1:?}");
        }
        assert_eq!(fitting("^1.2"), ["1.2.0", "1.2.5", "1.3.0"]);
        for v1_2 in ["1.2.0", "1.2", "1.2.x", "~1.2"] {
            assert_eq!(fitting(v1_2), ["1.2.0", "1.2.5"], "{v1_2:?}");
        }
        assert_eq!(fitting("=2026.01.24-6e2d4fc36"), [""; 0]);
        assert_eq!(fitting(">=2026.01.24"), ["2026.2.1"]);
    }

    #[test]
    fn what_hytale_cannot_read_fits() {
        let unreadable = [
            "0.7.7",
            "0.7.7||0.8.0",
            ">= 0.7.7",
            ">=0.7.7, <0.9.0",
            "0.7.7-0.8.0",
            "^0.7.7 ^0.8.0",
            "^0.7.7 ||",
            "^0.8.x",
            ">=0.8.x",
            "latest",
            "1.2.3.4",
            "!=0.8.0",
        ];
        for range in unreadable {
            assert_eq!(Range::parse(range), None, "{range:?}");
            assert_eq!(fit(range, "0.9.0"), Fit::Fits, "{range:?}");
        }
        assert_eq!(fit("^0.7.7", "unknown"), Fit::Fits);
        assert_eq!(fit("^0.7.7", ""), Fit::Fits);
    }

    #[test]
    fn says_which_hytale_a_misfit_is_for() {
        let older = |v: &str| Fit::Older(v.into());
        let newer = |v: &str| Fit::Newer(v.into());
        assert_eq!(fit("^0.7.7", "0.8.0"), older("0.7.7"));
        assert_eq!(fit("^0.9.0", "0.8.0"), newer("0.9.0"));
        assert_eq!(fit("^0.6.0 || ^0.7.7", "0.8.0"), older("0.7.7"));
        assert_eq!(fit("^1.0.0 || ^0.9.0", "0.8.0"), newer("0.9.0"));
        assert_eq!(fit("^0.7.0 || ^0.9.0", "0.8.0"), older("0.7.0"), "it did run on an older one");
        assert_eq!(fit("<0.8.0", "0.8.0"), older("an older version"));
        assert_eq!(fit("^0.8.0", "0.8.0-pre.1"), newer("0.8.0"));
        // From when Hytale's versions were dates.
        assert_eq!(fit("=2026.01.24-6e2d4fc36", "0.8.0"), older("2026.01.24"));
        assert_eq!(fit("^0.8.0", "2026.01.24-6e2d4fc36"), newer("0.8.0"));
    }

    fn jar(path: &Path, manifest: &str) {
        let mut z = zip::ZipWriter::new(fs::File::create(path).unwrap());
        z.start_file("manifest.json", zip::write::SimpleFileOptions::default()).unwrap();
        z.write_all(manifest.as_bytes()).unwrap();
        z.finish().unwrap();
    }

    fn ids(misfits: &[Misfit]) -> Vec<(&str, Why)> {
        misfits.iter().map(|m| (m.id.as_str(), m.why)).collect()
    }

    #[test]
    fn finds_the_mods_that_do_not_fit() {
        let tmp = tempfile::tempdir().unwrap();
        let store = InstanceStore::new(tmp.path());
        let mut inst = store.create("Pack").unwrap();
        let mods = store.mods_dir(&inst.id);
        let add = |file: &str, manifest: &str| jar(&mods.join(file), manifest);
        add("api.jar", r#"{"Group":"Infinite","Name":"API","Version":"0.1.0","ServerVersion":"^0.7.7"}"#);
        add("soon.jar", r#"{"Group":"Infinite","Name":"Soon","Version":"2.0.0","ServerVersion":"^0.9.0"}"#);
        add("fine.jar", r#"{"Group":"Other","Name":"Fine","ServerVersion":"^0.8.0"}"#);
        add("says-nothing.jar", r#"{"Group":"Other","Name":"Quiet"}"#);
        // An add-on that fits by itself, and one that needs the add-on.
        add("addon.jar", r#"{"Group":"Other","Name":"Addon","ServerVersion":"*","Dependencies":{"Infinite:API":"*"}}"#);
        add("more.jar", r#"{"Group":"Other","Name":"More","Dependencies":{"Other:Addon":"*"}}"#);
        let running = crate::world_mods::ids_in(&mods);
        assert!(all_mods::write(&mods, "Pack", &running, Some("0.7.7")).unwrap());
        store.reconcile(&mut inst).unwrap();

        let misfits = check(&store, &inst, Game::AtLeast("0.8.0"));
        assert_eq!(
            ids(&misfits),
            [("Other:Addon", Why::NeedsMisfit), ("Infinite:API", Why::Older), ("Other:More", Why::NeedsMisfit)],
            "not the All mods row, though it was made for 0.7.7"
        );
        let api = &misfits[1];
        assert_eq!((api.name.as_str(), api.version.as_deref(), api.detail.as_str()), ("API", Some("0.1.0"), "0.7.7"));
        assert_eq!(api.key.as_deref(), Some("local:api.jar"));
        assert_eq!(misfits[0].detail, "API");

        let strict = check(&store, &inst, Game::Exactly("0.8.0"));
        assert!(ids(&strict).contains(&("Infinite:Soon", Why::Newer)));
        assert_eq!(strict.len(), 4);

        // Mods turned off don't count.
        store.set_mod_enabled(&mut inst, "local:api.jar", false).unwrap();
        assert!(check(&store, &inst, Game::AtLeast("0.8.0")).is_empty());
        assert!(check(&store, &inst, Game::Exactly("0.9.0")).iter().any(|m| m.id == "Other:Fine"));
    }

    #[test]
    fn the_players_choice_holds_until_something_changes() {
        let misfit = |id: &str| Misfit {
            id: id.into(),
            key: None,
            name: id.into(),
            version: None,
            why: Why::Older,
            detail: "0.7.7".into(),
        };
        let (a, b) = (misfit("Infinite:API"), misfit("Other:Thing"));
        let tmp = tempfile::tempdir().unwrap();
        let store = InstanceStore::new(tmp.path());
        let mut inst = store.create("Pack").unwrap();
        assert!(is_settled(&inst, "0.8.0", &[]));
        assert!(!is_settled(&inst, "0.8.0", std::slice::from_ref(&a)));
        assert!(left_out(&inst, "0.8.0", std::slice::from_ref(&a)).is_empty());

        inst.misfit_choice = Some(MisfitChoice::new("0.8.0", std::slice::from_ref(&a), PlayMisfits::Without));
        store.save(&inst).unwrap();
        let inst = store.load(&inst.id).unwrap();
        assert!(is_settled(&inst, "0.8.0", std::slice::from_ref(&a)));
        assert!(is_settled(&inst, "0.8.0", &[]), "one of them was updated");
        assert_eq!(left_out(&inst, "0.8.0", std::slice::from_ref(&a)), BTreeSet::from(["Infinite:API".to_string()]));

        // Another mod, or another Hytale: the player is asked again.
        assert!(!is_settled(&inst, "0.8.0", &[a.clone(), b.clone()]));
        assert_eq!(left_out(&inst, "0.8.0", &[a.clone(), b]).len(), 1, "what they did choose still holds");
        assert!(!is_settled(&inst, "0.9.0", std::slice::from_ref(&a)));
        assert!(left_out(&inst, "0.9.0", std::slice::from_ref(&a)).is_empty());

        let mut inst = inst;
        inst.misfit_choice = Some(MisfitChoice::new("0.8.0", std::slice::from_ref(&a), PlayMisfits::With));
        assert!(is_settled(&inst, "0.8.0", std::slice::from_ref(&a)));
        assert!(left_out(&inst, "0.8.0", &[a]).is_empty());
    }
}
