//! Whether a newer Rollscan has been released, asked of Forgejo once a run so the page can
//! say so. Nothing is downloaded or installed: the newer version is installed the way the
//! app was.
use std::time::Duration;

use serde::Serialize;
use serde_json::Value;

const REPO: &str = "https://forgejo.eliottbidault.fr/RollNote/rollscan";
const LATEST_RELEASE: &str =
    "https://forgejo.eliottbidault.fr/api/v1/repos/RollNote/rollscan/releases/latest";
const TIMEOUT: Duration = Duration::from_secs(10);

/// A released version newer than this one, and the page it can be downloaded from.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct NewVersion {
    pub version: String,
    pub url: String,
}

/// `X.Y.Z`, as numbers; None for anything else (a pre-release, a mistyped tag).
fn numbers(version: &str) -> Option<[u64; 3]> {
    let mut parts = version.split('.').map(|part| part.parse::<u64>().ok());
    let numbers = [parts.next()??, parts.next()??, parts.next()??];
    parts.next().is_none().then_some(numbers)
}

/// The release Forgejo answered with (its API's release object), if it is newer than
/// `current`. A pre-release of this app (`1.0.0-rc.1`) comes before its release
/// (`1.0.0`).
pub fn newer_than(current: &str, release: &Value) -> Option<NewVersion> {
    if release["draft"] == true || release["prerelease"] == true {
        return None;
    }
    let tag = release["tag_name"].as_str()?;
    let version = tag.strip_prefix('v').unwrap_or(tag);
    let (core, pre) = match current.split_once('-') {
        Some((core, _)) => (core, true),
        None => (current, false),
    };
    let (released, running) = (numbers(version)?, numbers(core)?);
    if released < running || (released == running && !pre) {
        return None;
    }
    // made here rather than taken from the answer: the page asks the app to open it
    Some(NewVersion {
        version: version.into(),
        url: format!("{REPO}/releases/tag/{tag}"),
    })
}

/// The latest release, as Forgejo's API describes it.
fn latest_release() -> Result<Value, ureq::Error> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(TIMEOUT))
        .user_agent(concat!("rollscan/", env!("CARGO_PKG_VERSION")))
        .build()
        .into();
    agent.get(LATEST_RELEASE).call()?.body_mut().read_json()
}

/// Asks Forgejo whether a version newer than this one is out. Err says why it couldn't
/// tell (no network, Forgejo down).
pub fn check() -> Result<Option<NewVersion>, String> {
    let release = latest_release().map_err(|e| e.to_string())?;
    Ok(newer_than(env!("CARGO_PKG_VERSION"), &release))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn release(tag: &str) -> Value {
        json!({ "tag_name": tag, "draft": false, "prerelease": false })
    }

    #[test]
    fn a_newer_release_is_found_with_its_page() {
        assert_eq!(
            newer_than("0.7.0", &release("v0.8.0")),
            Some(NewVersion {
                version: "0.8.0".into(),
                url: "https://forgejo.eliottbidault.fr/RollNote/rollscan/releases/tag/v0.8.0"
                    .into(),
            })
        );
    }

    #[test]
    fn versions_compare_as_numbers() {
        assert!(newer_than("0.9.0", &release("v0.10.0")).is_some());
        assert!(newer_than("0.7.9", &release("v0.7.10")).is_some());
        assert!(newer_than("0.10.0", &release("v0.9.0")).is_none());
        assert!(newer_than("1.0.0", &release("v0.99.99")).is_none());
    }

    #[test]
    fn the_same_or_an_older_release_is_not_new() {
        assert!(newer_than("0.7.0", &release("v0.7.0")).is_none());
        assert!(newer_than("0.7.0", &release("v0.6.2")).is_none());
    }

    #[test]
    fn a_pre_release_running_is_told_of_its_release_and_of_later_ones() {
        assert!(newer_than("1.0.0-rc.1", &release("v1.0.0")).is_some());
        assert!(newer_than("1.0.0-rc.1", &release("v1.0.1")).is_some());
        assert!(newer_than("1.0.0-rc.1", &release("v0.17.0")).is_none());
    }

    #[test]
    fn drafts_pre_releases_and_odd_tags_are_ignored() {
        let mut draft = release("v0.8.0");
        draft["draft"] = json!(true);
        let mut pre = release("v0.8.0");
        pre["prerelease"] = json!(true);
        for odd in [
            draft,
            pre,
            release("v0.8.0-rc1"),
            release("v0.8"),
            release("latest"),
        ] {
            assert!(newer_than("0.7.0", &odd).is_none(), "{odd}");
        }
        assert!(newer_than("0.7.0", &json!({})).is_none());
    }
}
