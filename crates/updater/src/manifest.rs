//! `update.json`: what a release offers, and whether to believe it.
use minisign_verify::{PublicKey, Signature};
use serde::{Deserialize, Serialize};
use std::fmt;

pub const PLATFORM: &str = "windows-x64";
/// The newest `format` this code understands.
const FORMAT: u32 = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version([u32; 3]);

impl Version {
    /// `1.2.3` and nothing else: a pre-release is never offered.
    pub fn parse(text: &str) -> Option<Version> {
        let mut parts = text.split('.').map(|p| {
            let digits = !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit());
            digits.then(|| p.parse().ok()).flatten()
        });
        let version = [parts.next()??, parts.next()??, parts.next()??];
        parts.next().is_none().then_some(Version(version))
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let [a, b, c] = self.0;
        write!(f, "{a}.{b}.{c}")
    }
}

/// The file as published: the signed text and its signature together, so they can't come from different releases.
#[derive(Serialize, Deserialize)]
struct Envelope {
    signed: String,
    signature: String,
}

#[derive(Deserialize)]
struct Manifest {
    format: u32,
    app: String,
    version: String,
    files: Vec<File>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct File {
    pub platform: String,
    /// The lowest Windows build it runs on.
    #[serde(default)]
    pub min_os: u32,
    pub name: String,
    pub size: u64,
    pub sha256: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Release {
    pub version: Version,
    pub file: File,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rejected {
    /// Not an update file, or not signed by one of our keys. A Wi-Fi sign-in page ends up here too.
    NotSigned,
    /// Properly signed, but for another app, in a newer format, or with an unusable field.
    NotForUs,
}

/// The release in `text`, if one of `keys` signed it for `app`. Whether it is newer is the caller's question.
/// `None`: signed and for us, but without a file for this PC.
pub fn open(text: &str, keys: &[&str], app: &str, os_build: u32) -> Result<Option<Release>, Rejected> {
    let envelope: Envelope = serde_json::from_str(text).map_err(|_| Rejected::NotSigned)?;
    let signature = Signature::decode(&envelope.signature).map_err(|_| Rejected::NotSigned)?;
    let signed = keys.iter().filter_map(|k| PublicKey::from_base64(k).ok()).any(|k| {
        // `false`: no legacy signatures.
        k.verify(envelope.signed.as_bytes(), &signature, false).is_ok()
    });
    if !signed {
        return Err(Rejected::NotSigned);
    }
    let manifest: Manifest = serde_json::from_str(&envelope.signed).map_err(|_| Rejected::NotForUs)?;
    let version = Version::parse(&manifest.version).ok_or(Rejected::NotForUs)?;
    if manifest.app != app || manifest.format > FORMAT {
        return Err(Rejected::NotForUs);
    }
    let Some(file) = manifest.files.into_iter().find(|f| f.platform == PLATFORM && f.min_os <= os_build) else {
        return Ok(None);
    };
    // The name becomes part of a path and an address.
    let plain = |b: u8| b.is_ascii_alphanumeric() || b"-_.".contains(&b);
    let named = file.name.ends_with(".exe") && !file.name.starts_with('.') && file.name.bytes().all(plain);
    let hash = file.sha256.len() == 64 && file.sha256.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
    if !named || !hash {
        return Err(Rejected::NotForUs);
    }
    Ok(Some(Release { version, file }))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use minisign::{KeyAlgorithm, KeyPair};

    pub(crate) const HASH: &str = "d20564e33869caa5423e66c7709805b858c45844ea43022de9feeef329e5713d";

    pub(crate) fn text(app: &str, version: &str) -> String {
        format!(
            r#"{{"format":1,"app":"{app}","version":"{version}","later":true,"files":[
              {{"platform":"linux-x64","name":"a.tar.gz","size":1,"sha256":"{HASH}"}},
              {{"platform":"windows-x64","min_os":26100,"name":"App-Setup.exe","size":9,"sha256":"{HASH}"}}]}}"#
        )
    }

    pub(crate) fn sign(key: &KeyPair, signed: &str) -> String {
        let signature = minisign::sign(None, &key.sk, signed.as_bytes(), None, None).unwrap().into_string();
        serde_json::to_string(&Envelope { signed: signed.into(), signature }).unwrap()
    }

    /// Ed25519: much faster to sign with than minisign's default.
    pub(crate) fn pair() -> (KeyPair, String) {
        pair_of(KeyAlgorithm::Ed25519)
    }

    fn pair_of(algorithm: KeyAlgorithm) -> (KeyPair, String) {
        let key = KeyPair::generate_unencrypted_keypair(algorithm).unwrap();
        let public = key.pk.to_base64();
        (key, public)
    }

    /// If this breaks, a bad update gets installed, or losing the daily key ends updates.
    #[test]
    fn only_our_two_keys_and_our_app_are_believed() {
        let ((daily, daily_pub), (backup, backup_pub), (other, _)) = (pair_of(KeyAlgorithm::SlhDsa), pair(), pair());
        let keys = [daily_pub.as_str(), backup_pub.as_str()];
        let good = text("app", "0.0.3");
        for key in [&daily, &backup] {
            let release = open(&sign(key, &good), &keys, "app", 26200).unwrap().unwrap();
            assert_eq!((release.version.to_string().as_str(), release.file.size), ("0.0.3", 9));
        }
        let changed = sign(&daily, &good).replace("0.0.3", "0.0.4");
        assert_eq!(open(&changed, &keys, "app", 26200), Err(Rejected::NotSigned));
        assert_eq!(open(&sign(&other, &good), &keys, "app", 26200), Err(Rejected::NotSigned));
        assert_eq!(open("<html>Sign in to Wi-Fi</html>", &keys, "app", 26200), Err(Rejected::NotSigned));
        let another = sign(&daily, &text("another", "0.0.3"));
        assert_eq!(open(&another, &keys, "app", 26200), Err(Rejected::NotForUs));
        assert_eq!(open(&sign(&daily, &good), &keys, "app", 22631), Ok(None));
    }

    /// If this breaks, a signed typo could write outside the download folder.
    #[test]
    fn a_file_name_or_hash_that_could_do_harm_is_refused() {
        let (key, public) = pair();
        for (from, to) in [("App-Setup.exe", "..\\\\evil.exe"), ("App-Setup.exe", "a/b.exe"), (HASH, "abc")] {
            let bad = sign(&key, &text("app", "0.0.3").replace(from, to));
            assert_eq!(open(&bad, &[&public], "app", 26200), Err(Rejected::NotForUs), "{to}");
        }
    }

    /// If this breaks, updates stop at 0.0.9 or go backwards.
    #[test]
    fn versions_are_ordered_by_number() {
        let v = |s| Version::parse(s).unwrap();
        assert!(v("0.0.10") > v("0.0.9") && v("0.1.0") > v("0.0.10") && v("1.0.0") > v("0.9.9"));
        for bad in ["1.2", "1.2.3.4", "1.2.3-beta", "+1.2.3", "", "a.b.c", "1..3"] {
            assert_eq!(Version::parse(bad), None, "{bad}");
        }
    }
}
