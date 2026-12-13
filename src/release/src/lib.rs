//! The compatibility manifest of a composed build (spec 207).
//!
//! A hosted image is built from the community core, the commercial cloud
//! part and the selected verticals. The manifest names each part by an immutable
//! release tag and the commit that tag resolved to, plus the image digest, so
//! the console and the release gate can point at one exact build. A part
//! named by `main`, `latest`, a branch or without a commit is refused: what is
//! accepted here can be rebuilt bit for bit, and nothing else can.
//!
//! The format, in TOML (the repository's `fixtures/compat-manifest/` holds
//! two whole ones, and `docs/editions.md` describes it in prose):
//!
//! ```toml
//! format = 1
//! [core]                     # required
//! repository = "yerly-tech/xlarge"
//! tag = "v26.11.0"           # vYY.M.PATCH, or vMAJOR.MINOR.PATCH-word.N
//! commit = "<40 hex>"        # the full commit the tag resolved to
//! [cloud]                    # optional: the core-only image has none
//! # repository, tag, commit as above
//! # `[tier]` is the old name of this part; it is read once, with a warning.
//! [[vertical]]               # zero or more, names unique
//! name = "lims"
//! # repository, tag, commit as above
//! [image]                    # optional until the image is built
//! digest = "sha256:<64 hex>"
//! ```
//!
//! Neither server depends on this crate.

pub mod public_scan;
pub mod release_key;
pub mod release_sign;

use std::collections::BTreeSet;
use std::fmt;

use serde::Deserialize;

/// The one format this crate reads.
pub const FORMAT: u32 = 1;

/// A whole, checked manifest. Only `parse` makes one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Manifest {
    pub core: Pin,
    pub cloud: Option<Pin>,
    pub verticals: Vec<Vertical>,
    pub image: Option<Digest>,
    /// What was read but should be written differently next time.
    pub warnings: Vec<Warning>,
}

/// One part of the build: where it comes from, its tag and its commit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pin {
    pub repository: String,
    pub tag: Tag,
    pub commit: Commit,
}

/// A vertical's pin under its name (`lims`, `port`, `clinic`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Vertical {
    pub name: String,
    pub pin: Pin,
}

/// A release tag: `vYY.M.PATCH` (the public calver form), or spec 207's
/// local, unpublished `vMAJOR.MINOR.PATCH-<lowercase word>.<number>` (for
/// example `v0.1.0-core.2`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tag(String);

/// A full 40-character lowercase commit id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Commit(String);

/// An image digest, `sha256:` and 64 lowercase hex.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Digest(String);

impl Tag {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl Commit {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl Digest {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Why a manifest was refused. `part` is `core`, `cloud` or `vertical <name>`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    /// Not TOML, or a field this format does not have (a `branch`, say).
    Unreadable(String),
    Format(u32),
    /// `main`, `latest` or another moving name where a tag belongs.
    Floating {
        part: String,
        value: String,
    },
    NotATag {
        part: String,
        value: String,
    },
    MissingTag {
        part: String,
    },
    MissingCommit {
        part: String,
    },
    NotACommit {
        part: String,
        value: String,
    },
    MissingRepository {
        part: String,
    },
    BadVerticalName(String),
    DuplicateVertical(String),
    /// Both `[cloud]` and its old name `[tier]` name the hosted part.
    BothCloudAndTier,
    NotADigest(String),
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Refusal::Unreadable(why) => write!(f, "the manifest cannot be read: {why}"),
            Refusal::Format(n) => write!(f, "format {n} is not {FORMAT}"),
            Refusal::Floating { part, value } => {
                write!(f, "{part}: `{value}` moves; name an immutable release tag")
            }
            Refusal::NotATag { part, value } => {
                write!(
                    f,
                    "{part}: `{value}` is not a release tag vYY.M.PATCH or vMAJOR.MINOR.PATCH-word.N"
                )
            }
            Refusal::MissingTag { part } => write!(f, "{part}: no tag"),
            Refusal::MissingCommit { part } => write!(f, "{part}: no resolved commit"),
            Refusal::NotACommit { part, value } => {
                write!(f, "{part}: `{value}` is not a full 40-character commit")
            }
            Refusal::MissingRepository { part } => write!(f, "{part}: no repository"),
            Refusal::BadVerticalName(name) => write!(f, "`{name}` is not a vertical name"),
            Refusal::DuplicateVertical(name) => write!(f, "vertical `{name}` is named twice"),
            Refusal::BothCloudAndTier => {
                write!(f, "the hosted part is named twice: `[cloud]` and `[tier]`")
            }
            Refusal::NotADigest(value) => {
                write!(f, "`{value}` is not an image digest sha256:<64 hex>")
            }
        }
    }
}

impl std::error::Error for Refusal {}

/// What the reader accepted but asks the writer to change.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Warning {
    /// `[tier]` was read as the old name of `[cloud]`.
    TierRenamed,
}

impl fmt::Display for Warning {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Warning::TierRenamed => write!(
                f,
                "the hosted part is `[cloud]`; `[tier]` is its old name and is read for one release"
            ),
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawManifest {
    format: u32,
    core: RawPin,
    cloud: Option<RawPin>,
    tier: Option<RawPin>,
    #[serde(default)]
    vertical: Vec<RawVertical>,
    image: Option<RawImage>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawPin {
    repository: Option<String>,
    tag: Option<String>,
    commit: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawVertical {
    name: String,
    repository: Option<String>,
    tag: Option<String>,
    commit: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawImage {
    digest: String,
}

/// Names that move. Refused by name, so the message says why.
const FLOATING: [&str; 7] = [
    "main", "master", "latest", "head", "trunk", "develop", "dev",
];

/// Read and check a manifest. The first refusal found is returned.
pub fn parse(text: &str) -> Result<Manifest, Refusal> {
    let raw: RawManifest = toml::from_str(text).map_err(|e| Refusal::Unreadable(e.to_string()))?;
    if raw.format != FORMAT {
        return Err(Refusal::Format(raw.format));
    }
    let core = pin("core", raw.core.repository, raw.core.tag, raw.core.commit)?;
    let (cloud, warnings) = match (raw.cloud, raw.tier) {
        (Some(_), Some(_)) => return Err(Refusal::BothCloudAndTier),
        (Some(cloud), None) => (Some(cloud), Vec::new()),
        (None, Some(tier)) => (Some(tier), vec![Warning::TierRenamed]),
        (None, None) => (None, Vec::new()),
    };
    for warning in &warnings {
        eprintln!("warning: {warning}");
    }
    let cloud = cloud
        .map(|c| pin("cloud", c.repository, c.tag, c.commit))
        .transpose()?;
    let mut seen = BTreeSet::new();
    let mut verticals = Vec::new();
    for v in raw.vertical {
        let good = !v.name.is_empty()
            && v.name
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
        if !good {
            return Err(Refusal::BadVerticalName(v.name));
        }
        if !seen.insert(v.name.clone()) {
            return Err(Refusal::DuplicateVertical(v.name));
        }
        let part = format!("vertical {}", v.name);
        let pin = pin(&part, v.repository, v.tag, v.commit)?;
        verticals.push(Vertical { name: v.name, pin });
    }
    let image = raw.image.map(|i| digest(i.digest)).transpose()?;
    Ok(Manifest {
        core,
        cloud,
        verticals,
        image,
        warnings,
    })
}

fn pin(
    part: &str,
    repository: Option<String>,
    tag: Option<String>,
    commit: Option<String>,
) -> Result<Pin, Refusal> {
    let part = part.to_string();
    let repository = repository
        .filter(|r| !r.trim().is_empty())
        .ok_or_else(|| Refusal::MissingRepository { part: part.clone() })?;
    let tag = tag
        .filter(|t| !t.is_empty())
        .ok_or_else(|| Refusal::MissingTag { part: part.clone() })?;
    let tag = parse_tag(&part, tag)?;
    let commit = commit
        .filter(|c| !c.is_empty())
        .ok_or_else(|| Refusal::MissingCommit { part: part.clone() })?;
    let full = commit.len() == 40
        && commit
            .chars()
            .all(|c| c.is_ascii_digit() || matches!(c, 'a'..='f'));
    if !full {
        return Err(Refusal::NotACommit {
            part,
            value: commit,
        });
    }
    Ok(Pin {
        repository,
        tag,
        commit: Commit(commit),
    })
}

fn parse_tag(part: &str, value: String) -> Result<Tag, Refusal> {
    let lower = value.to_ascii_lowercase();
    let bare = lower.strip_prefix("refs/heads/").unwrap_or(&lower);
    if FLOATING.contains(&bare) {
        return Err(Refusal::Floating {
            part: part.to_string(),
            value,
        });
    }
    if is_tag(&value) {
        Ok(Tag(value))
    } else {
        Err(Refusal::NotATag {
            part: part.to_string(),
            value,
        })
    }
}

/// Either `vYY.M.PATCH` (the public calver form) or
/// `vMAJOR.MINOR.PATCH-<lowercase word>.<number>` (spec 207's local,
/// unpublished form).
pub fn is_tag(value: &str) -> bool {
    is_calver_tag(value) || is_prerelease_tag(value)
}

/// `vYY.M.PATCH`: digits only, no leading zero in the month or the patch.
fn is_calver_tag(value: &str) -> bool {
    let Some(rest) = value.strip_prefix('v') else {
        return false;
    };
    let parts: Vec<&str> = rest.split('.').collect();
    let [year, month, patch] = parts.as_slice() else {
        return false;
    };
    let digits = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_digit());
    let no_leading_zero = |s: &str| s == "0" || !s.starts_with('0');
    if year.len() != 2 || !digits(year) || !digits(month) || !digits(patch) {
        return false;
    }
    if !no_leading_zero(month) || !no_leading_zero(patch) {
        return false;
    }
    matches!(month.parse::<u8>(), Ok(1..=12))
}

/// `vMAJOR.MINOR.PATCH-<lowercase word>.<number>`: semver's numeric parts
/// without leading zeros, a lowercase word, and a numeric pre-release part.
fn is_prerelease_tag(value: &str) -> bool {
    let Some(rest) = value.strip_prefix('v') else {
        return false;
    };
    let Some((numbers, suffix)) = rest.split_once('-') else {
        return false;
    };
    let Some((word, number)) = suffix.split_once('.') else {
        return false;
    };
    if word.is_empty() || !word.chars().all(|c| c.is_ascii_lowercase()) {
        return false;
    }
    if number.is_empty()
        || !number.chars().all(|c| c.is_ascii_digit())
        || (number.len() > 1 && number.starts_with('0'))
    {
        return false;
    }
    let parts: Vec<&str> = numbers.split('.').collect();
    let [major, minor, patch] = parts.as_slice() else {
        return false;
    };
    let digits = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_digit());
    let no_leading_zero = |s: &str| s == "0" || !s.starts_with('0');
    if !digits(major) || !digits(minor) || !digits(patch) {
        return false;
    }
    no_leading_zero(major) && no_leading_zero(minor) && no_leading_zero(patch)
}

fn digest(value: String) -> Result<Digest, Refusal> {
    let good = value.strip_prefix("sha256:").is_some_and(|hex| {
        hex.len() == 64
            && hex
                .chars()
                .all(|c| c.is_ascii_digit() || matches!(c, 'a'..='f'))
    });
    if good {
        Ok(Digest(value))
    } else {
        Err(Refusal::NotADigest(value))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIXTURE: &str = include_str!("../../../fixtures/compat-manifest/core-cloud-lims.toml");

    fn with(from: &str, to: &str) -> Result<Manifest, Refusal> {
        assert!(FIXTURE.contains(from), "the fixture has `{from}`");
        parse(&FIXTURE.replacen(from, to, 1))
    }

    #[test]
    fn the_fixture_is_a_whole_build() {
        let m = parse(FIXTURE).expect("the fixture is accepted");
        assert_eq!(m.core.tag.as_str(), "v26.11.0");
        assert_eq!(m.cloud.as_ref().map(|c| c.tag.as_str()), Some("v26.11.1"));
        assert_eq!(m.verticals.len(), 1);
        assert_eq!(m.verticals[0].name, "lims");
        assert!(m.image.is_some());
        assert!(m.warnings.is_empty());
    }

    #[test]
    fn a_pre_release_tag_is_read() {
        let m = with(r#"tag = "v26.11.0""#, r#"tag = "v0.1.0-core.2""#)
            .expect("spec 207's local tag is accepted");
        assert_eq!(m.core.tag.as_str(), "v0.1.0-core.2");
    }

    #[test]
    fn the_cloud_part_is_read_and_the_tier_part_warns() {
        let m = with("[cloud]", "[tier]").expect("the old name is still read");
        assert_eq!(m.cloud.as_ref().map(|c| c.tag.as_str()), Some("v26.11.1"));
        assert_eq!(m.warnings, vec![Warning::TierRenamed]);
    }

    #[test]
    fn both_names_for_the_hosted_part_are_refused() {
        let text = FIXTURE.replacen(
            "[cloud]",
            r#"[cloud]
repository = "yerlytech/xlarge-cloud"
tag = "v26.11.1"
commit = "2222222222222222222222222222222222222222"

[tier]"#,
            1,
        );
        assert_eq!(parse(&text), Err(Refusal::BothCloudAndTier));
    }

    #[test]
    fn core_alone_is_a_build() {
        let text = "format = 1\n[core]\nrepository = \"yerly-tech/xlarge\"\n\
                    tag = \"v26.12.3\"\ncommit = \"0123456789abcdef0123456789abcdef01234567\"\n";
        let m = parse(text).expect("core only");
        assert!(m.cloud.is_none() && m.verticals.is_empty() && m.image.is_none());
        assert!(m.warnings.is_empty());
    }

    #[test]
    fn a_moving_name_is_refused() {
        for word in ["main", "latest", "master", "HEAD", "refs/heads/main"] {
            let refused = with("tag = \"v26.11.0\"", &format!("tag = \"{word}\""));
            assert!(
                matches!(refused, Err(Refusal::Floating { ref part, .. }) if part == "core"),
                "{word}: {refused:?}"
            );
        }
    }

    #[test]
    fn a_branch_name_is_refused() {
        for branch in [
            "spec207-round1",
            "release/26.11",
            "feature-x",
            "v0.1.0-core",
            "v0.1.0-core.x",
        ] {
            let refused = with("tag = \"v26.11.1\"", &format!("tag = \"{branch}\""));
            assert!(
                matches!(refused, Err(Refusal::NotATag { ref part, .. }) if part == "cloud"),
                "{branch}: {refused:?}"
            );
        }
    }

    #[test]
    fn a_branch_field_is_refused() {
        let refused = with("tag = \"v26.11.0\"", "branch = \"main\"");
        assert!(
            matches!(refused, Err(Refusal::Unreadable(_))),
            "{refused:?}"
        );
    }

    #[test]
    fn a_missing_commit_is_refused() {
        let refused = with(
            "commit = \"3333333333333333333333333333333333333333\"\n",
            "",
        );
        assert_eq!(
            refused,
            Err(Refusal::MissingCommit {
                part: "vertical lims".into()
            })
        );
    }

    #[test]
    fn a_short_or_upper_commit_is_refused() {
        for commit in [
            "1111111",
            "ABCDEF0123456789ABCDEF0123456789ABCDEF01",
            "main",
        ] {
            let refused = with(
                "commit = \"1111111111111111111111111111111111111111\"",
                &format!("commit = \"{commit}\""),
            );
            assert!(
                matches!(refused, Err(Refusal::NotACommit { .. })),
                "{commit}"
            );
        }
    }

    #[test]
    fn a_missing_tag_or_repository_is_refused() {
        assert!(matches!(
            with("tag = \"v26.11.0\"\n", ""),
            Err(Refusal::MissingTag { .. })
        ));
        assert!(matches!(
            with("repository = \"yerly-tech/xlarge\"\n", ""),
            Err(Refusal::MissingRepository { .. })
        ));
    }

    #[test]
    fn tags_are_calver_or_semver_pre_release() {
        for good in [
            "v26.11.0",
            "v26.1.0",
            "v27.12.14",
            "v00.1.1",
            "v0.1.0-core.2",
            "v0.1.0-lims.0",
            "v0.1.0-split.0",
            "v26.11.0-rc.1",
        ] {
            assert!(is_tag(good), "{good}");
        }
        for bad in [
            "26.11.0",
            "v2026.11.0",
            "v26.13.0",
            "v26.0.1",
            "v26.01.0",
            "v26.11.01",
            "v26.11",
            "v26.11.0.1",
            "v26.11.0-rc1",
            "v0.1.0-core",
            "v0.1.0-core.x",
            "v0.1.0-Core.2",
            "v0.1.0-core.02",
            "v0.1.0-core2.2",
            "v0.1.0-.2",
            "v0.1.0-core.2.3",
            "v0.1.0-core.2-extra",
            "v26.11.x",
            "V26.11.0",
            "",
        ] {
            assert!(!is_tag(bad), "{bad}");
        }
    }

    #[test]
    fn a_vertical_is_named_once() {
        let twice = format!(
            "{FIXTURE}\n[[vertical]]\nname = \"lims\"\nrepository = \"yerlytech/xlarge-lims\"\n\
             tag = \"v26.11.1\"\ncommit = \"5555555555555555555555555555555555555555\"\n"
        );
        assert_eq!(
            parse(&twice),
            Err(Refusal::DuplicateVertical("lims".into()))
        );
    }

    #[test]
    fn the_digest_is_sha256() {
        let refused = with("digest = \"sha256:", "digest = \"md5:");
        assert!(matches!(refused, Err(Refusal::NotADigest(_))));
    }

    #[test]
    fn another_format_is_refused() {
        assert_eq!(with("format = 1", "format = 2"), Err(Refusal::Format(2)));
    }
}
