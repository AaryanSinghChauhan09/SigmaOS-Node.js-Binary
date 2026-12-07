//! sigma-nodejs — Node.js binary distribution manager CLI.
//!
//! Commands:
//!   resolve <dir>                     detect version spec (.nvmrc etc.)
//!   plan <version> <platform>          show install plan
//!   list <store-root>                  list installed versions
//!   verify <archive> <sha256> <sums>   verify checksum against SHASUMS256.txt

use sigmaos_node_js_binary::{
    default_root, detect, NodeStore, NodeVersion, Platform, StoreError, VersionError,
};
use std::path::Path;
use std::process::ExitCode;

fn usage() -> ! {
    eprintln!("usage: sigma-nodejs <command> [args]");
    eprintln!("  resolve <dir>");
    eprintln!("  plan <version> <platform>");
    eprintln!("  list <store-root>");
    eprintln!("  verify <archive-name> <sha256-hex> <shasums-file>");
    std::process::exit(2);
}

fn parse_platform(s: &str) -> Option<Platform> {
    Platform::ALL.iter().copied().find(|p| p.asset_tag() == s)
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(cmd) = args.first() else { usage() };
    match cmd.as_str() {
        "resolve" => {
            let Some(dir) = args.get(1) else { usage() };
            match detect(Path::new(dir)) {
                Ok((kind, spec)) => {
                    println!("{kind:?} {spec}");
                    ExitCode::SUCCESS
                }
                Err(VersionError::MissingFile(_)) => {
                    // Fall back to package.json engines probe already inside detect.
                    eprintln!("no version spec found in {dir}");
                    ExitCode::FAILURE
                }
                Err(e) => {
                    eprintln!("error: {e}");
                    ExitCode::FAILURE
                }
            }
        }
        "plan" => {
            let (Some(vs), Some(ps)) = (args.get(1), args.get(2)) else {
                usage()
            };
            let v = match NodeVersion::parse(vs) {
                Ok(v) => v,
                Err(e) => {
                    eprintln!("error: {e}");
                    return ExitCode::FAILURE;
                }
            };
            let Some(p) = parse_platform(ps) else {
                eprintln!("unknown platform: {ps}");
                return ExitCode::FAILURE;
            };
            let store = NodeStore::at_default();
            match store.plan(&v, p) {
                Ok(plan) => {
                    println!("version: {}", plan.version.tag());
                    println!("platform: {}", plan.platform);
                    println!("archive: {}", plan.archive.url);
                    println!("shasums: {}", plan.shasums.url);
                    println!("dest: {}", plan.dest_dir.display());
                    ExitCode::SUCCESS
                }
                Err(StoreError::UnsupportedPlatform) => {
                    eprintln!("no prebuilt binary for {p}");
                    ExitCode::FAILURE
                }
                Err(e) => {
                    eprintln!("error: {e}");
                    ExitCode::FAILURE
                }
            }
        }
        "list" => {
            let root = args
                .get(1)
                .cloned()
                .unwrap_or_else(|| default_root().display().to_string());
            let store = NodeStore::new(root);
            let installed = store.installed();
            if installed.is_empty() {
                println!("no versions installed under {}", store.root().display());
            }
            for v in installed {
                println!("{}", v.tag());
            }
            ExitCode::SUCCESS
        }
        "verify" => {
            let (Some(name), Some(sum), Some(file)) = (args.get(1), args.get(2), args.get(3))
            else {
                usage()
            };
            let sums = match std::fs::read_to_string(file) {
                Ok(s) => s,
                Err(e) => {
                    eprintln!("error reading {file}: {e}");
                    return ExitCode::FAILURE;
                }
            };
            match NodeStore::verify_checksum(name, sum, &sums) {
                Ok(digest) => {
                    println!("verified: {name} sha256={digest}");
                    ExitCode::SUCCESS
                }
                Err(e) => {
                    eprintln!("error: {e}");
                    ExitCode::FAILURE
                }
            }
        }
        other => {
            eprintln!("unknown command: {other}");
            usage();
        }
    }
}
