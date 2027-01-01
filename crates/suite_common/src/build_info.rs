//! What this build was made from: a published release, or a commit of the repository.
//!
//! A build script says which (`plugins/amp/build.rs`): `release.yml` sets `HOJT_RELEASE_TAG` on a
//! tag's build, and any other build reads the commit it was made from out of git. The editors show
//! it as a link (`ui::version_link`).

/// The repository on GitHub
pub const REPOSITORY_URL: &str = "https://github.com/FrankDrebin893/hojte-audio";

/// What a build was made from
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BuildInfo {
    /// The version in `Cargo.toml`, `X.Y.Z`. A build from a commit carries the last released one
    pub version: &'static str,
    /// The tag a published release was built from, `vX.Y.Z`; empty for any other build
    pub release_tag: &'static str,
    /// The short hash of the commit it was built from; empty when git had none to give
    pub commit: &'static str,
    /// Whether tracked files had changes that are not in that commit
    pub changed: bool,
}

impl BuildInfo {
    /// The line an editor shows
    pub fn label(&self) -> String {
        if !self.release_tag.is_empty() {
            format!("Release {}", self.release_tag.trim_start_matches('v'))
        } else if self.commit.is_empty() {
            format!("Version {}", self.version)
        } else if self.changed {
            format!("{} · commit {} + changes", self.version, self.commit)
        } else {
            format!("{} · commit {}", self.version, self.commit)
        }
    }

    /// The release's or the commit's page on GitHub; `None` when the build knows neither
    pub fn url(&self) -> Option<String> {
        if !self.release_tag.is_empty() {
            Some(format!("{REPOSITORY_URL}/releases/tag/{}", self.release_tag))
        } else if self.commit.is_empty() {
            None
        } else {
            Some(format!("{REPOSITORY_URL}/commit/{}", self.commit))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const COMMIT: BuildInfo =
        BuildInfo { version: "1.2.0", release_tag: "", commit: "0123abc", changed: false };

    #[test]
    fn a_release_links_its_release_page() {
        let build = BuildInfo { release_tag: "v1.2.0", ..COMMIT };
        assert_eq!(build.label(), "Release 1.2.0");
        assert_eq!(build.url().unwrap(), format!("{REPOSITORY_URL}/releases/tag/v1.2.0"));
    }

    #[test]
    fn any_other_build_links_its_commit() {
        assert_eq!(COMMIT.label(), "1.2.0 · commit 0123abc");
        assert_eq!(COMMIT.url().unwrap(), format!("{REPOSITORY_URL}/commit/0123abc"));
        let changed = BuildInfo { changed: true, ..COMMIT };
        assert_eq!(changed.label(), "1.2.0 · commit 0123abc + changes");
        assert_eq!(changed.url(), COMMIT.url());
    }

    #[test]
    fn a_build_without_git_has_no_link() {
        let build = BuildInfo { commit: "", ..COMMIT };
        assert_eq!(build.label(), "Version 1.2.0");
        assert_eq!(build.url(), None);
    }
}
