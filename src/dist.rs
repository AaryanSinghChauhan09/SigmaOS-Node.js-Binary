// SPDX-License-Identifier: GPL-3.0-or-later
//! Official Node.js distribution layout: download URLs, asset names,
//! platforms, and checksum handling.

use crate::resolve::NodeVersion;
use std::fmt;

/// Distribution base URL (nodejs.org release dist).
pub const DIST_BASE: &str = "https://nodejs.org/dist";

/// Target platform triple for prebuilt binaries.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Platform {
    /// Linux x86_64 glibc.
    LinuxX64Gnu,
    /// Linux x86_64 musl.
    LinuxX64Musl,
    /// Linux aarch64 glibc.
    LinuxArm64Gnu,
    /// macOS x86_64.
    DarwinX64,
    /// macOS aarch64.
    DarwinArm64,
    /// Windows x64.
    WinX64,
}

impl Platform {
    /// All supported platforms.
    pub const ALL: &[Platform] = &[
        Self::LinuxX64Gnu,
        Self::LinuxX64Musl,
        Self::LinuxArm64Gnu,
        Self::DarwinX64,
        Self::DarwinArm64,
        Self::WinX64,
    ];

    /// Platform identifier used in official asset names.
    pub fn asset_tag(self) -> &'static str {
        match self {
            Self::LinuxX64Gnu => "linux-x64",
            Self::LinuxX64Musl => "linux-x64-musl",
            Self::LinuxArm64Gnu => "linux-arm64",
            Self::DarwinX64 => "darwin-x64",
            Self::DarwinArm64 => "darwin-arm64",
            Self::WinX64 => "win-x64",
        }
    }

    /// Archive extension for the platform.
    pub fn archive_ext(self) -> &'static str {
        match self {
            Self::WinX64 => ".zip",
            _ => ".tar.xz",
        }
    }
}

impl fmt::Display for Platform {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.asset_tag())
    }
}

/// A downloadable file from a Node.js dist release.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DistFile {
    /// File name inside the release directory.
    pub name: String,
    /// Full download URL.
    pub url: String,
}

/// Computes official-dist URLs for a version+platform pair.
pub struct DistLayout;

impl DistLayout {
    /// Release directory for `version` (`https://nodejs.org/dist/vX.Y.Z`).
    pub fn release_dir(version: &NodeVersion) -> String {
        format!("{DIST_BASE}/{}", version.tag())
    }

    /// Primary binary archive for `platform`.
    /// Official layout: `node-vX.Y.Z-<platform-tag>.<ext>`.
    pub fn archive(version: &NodeVersion, platform: Platform) -> DistFile {
        let name = format!(
            "node-{}-{}{}",
            version.tag(),
            platform.asset_tag(),
            platform.archive_ext()
        );
        DistFile {
            url: format!("{}/{name}", Self::release_dir(version)),
            name,
        }
    }

    /// SHASUMS256.txt for the release.
    pub fn shasums(version: &NodeVersion) -> DistFile {
        DistFile {
            name: "SHASUMS256.txt".into(),
            url: format!("{}/SHASUMS256.txt", Self::release_dir(version)),
        }
    }

    /// Signature file for the archive (for gpg verification).
    pub fn signature(version: &NodeVersion, archive_name: &str) -> DistFile {
        DistFile {
            name: format!("{archive_name}.sig"),
            url: format!("{}/{archive_name}.sig", Self::release_dir(version)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn archive_url_matches_official_layout() {
        let v = NodeVersion::parse("20.11.0").unwrap();
        let f = DistLayout::archive(&v, Platform::LinuxX64Gnu);
        assert_eq!(
            f.url,
            "https://nodejs.org/dist/v20.11.0/node-v20.11.0-linux-x64.tar.xz"
        );
        assert_eq!(f.name, "node-v20.11.0-linux-x64.tar.xz");
    }

    #[test]
    fn musl_and_windows_tags() {
        let v = NodeVersion::parse("22.1.0").unwrap();
        assert!(DistLayout::archive(&v, Platform::LinuxX64Musl)
            .name
            .contains("linux-x64-musl"));
        assert!(DistLayout::archive(&v, Platform::WinX64)
            .name
            .ends_with(".zip"));
    }

    #[test]
    fn shasums_and_sig_urls() {
        let v = NodeVersion::parse("18.19.0").unwrap();
        assert_eq!(
            DistLayout::shasums(&v).url,
            "https://nodejs.org/dist/v18.19.0/SHASUMS256.txt"
        );
        let a = DistLayout::archive(&v, Platform::DarwinArm64);
        assert_eq!(
            DistLayout::signature(&v, &a.name).url,
            format!("{}/{}.sig", DistLayout::release_dir(&v), a.name)
        );
    }
}
