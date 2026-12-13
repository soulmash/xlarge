//! The mail add-in's look-up (spec 192, group E): a sender's address, and the
//! partner it belongs to. The add-in's manifest names the door action; this is
//! the code behind it.

use serde::{Deserialize, Serialize};
use surrealdb::types::SurrealValue;
use xlarge_platform::error::{AppError, Result};

/// What the add-in sends: the sender's address.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Sender {
    pub email: String,
}

/// What the add-in is shown beside the mail.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Known {
    pub email: String,
    pub found: bool,
    pub partner: Option<Brief>,
}

#[derive(Debug, Clone, Serialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct Brief {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub city: Option<String>,
}

/// Find the partner whose e-mail address is this one, case folded.
pub async fn by_email(handle: &xlarge_platform::db::Handle, sender: &Sender) -> Result<Known> {
    let email = sender.email.trim().to_string();
    if email.is_empty() || !email.contains('@') {
        return Err(AppError::new("partners.addin_bad_email").on_field("email"));
    }
    let mut response = handle
        .conn()
        .query(
            "SELECT record::id(id) AS id, name, kind, city FROM partner
             WHERE string::lowercase(email) = string::lowercase($email)
                OR string::lowercase(string::trim(email)) = string::lowercase($email)
             ORDER BY created_at, id
             LIMIT 1",
        )
        .bind(("email", email.clone()))
        .await
        .map_err(AppError::from)?;
    let partner: Option<Brief> = response.take(0).map_err(AppError::from)?;
    Ok(Known {
        email,
        found: partner.is_some(),
        partner,
    })
}
