//! What a test composes into a workspace (spec 207 step 1.5).
//!
//! A test builds the schema of the modules it exercises, and only those. A
//! community module that `uses` a sector module (sales offers the
//! laboratory's test panels) does not need that module's schema to be built:
//! its own schema names the sector's tables as optional links, and it asks
//! `Ctx::workspace_has` before it reaches one. So a core test builds no sector
//! schema; a test that exercises the sector on purpose — a quote with a test
//! panel, the portal's samples — says so by composing the sector's parts here.
//!
//! A part is a module as the server mounts it: its manifest, then its schema,
//! then what it adds to other modules' tables. `compose` applies every part's
//! schema before any part's extension, the order the server keeps, so an
//! extension never meets a table its owner has not defined yet.
//!
//! ```ignore
//! xlarge_platform::compose::compose(
//!     &handle,
//!     &[
//!         xlarge_platform::part!(xlarge_module_products),
//!         xlarge_platform::part!(xlarge_module_sales),
//!     ],
//! )
//! .await?;
//! ```

use std::future::Future;
use std::pin::Pin;

use crate::db::Handle;
use crate::error::Result;
use crate::manifest::ModuleManifest;

/// One schema step of a module: `migrate` or `extend`.
pub type Step = for<'a> fn(&'a Handle) -> Pin<Box<dyn Future<Output = Result<bool>> + 'a>>;

/// One module as a test composes it. Built by [`part!`](crate::part).
pub struct Part {
    pub manifest: fn() -> Result<ModuleManifest>,
    pub migrate: Step,
    pub extend: Step,
}

/// A module crate as a [`Part`]: `part!(xlarge_module_sales)`. Every module
/// crate has `manifest`, `migrate` and `extend` (module contract).
#[macro_export]
macro_rules! part {
    ($module:ident) => {
        $crate::compose::Part {
            manifest: $module::manifest,
            migrate: |handle| ::std::boxed::Box::pin($module::migrate(handle)),
            extend: |handle| ::std::boxed::Box::pin($module::extend(handle)),
        }
    };
}

/// Build the parts into the workspace: every part's schema in the order
/// given, then every part's extension. Returns the modules' keys, in order.
pub async fn compose(handle: &Handle, parts: &[Part]) -> Result<Vec<String>> {
    let mut keys = Vec::with_capacity(parts.len());
    for part in parts {
        keys.push((part.manifest)()?.key);
        (part.migrate)(handle).await?;
    }
    for part in parts {
        (part.extend)(handle).await?;
    }
    Ok(keys)
}
