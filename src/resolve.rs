// SPDX-License-Identifier: GPL-3.0-or-later
//! Node.js version resolution from version files and semver-ish specs.

use std::fmt;
use std::path::Path;

/// A parsed Node.js version (`vMAJOR.MINOR.PATCH`).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct NodeVersion {
    /// Major version.
    pub major: u64,
    /// Minor version.
    pub minor: u64,
    /// Patch version.
    pub patch: u64,
}

/// Version resolution errors.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VersionError {
    /// Empty or unparseable version spec.
    InvalidSpec(String),
    /// Version file missing or unreadable.
    MissingFile(String),
    /// `package.json` engines spec unsupported.
    BadEngines(String),
}

impl fmt::Display for VersionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidSpec(s) => write!(f, "invalid version spec: {s:?}"),
            Self::MissingFile(p) => write!(f, "version file not found: {p}"),
            Self::BadEngines(s) => write!(f, "unsupported engines spec: {s:?}"),
        }
    }
}

impl std::error::Error for VersionError {}

impl NodeVersion {
    /// Parse `v20.11.0`, `20.11.0`, or `20` (minor/patch default 0).
    pub fn parse(spec: &str) -> Result<Self, VersionError> {
        let s = spec.trim().trim_start_matches('v').trim();
        let bad = || VersionError::InvalidSpec(spec.to_string());
        let mut it = s.split('.');
        let major = it.next().and_then(|p| p.parse().ok()).ok_or_else(bad)?;
        let minor = match it.next() {
            Some(p) => p.parse().map_err(|_| bad())?,
            None => 0,
        };
        let patch = match it.next() {
            Some(p) => p.parse().map_err(|_| bad())?,
            None => 0,
        };
        if it.next().is_some() {
            return Err(bad());
        }
        Ok(Self {
            major,
            minor,
            patch,
        })
    }

    /// Canonical `vMAJOR.MINOR.PATCH` string.
    pub fn tag(&self) -> String {
        format!("v{}.{}.{}", self.major, self.minor, self.patch)
    }

    /// Resolve an engines-style spec (`>=18`, `^20`, `20.x`, `20`) against
    /// `available` versions, returning the newest match.
    pub fn resolve(spec: &str, available: &[NodeVersion]) -> Result<NodeVersion, VersionError> {
        let s = spec.trim();
        let bad = || VersionError::InvalidSpec(spec.to_string());
        fn strip(p: &str) -> &str {
            p.trim().trim_start_matches(['^', '~', 'v', '=', '>'])
        }
        let mut matches: Vec<&NodeVersion> = Vec::new();
        for v in available {
            let ok = if let Some(rest) = s.strip_prefix(">=") {
                *v >= NodeVersion::parse(rest).map_err(|_| bad())?
            } else if let Some(rest) = s.strip_prefix('^') {
                let base = NodeVersion::parse(rest).map_err(|_| bad())?;
                v.major == base.major && *v >= base
            } else if s.ends_with(".x") || s.ends_with(".*") {
                let base_str = s.trim_end_matches(['x', '*', '.']);
                let base = NodeVersion::parse(base_str).map_err(|_| bad())?;
                // "20.x" pins major; "20.11.x" pins major.minor.
                if base_str.contains('.') {
                    v.major == base.major && v.minor == base.minor
                } else {
                    v.major == base.major
                }
            } else {
                let want = NodeVersion::parse(strip(s)).map_err(|_| bad())?;
                // exact major.minor.patch or prefix (20 == 20.x)
                v.major == want.major
                    && (want.minor == 0 && want.patch == 0
                        || (v.minor == want.minor && (want.patch == 0 || v.patch == want.patch)))
            };
            if ok {
                matches.push(v);
            }
        }
        matches
            .into_iter()
            .max()
            .cloned()
            .ok_or_else(|| VersionError::InvalidSpec(spec.to_string()))
    }
}

/// Which version file supplied a requirement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VersionFile {
    /// `.nvmrc`
    Nvmrc,
    /// `.node-version`
    NodeVersion,
    /// `package.json` `engines.node`
    PackageJson,
}

/// Find the applicable version spec for `dir`, checking `.nvmrc`,
/// `.node-version`, then `package.json` engines, in that order.
pub fn detect(dir: &Path) -> Result<(VersionFile, String), VersionError> {
    for (file, kind) in [
        (".nvmrc", VersionFile::Nvmrc),
        (".node-version", VersionFile::NodeVersion),
    ] {
        let p = dir.join(file);
        if p.is_file() {
            let text = std::fs::read_to_string(&p)
                .map_err(|_| VersionError::MissingFile(p.display().to_string()))?;
            let spec = text.lines().next().unwrap_or("").trim().to_string();
            if !spec.is_empty() {
                return Ok((kind, spec));
            }
        }
    }
    let pkg = dir.join("package.json");
    if pkg.is_file() {
        let text = std::fs::read_to_string(&pkg)
            .map_err(|_| VersionError::MissingFile(pkg.display().to_string()))?;
        if let Some(spec) = extract_engines_node(&text) {
            return Ok((VersionFile::PackageJson, spec));
        }
    }
    Err(VersionError::MissingFile(dir.display().to_string()))
}

/// Minimal extraction of `"engines": { "node": "<spec>" }` without a JSON
/// dependency: scans for `"node"` key followed by a quoted spec.
fn extract_engines_node(text: &str) -> Option<String> {
    let compact: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    let pos = compact.find("\"engines\"")?;
    let tail = &compact[pos..];
    let npos = tail.find("\"node\"")?;
    let after = &tail[npos + 6..];
    let colon = after.find(':')?;
    let rest = after[colon + 1..].trim_start();
    if !rest.starts_with('"') {
        return None;
    }
    let end = rest[1..].find('"')? + 1;
    Some(rest[1..end].to_string())
}

/// Extract `"node"` spec from `package.json` text (public helper for tests
/// and callers that already hold the file contents).
pub fn engines_node_from_package_json(text: &str) -> Option<String> {
    extract_engines_node(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_version_forms() {
        assert_eq!(
            NodeVersion::parse("v20.11.0").unwrap(),
            NodeVersion {
                major: 20,
                minor: 11,
                patch: 0
            }
        );
        assert_eq!(NodeVersion::parse("18").unwrap().minor, 0);
        assert!(NodeVersion::parse("lts/*").is_err());
    }

    #[test]
    fn resolves_newest_matching() {
        let avail = vec![
            NodeVersion::parse("18.0.0").unwrap(),
            NodeVersion::parse("20.11.0").unwrap(),
            NodeVersion::parse("20.11.1").unwrap(),
            NodeVersion::parse("22.1.0").unwrap(),
        ];
        assert_eq!(
            NodeVersion::resolve(">=18", &avail).unwrap(),
            NodeVersion::parse("22.1.0").unwrap()
        );
        assert_eq!(
            NodeVersion::resolve("^20", &avail).unwrap(),
            NodeVersion::parse("20.11.1").unwrap()
        );
        assert_eq!(
            NodeVersion::resolve("20.x", &avail).unwrap(),
            NodeVersion::parse("20.11.1").unwrap()
        );
    }

    #[test]
    fn detect_prefers_nvmrc() {
        let dir = std::env::temp_dir().join(format!("nodejs-bin-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(".nvmrc"), "20.11.0\n").unwrap();
        std::fs::write(dir.join(".node-version"), "18.0.0\n").unwrap();
        let (kind, spec) = detect(&dir).unwrap();
        assert_eq!(kind, VersionFile::Nvmrc);
        assert_eq!(spec, "20.11.0");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn engines_extraction() {
        let pkg = r#"{"name":"x","engines":{"node":">=18"}}"#;
        assert_eq!(engines_node_from_package_json(pkg).as_deref(), Some(">=18"));
        assert_eq!(engines_node_from_package_json("{}").as_deref(), None);
    }
}
