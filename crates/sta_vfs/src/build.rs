//! The STA64 version this build is: the one source for everything that shows,
//! records or checks it.

use std::sync::OnceLock;

use semver::Version;

/// What releases up to 1.0.3-alpha called themselves to a mod's manifest.
/// Kept as an accepted version, so that a mod written for them still loads.
pub const FIRST_VERSION: Version = Version::new(0, 1, 0);

/// This build's version: the release workflow's `STA64_RELEASE_VERSION`, else
/// (a development build) the newest release in `CHANGELOG.md` with `+dev`.
pub fn version() -> &'static str {
    static VERSION: OnceLock<String> = OnceLock::new();
    VERSION.get_or_init(|| version_from(option_env!("STA64_RELEASE_VERSION"), include_str!("../../../CHANGELOG.md")))
}

/// [`version`], parsed.
pub fn semver() -> Version {
    Version::parse(version()).unwrap_or(FIRST_VERSION)
}

fn version_from(release: Option<&str>, changelog: &str) -> String {
    if let Some(v) = release.filter(|v| Version::parse(v).is_ok()) {
        return v.to_owned();
    }
    let newest = changelog
        .lines()
        .filter_map(|l| l.strip_prefix("## ")?.split_whitespace().next())
        .find(|v| Version::parse(v).is_ok());
    format!("{}+dev", newest.unwrap_or(env!("CARGO_PKG_VERSION")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_release_is_its_tag_and_a_development_build_the_newest_release() {
        let log = "# Changelog\n\n## 1.4.0-beta.2 (2030-01-01)\n\n## 1.3.0 (2029-01-01)\n";
        assert_eq!(version_from(Some("1.4.0"), log), "1.4.0");
        assert_eq!(version_from(None, log), "1.4.0-beta.2+dev");
        assert_eq!(version_from(Some(""), log), "1.4.0-beta.2+dev");
        assert_eq!(version_from(None, "## Alpha 1.0 (2026-01-01)\n"), concat!(env!("CARGO_PKG_VERSION"), "+dev"));
    }

    #[test]
    fn this_build_reads_its_version_from_the_changelog_or_the_release() {
        let v = Version::parse(version()).unwrap();
        assert!(v >= Version::parse("1.0.3-alpha").unwrap(), "{v}");
    }
}
