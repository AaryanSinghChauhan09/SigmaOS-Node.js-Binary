// SPDX-License-Identifier: GPL-3.0-or-later
//! Local Node.js version store: directory layout, install planning,
//! activation (current symlink), and SHA-256 verification contract.

use crate::dist::{DistFile, DistLayout, Platform};
use crate::resolve::NodeVersion;
use std::fmt;
use std::path::{Path, PathBuf};

/// Store root default (`$XDG_DATA_HOME/sigmaos-node` or `~/.local/share/sigmaos-node`).
pub fn default_root() -> PathBuf {
    if let Some(xdg) = std::env::var_os("XDG_DATA_HOME") {
        return PathBuf::from(xdg).join("sigmaos-node");
    }
    if let Some(home) = std::env::var_os("HOME") {
        return PathBuf::from(home)
            .join(".local")
            .join("share")
            .join("sigmaos-node");
    }
    PathBuf::from("/var/lib/sigmaos-node")
}

/// Store failures.
#[derive(Debug)]
pub enum StoreError {
    /// Underlying I/O failure.
    Io(std::io::Error),
    /// Requested version is not installed.
    NotInstalled(String),
    /// SHA-256 mismatch — refusing activation.
    ChecksumMismatch { expected: String, actual: String },
    /// Platform unsupported for distribution lookup.
    UnsupportedPlatform,
}

impl fmt::Display for StoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(e) => write!(f, "store io: {e}"),
            Self::NotInstalled(v) => write!(f, "node {v} not installed"),
            Self::ChecksumMismatch { expected, actual } => {
                write!(f, "checksum mismatch: expected {expected}, got {actual}")
            }
            Self::UnsupportedPlatform => write!(f, "no prebuilt binary for platform"),
        }
    }
}

impl std::error::Error for StoreError {}

impl From<std::io::Error> for StoreError {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e)
    }
}

/// Everything needed to install one version on one platform.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstallPlan {
    /// Version being installed.
    pub version: NodeVersion,
    /// Target platform.
    pub platform: Platform,
    /// Archive download descriptor.
    pub archive: DistFile,
    /// SHASUMS256.txt descriptor.
    pub shasums: DistFile,
    /// Install destination directory (`<root>/versions/vX.Y.Z`).
    pub dest_dir: PathBuf,
}

/// Filesystem view over the Node.js version store.
pub struct NodeStore {
    root: PathBuf,
}

impl NodeStore {
    /// Store rooted at `root`.
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    /// Store at the platform default root.
    pub fn at_default() -> Self {
        Self::new(default_root())
    }

    /// Store root path.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Directory for a specific installed version.
    pub fn version_dir(&self, v: &NodeVersion) -> PathBuf {
        self.root.join("versions").join(v.tag())
    }

    /// `bin/node` path for an installed version.
    pub fn node_bin(&self, v: &NodeVersion) -> PathBuf {
        self.version_dir(v).join("bin").join("node")
    }

    /// `current` symlink path (points at active version dir).
    pub fn current_link(&self) -> PathBuf {
        self.root.join("current")
    }

    /// List installed versions present on disk (sorted ascending).
    pub fn installed(&self) -> Vec<NodeVersion> {
        let dir = self.root.join("versions");
        let mut out = Vec::new();
        if let Ok(entries) = std::fs::read_dir(&dir) {
            for e in entries.flatten() {
                if let Some(name) = e.file_name().to_str() {
                    if let Ok(v) = NodeVersion::parse(name) {
                        out.push(v);
                    }
                }
            }
        }
        out.sort();
        out
    }

    /// Whether `v` is installed (its `bin/node` exists).
    pub fn is_installed(&self, v: &NodeVersion) -> bool {
        self.node_bin(v).is_file()
    }

    /// Build an install plan; verifies the platform has a prebuilt asset.
    pub fn plan(&self, v: &NodeVersion, platform: Platform) -> Result<InstallPlan, StoreError> {
        let archive = DistLayout::archive(v, platform);
        if archive.name.is_empty() {
            return Err(StoreError::UnsupportedPlatform);
        }
        Ok(InstallPlan {
            version: v.clone(),
            platform,
            shasums: DistLayout::shasums(v),
            archive,
            dest_dir: self.version_dir(v),
        })
    }

    /// Verify a downloaded archive against its expected SHA-256 from
    /// SHASUMS256.txt content. `shasums_text` is the raw file body.
    /// Returns the matched digest on success.
    pub fn verify_checksum(
        archive_name: &str,
        sha256_hex: &str,
        shasums_text: &str,
    ) -> Result<String, StoreError> {
        let expected = shasums_text
            .lines()
            .find_map(|l| {
                let mut it = l.split_whitespace();
                let sum = it.next()?;
                let file = it.next()?;
                (file == archive_name).then(|| sum.to_string())
            })
            .ok_or_else(|| StoreError::ChecksumMismatch {
                expected: "<absent>".into(),
                actual: sha256_hex.into(),
            })?;
        if expected.eq_ignore_ascii_case(sha256_hex) {
            Ok(expected)
        } else {
            Err(StoreError::ChecksumMismatch {
                expected,
                actual: sha256_hex.into(),
            })
        }
    }

    /// Point `current` at `v`'s install dir. Caller must ensure `v` is
    /// installed and checksum-verified. Atomic via rename of a temp symlink.
    pub fn activate(&self, v: &NodeVersion) -> Result<(), StoreError> {
        if !self.is_installed(v) {
            return Err(StoreError::NotInstalled(v.tag()));
        }
        let target = self.current_link();
        let tmp = self.root.join(".current.tmp");
        let _ = std::fs::remove_file(&tmp);
        std::os::unix::fs::symlink(self.version_dir(v), &tmp)?;
        std::fs::rename(&tmp, &target)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layout_paths() {
        let s = NodeStore::new("/data/node");
        let v = NodeVersion::parse("20.11.0").unwrap();
        assert_eq!(
            s.version_dir(&v),
            PathBuf::from("/data/node/versions/v20.11.0")
        );
        assert_eq!(
            s.node_bin(&v),
            PathBuf::from("/data/node/versions/v20.11.0/bin/node")
        );
        assert_eq!(s.current_link(), PathBuf::from("/data/node/current"));
    }

    #[test]
    fn plan_uses_official_assets() {
        let s = NodeStore::new("/data/node");
        let v = NodeVersion::parse("20.11.0").unwrap();
        let p = s.plan(&v, Platform::LinuxX64Gnu).unwrap();
        assert_eq!(p.archive.name, "node-v20.11.0-linux-x64.tar.xz");
        assert_eq!(p.shasums.name, "SHASUMS256.txt");
        assert_eq!(p.dest_dir, s.version_dir(&v));
    }

    #[test]
    fn checksum_verify_accepts_and_rejects() {
        let sums = "abc123  node-v20.11.0-linux-x64.tar.xz\ndef456  other.tar.xz\n";
        assert!(
            NodeStore::verify_checksum("node-v20.11.0-linux-x64.tar.xz", "ABC123", sums).is_ok()
        );
        assert!(
            NodeStore::verify_checksum("node-v20.11.0-linux-x64.tar.xz", "000000", sums).is_err()
        );
        assert!(NodeStore::verify_checksum("missing.tar.xz", "abc", sums).is_err());
    }

    #[test]
    fn installed_listing_sorted() {
        let dir = std::env::temp_dir().join(format!("nodestore-{}", std::process::id()));
        let s = NodeStore::new(&dir);
        for v in ["18.0.0", "20.11.0", "22.1.0"] {
            let d = s.version_dir(&NodeVersion::parse(v).unwrap());
            std::fs::create_dir_all(d.join("bin")).unwrap();
            std::fs::write(d.join("bin/node"), b"x").unwrap();
        }
        let got: Vec<String> = s.installed().iter().map(|v| v.tag()).collect();
        assert_eq!(got, vec!["v18.0.0", "v20.11.0", "v22.1.0"]);
        assert!(s.is_installed(&NodeVersion::parse("20.11.0").unwrap()));
        assert!(!s.is_installed(&NodeVersion::parse("21.0.0").unwrap()));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
