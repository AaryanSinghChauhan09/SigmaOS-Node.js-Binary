// SPDX-License-Identifier: GPL-3.0-or-later
//! SigmaOS-Node.js-Binary — Node.js binary distribution manager.
//!
//! Resolves Node.js versions from version files (`.nvmrc`, `.node-version`,
//! `package.json#engines`), plans official-distribution downloads
//! (nodejs.org dist layout), and manages the local version store layout.
//!
//! Principles: single responsibility, fail-fast, secure defaults (SHA-256
//! checksum verification before activation), deterministic tests.
#![forbid(unsafe_code)]

mod dist;
mod resolve;
mod store;

pub use dist::{DistFile, DistLayout, Platform};
pub use resolve::{detect, engines_node_from_package_json, NodeVersion, VersionError, VersionFile};
pub use store::{default_root, InstallPlan, NodeStore, StoreError};
