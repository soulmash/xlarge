//! What another module may ask of this one, without reading its tables.
//!
//! Contract rule 10: a module that makes a document of its own (`qms`'s
//! annual quality report, spec 102) signs its bytes through here. The
//! signature is esign's own write, done where its signatures are written
//! (`signing`), with the same matrix, password and lock as `esign.sign`.

use xlarge_platform::context::Ctx;
use xlarge_platform::error::Result;

pub use crate::model::{Sign, Signature};

/// Sign these bytes as the document `input` names, for the person signed in
/// to `ctx`. The caller has decided they are the document.
pub async fn sign_bytes(ctx: &Ctx, input: Sign, bytes: &[u8]) -> Result<Signature> {
    crate::signing::sign_bytes(ctx, input, bytes).await
}
