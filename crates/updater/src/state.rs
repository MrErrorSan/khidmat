//! `updates.json`, and the rules for when to check, what is ready and what an update led to.
use crate::manifest::{self, Release, Version};
use serde::{Deserialize, Serialize};
use std::{fs, io, path::Path};

const WEEK: u64 = 7 * 24 * 60 * 60;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Saved {
    pub automatic: bool,
    /// The last check that got an answer, in seconds since 1970.
    pub last_check: Option<u64>,
    /// The whole `update.json` of the setup that is downloaded; its signature is checked again before it is used.
    pub ready: Option<String>,
    pub installing: Option<Installing>,
    /// A version whose update failed. It isn't tried again by itself, or it would fail at every start.
    pub failed: Option<String>,
    /// The version whose banner the user closed, for an app that has to wait for them to press Update now.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dismissed: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Installing {
    pub version: String,
    pub open_window: bool,
}

impl Default for Saved {
    fn default() -> Self {
        Saved { automatic: true, last_check: None, ready: None, installing: None, failed: None, dismissed: None }
    }
}

/// What the setup said when it started the app again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Told {
    Updated,
    Failed,
    Nothing,
}

/// How an update ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ended {
    pub updated: bool,
    pub version: String,
    pub open_window: bool,
}

impl Saved {
    /// A missing or damaged file is the defaults.
    pub fn load(path: &Path) -> Saved {
        fs::read(path).ok().and_then(|text| serde_json::from_slice(&text).ok()).unwrap_or_default()
    }

    /// Writes beside the file, then swaps it in, so a crash never leaves half a file.
    pub fn save(&self, path: &Path) -> io::Result<()> {
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        let tmp = path.with_extension("json.tmp");
        fs::write(&tmp, serde_json::to_vec_pretty(self)?)?;
        fs::rename(tmp, path)
    }

    /// A last check in the future means the clock was changed.
    pub fn due(&self, now: u64) -> bool {
        self.automatic && self.last_check.is_none_or(|last| last > now || now - last >= WEEK)
    }

    /// Whether to download `release`. `asked`: the user pressed Check now or Try again.
    pub fn wants(&self, release: &Release, current: Version, asked: bool) -> bool {
        let failed = self.failed.as_deref() == Some(&release.version.to_string());
        release.version > current && (asked || !failed)
    }

    /// The downloaded release, if it still counts.
    pub fn ready(&self, keys: &[&str], app: &str, os_build: u32, current: Version) -> Option<Release> {
        let release = manifest::open(self.ready.as_ref()?, keys, app, os_build).ok()??;
        self.wants(&release, current, false).then_some(release)
    }

    /// At start: how the update that was being installed ended. Clears the note.
    pub fn finish(&mut self, told: Told, current: Version) -> Option<Ended> {
        let Installing { version, open_window } = self.installing.take()?;
        // The setup's word can only make it worse: "updated" from the old version is still a failure.
        let updated = told != Told::Failed && Version::parse(&version).is_some_and(|v| current >= v);
        self.failed = (!updated).then(|| version.clone());
        self.ready = None;
        Some(Ended { updated, version, open_window })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::manifest::tests::{pair, sign, text};

    const NOW: u64 = 1_800_000_000;

    fn v(text: &str) -> Version {
        Version::parse(text).unwrap()
    }

    /// If this breaks, a release that doesn't start is installed again at every start, or the fix for it never is.
    #[test]
    fn a_failed_version_waits_for_a_newer_one_or_the_user() {
        let (key, public) = pair();
        let keys = [public.as_str()];
        let answer = |version: &str| sign(&key, &text("app", version));
        let release = |text: &str| manifest::open(text, &keys, "app", 26200).unwrap().unwrap();
        let ready = |s: &Saved| s.ready(&keys, "app", 26200, v("0.0.2")).map(|r| r.version.to_string());

        let three = answer("0.0.3");
        let mut saved = Saved { ready: Some(three.clone()), ..Saved::default() };
        assert_eq!(ready(&saved).as_deref(), Some("0.0.3"));
        saved.installing = Some(Installing { version: "0.0.3".into(), open_window: false });
        assert!(!saved.finish(Told::Failed, v("0.0.2")).unwrap().updated);
        assert_eq!(ready(&saved), None);
        assert!(!saved.wants(&release(&three), v("0.0.2"), false));
        assert!(saved.wants(&release(&three), v("0.0.2"), true));
        assert!(saved.wants(&release(&answer("0.0.4")), v("0.0.2"), false));
        assert!(!saved.wants(&release(&answer("0.0.2")), v("0.0.2"), true));

        // Changed by hand, and one that was installed some other way.
        let changed = Saved { ready: Some(three.replace("0.0.3", "0.0.5")), ..Saved::default() };
        assert_eq!(ready(&changed), None);
        let old = Saved { ready: Some(three), ..Saved::default() };
        assert_eq!(old.ready(&keys, "app", 26200, v("0.0.3")), None);
    }

    /// If this breaks, the app goes online with the switch off, or never checks again after a clock change.
    #[test]
    fn a_check_is_due_after_a_week() {
        let mut saved = Saved::default();
        assert!(saved.due(NOW));
        saved.last_check = Some(NOW);
        assert!(!saved.due(NOW + WEEK - 1) && saved.due(NOW + WEEK) && saved.due(NOW - 1));
        saved.automatic = false;
        assert!(!saved.due(NOW + WEEK));
    }

    /// If this breaks, the app says "updated" after a failure.
    #[test]
    fn the_start_after_an_update_tells_the_truth() {
        let updated = |told, current| {
            let installing = Some(Installing { version: "0.0.3".into(), open_window: true });
            let mut saved = Saved { installing, ..Saved::default() };
            let ended = saved.finish(told, v(current)).unwrap();
            assert_eq!((saved.installing, saved.failed.is_none()), (None, ended.updated));
            ended.updated
        };
        assert!(updated(Told::Updated, "0.0.3") && updated(Told::Nothing, "0.0.3"));
        assert!(
            !updated(Told::Nothing, "0.0.2") && !updated(Told::Updated, "0.0.2") && !updated(Told::Failed, "0.0.3")
        );
        assert_eq!(Saved::default().finish(Told::Nothing, v("0.0.3")), None);
    }

    #[test]
    fn a_damaged_file_is_the_defaults() {
        let path = std::env::temp_dir().join(format!("updater-state-{}.json", std::process::id()));
        fs::write(&path, "{\"automatic\":fal").unwrap();
        assert_eq!(Saved::load(&path), Saved::default());
        let saved = Saved { automatic: false, last_check: Some(NOW), ..Saved::default() };
        saved.save(&path).unwrap();
        assert_eq!(Saved::load(&path), saved);
        fs::remove_file(path).unwrap();
    }
}
