//! Tells the editor what this build was made from (`suite_common::build_info`), and puts the HØJT
//! badge in the standalone program's exe on Windows, so the taskbar and Explorer show it instead of
//! the default icon. Only the `amp_standalone` program gets it, not the plugin's library.

use std::process::Command;

fn main() {
    build_info();
    println!("cargo:rerun-if-changed=assets/amp.rc");
    println!("cargo:rerun-if-changed=assets/amp.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        embed_resource::compile_for("assets/amp.rc", ["amp_standalone"], embed_resource::NONE)
            .manifest_optional()
            .unwrap();
    }
}

/// What `git` answers, or nothing when there is no git or no repository.
/// `--no-optional-locks`: `status` must not rewrite the index, which is watched below
fn git(args: &[&str]) -> Option<String> {
    let output = Command::new("git").arg("--no-optional-locks").args(args).output().ok()?;
    output.status.success().then(|| String::from_utf8_lossy(&output.stdout).trim().to_string())
}

fn build_info() {
    // `release.yml` sets it on a tag's build, to the tag
    println!("cargo:rerun-if-env-changed=HOJT_RELEASE_TAG");
    let release_tag = std::env::var("HOJT_RELEASE_TAG").unwrap_or_default();
    let commit = git(&["rev-parse", "--short=7", "HEAD"]).unwrap_or_default();
    // Only tracked files count: a scratch file is not a change to what was built
    let changed = git(&["status", "--porcelain", "--untracked-files=no"])
        .is_some_and(|status| !status.is_empty());
    println!("cargo:rustc-env=HOJT_BUILD_RELEASE_TAG={release_tag}");
    println!("cargo:rustc-env=HOJT_BUILD_COMMIT={commit}");
    println!("cargo:rustc-env=HOJT_BUILD_CHANGED={}", if changed { "1" } else { "" });

    // Asked again when the commit moves, and when a source the amp is built from changes (so
    // "+ changes" is not stale). A path that does not exist would ask on every build
    let branch = git(&["symbolic-ref", "-q", "HEAD"]);
    let watched = ["HEAD", "index", "packed-refs"].into_iter().chain(branch.as_deref());
    for name in watched {
        if let Some(path) = git(&["rev-parse", "--git-path", name]) {
            if std::path::Path::new(&path).exists() {
                println!("cargo:rerun-if-changed={path}");
            }
        }
    }
    for path in ["build.rs", "src", "../../crates", "../../Cargo.toml", "../../Cargo.lock"] {
        println!("cargo:rerun-if-changed={path}");
    }
}
