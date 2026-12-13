//! A customer's portal link, and what the portal shows, as they cross the wire.

use serde::{Deserialize, Serialize};
use surrealdb::types::SurrealValue;

/// One link, as the laboratory's list shows it. Never the secret.
#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct Link {
    pub id: String,
    pub partner: String,
    pub partner_name: String,
    /// The member who issued it, by their address. None when the customer
    /// signed up on the site.
    pub issued_by: Option<String>,
    pub issued_at: chrono::DateTime<chrono::Utc>,
    pub expires_at: chrono::DateTime<chrono::Utc>,
    pub withdrawn_at: Option<chrono::DateTime<chrono::Utc>>,
    pub last_opened_at: Option<chrono::DateTime<chrono::Utc>>,
}

/// A link just issued: the one time its secret is shown.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Issued {
    pub partner: String,
    /// The link's own id — not its secret — which the chain names, and the
    /// one it replaced, if there was one.
    pub link: String,
    pub replaced: Option<String>,
    /// What the customer opens: the address of the portal with the secret in
    /// it, to be sent to them. Shown once; this product keeps only its hash,
    /// and the chain keeps neither — `secret_link` is a name the chain hides.
    pub secret_link: String,
    pub secret: String,
    pub expires_at: chrono::DateTime<chrono::Utc>,
}

/// Which customer, as a picker over `partners.list` stores it.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ForPartner {
    pub partner: String,
}

/// A customer opening their link.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Opening {
    pub link: String,
}

/// A portal screen about one sample.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AboutSample {
    #[serde(default)]
    pub sample: Option<String>,
}
