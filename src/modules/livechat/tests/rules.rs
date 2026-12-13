//! The rules this module promises, with a test that tries to break each one.

use xlarge_platform::db::{Db, Handle, TenantId};
use xlarge_platform::error::Result;

async fn ready() -> Result<Handle> {
    let db = Db::in_memory().await?;
    let handle = db.tenant(&TenantId::parse("acme")?).await?;
    xlarge_platform::identity::migrate(&handle).await?;
    xlarge_module_livechat::migrate(&handle).await?;
    Ok(handle)
}

#[tokio::test]
async fn a_conversation_written_without_moving_its_version_is_refused() -> Result<()> {
    let handle = ready().await?;
    handle
        .conn()
        .query(
            "CREATE type::record('channel', 'a') SET name = 'Team',
                 created_by = type::record('app_user', 'u');
             CREATE type::record('livechat_conversation', 'a') SET
                 channel = type::record('channel', 'a'), token_hash = $hash,
                 state = 'open';",
        )
        .bind(("hash", "0".repeat(64)))
        .await
        .map_err(xlarge_platform::error::AppError::from)?
        .check()
        .map_err(xlarge_platform::error::AppError::from)?;
    let refused = handle
        .conn()
        .query(
            "UPDATE type::record('livechat_conversation', 'a')
                 SET state = 'closed'",
        )
        .await
        .map_err(xlarge_platform::error::AppError::from)?
        .check();
    assert!(
        refused.is_err(),
        "a write that skips the version must be refused"
    );
    Ok(())
}

#[tokio::test]
async fn every_screen_this_module_ships_is_drawable() -> Result<()> {
    for (name, text) in xlarge_module_livechat::SURFACES {
        let def = xlarge_catalog::SurfaceDef::parse(text).expect("parses");
        assert_eq!(def.surface, name);
        def.validate().unwrap_or_else(|err| panic!("{name}: {err}"));
    }
    Ok(())
}
