//! The release manifest: what to run, pinned by digest, and which version it is.
//!
//! For this slice the manifest is a file a person puts beside the install
//! command (spec 147, task 3). Task 5 fetches it and checks its signature
//! before anything is pulled.

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::Error;

/// One release: a product version and the three images that make it.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ReleaseManifest {
    /// The product's version, as `just release` tags it.
    pub version: String,
    /// The images this release runs.
    pub images: Images,
}

/// The three images a stack is made of.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Images {
    /// SurrealDB.
    pub database: PinnedImage,
    /// The Yerly XL server.
    pub server: PinnedImage,
    /// Caddy, for TLS and the name in front.
    pub caddy: PinnedImage,
}

/// An image name and the digest it must be run at.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PinnedImage {
    /// The repository, such as `ghcr.io/example/xlarge-server`.
    pub image: String,
    /// `sha256:` and sixty-four hex characters.
    pub digest: String,
}

impl PinnedImage {
    /// The reference a compose file writes: `name@sha256:…`.
    pub fn reference(&self) -> String {
        format!("{}@{}", self.image, self.digest)
    }
}

impl ReleaseManifest {
    /// Read a manifest from text and check its shape.
    pub fn parse(text: &str) -> Result<Self, Error> {
        let manifest: Self = serde_json::from_str(text)?;
        manifest.validate()?;
        Ok(manifest)
    }

    /// Read a manifest from a file and check its shape.
    pub fn from_file(path: &Path) -> Result<Self, Error> {
        let text = std::fs::read_to_string(path).map_err(|source| Error::Io {
            path: path.to_path_buf(),
            source,
        })?;
        Self::parse(&text)
    }

    /// The rules a manifest has to keep before anything is written.
    pub fn validate(&self) -> Result<(), Error> {
        if self.version.trim().is_empty() {
            return Err(Error::Manifest("it names no version".into()));
        }
        for (field, image) in [
            ("database", &self.images.database),
            ("server", &self.images.server),
            ("caddy", &self.images.caddy),
        ] {
            image.validate(field)?;
        }
        Ok(())
    }
}

impl PinnedImage {
    fn validate(&self, field: &str) -> Result<(), Error> {
        if self.image.trim().is_empty() {
            return Err(Error::Manifest(format!("{field} names no image")));
        }
        if self.image.contains('@') {
            return Err(Error::Manifest(format!(
                "{field}'s image already carries a digest; the digest goes in its own field"
            )));
        }
        let last = self.image.rsplit('/').next().unwrap_or_default();
        if last.contains(':') {
            return Err(Error::Manifest(format!(
                "{field}'s image carries a tag; a release pins the digest instead"
            )));
        }
        let Some(hex) = self.digest.strip_prefix("sha256:") else {
            return Err(Error::Manifest(format!(
                "{field}'s digest does not start with sha256:"
            )));
        };
        if hex.len() != 64 || !hex.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return Err(Error::Manifest(format!(
                "{field}'s digest is not sixty-four hex characters"
            )));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOOD: &str = r#"{
        "version": "0.1.0",
        "images": {
            "database": {"image": "surrealdb/surrealdb", "digest": "sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"},
            "server": {"image": "ghcr.io/example/xlarge-server", "digest": "sha256:bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb"},
            "caddy": {"image": "caddy", "digest": "sha256:cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc"}
        }
    }"#;

    #[test]
    fn a_manifest_names_three_digests() {
        let manifest = ReleaseManifest::parse(GOOD).expect("valid");
        assert_eq!(manifest.version, "0.1.0");
        assert_eq!(
            manifest.images.server.reference(),
            format!("ghcr.io/example/xlarge-server@sha256:{}", "b".repeat(64))
        );
    }

    #[test]
    fn a_manifest_without_a_digest_is_refused() {
        let text = GOOD.replace(
            "sha256:cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc",
            "latest",
        );
        assert!(ReleaseManifest::parse(&text).is_err());
    }

    #[test]
    fn a_tag_where_a_repository_belongs_is_refused() {
        let text = GOOD.replace("\"image\": \"caddy\"", "\"image\": \"caddy:2\"");
        assert!(ReleaseManifest::parse(&text).is_err());
    }
}
