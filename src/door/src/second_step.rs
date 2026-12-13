//! The second step at the door (spec 031): a sign-in that has taken its first
//! step, for a product that turns the second on, is shown the screen that
//! asks for its app's code — or sets the app up first — and takes that code
//! here. The product writes its first step (`identity::sign_in_for_a_second_step`,
//! or `identity::sign_in_as_asked` for a product whose people turn it on for
//! themselves, spec 035) and nothing else: the screens, the code and its
//! refusals are the door's, once, for every product.

use axum::http::HeaderMap;
use xlarge_catalog::{Envelope, ServerMessage};
use xlarge_platform::error::AppError;
use xlarge_platform::identity::Principal;
use xlarge_platform::second_step::{self as platform, ENTER, SET_UP};

use crate::http::{Api, ApiError, bearer};
use crate::product;

/// The one action a waiting sign-in may send: the app's code.
pub const ACTION: &str = "auth.second_step";

/// Whether this is one of the two screens and the product keeps apps: it
/// turns the second step on, or lets its people do so (spec 035). A product
/// that does neither serves neither.
pub fn screen_is_served(name: &str) -> bool {
    (name == ENTER || name == SET_UP) && product().sealing_key().is_some()
}

/// Whether this is the second step's own action, for a product that has one.
pub fn is_its(name: &str) -> bool {
    name == ACTION && product().sealing_key().is_some()
}

/// The platform's definition of one of the two screens.
pub(crate) fn text_of(name: &str) -> Option<&'static str> {
    if !screen_is_served(name) {
        return None;
    }
    xlarge_platform::SECOND_STEP_SURFACES
        .iter()
        .find(|(screen, _)| *screen == name)
        .map(|(_, text)| *text)
}

/// The name an app shows the entry under: the product's own, in English,
/// because an app has one name for it whatever language the person reads.
pub(crate) fn issuer() -> String {
    product()
        .dictionary("en")
        .ok()
        .and_then(|words| words["shell.product"].as_str().map(str::to_string))
        .unwrap_or_else(|| "Yerly".to_string())
}

/// One of the two screens, for the waiting sign-in the request carries and
/// for nobody else: setting the app up shows its QR code and link.
pub async fn draw(
    api: &Api,
    headers: &HeaderMap,
    name: &str,
) -> Result<Vec<Envelope<ServerMessage>>, ApiError> {
    let key = product()
        .sealing_key()
        .ok_or_else(|| AppError::not_found("surface.unknown").with("surface", name))?;
    let token =
        bearer(headers).ok_or_else(|| AppError::unauthorized("identity.second_step_ended"))?;
    let tenant = api.served.workspace_of(headers)?;
    let handle = xlarge_platform::context::door(&api.db, tenant.as_str()).await?;
    let mut given = serde_json::Map::new();
    if name == SET_UP {
        let setup = platform::setup(&handle, key, token, &issuer()).await?;
        given.insert(
            "setup".into(),
            serde_json::to_value(setup).map_err(|_| AppError::internal("action.bad_output"))?,
        );
    } else {
        // Asked only to know the sign-in is still waiting.
        platform::is_setting_up(&handle, token).await?;
    }
    crate::http::drawn(api, name, None, &serde_json::json!({}), given).await
}

/// The app's code, taken: a session, or a refusal the door counts against
/// whoever is knocking, as it counts a wrong password.
pub async fn answer(
    api: &Api,
    headers: &HeaderMap,
    input: serde_json::Value,
    client: &str,
) -> Result<serde_json::Value, ApiError> {
    let key = product()
        .sealing_key()
        .ok_or_else(|| crate::not_a_door_action(ACTION))?;
    let tenant = api.served.workspace_of(headers)?;
    let handle = xlarge_platform::context::door(&api.db, tenant.as_str()).await?;
    let now = api.db.clock().now();
    // Counted before the code is compared, and taken back when it is right
    // (spec 080).
    if xlarge_platform::door::attempt(&handle, client, now).await? {
        return Err(AppError::too_many("auth.too_many_attempts")
            .with("minutes", xlarge_platform::door::WINDOW_MINUTES)
            .into());
    }
    let token =
        bearer(headers).ok_or_else(|| AppError::unauthorized("identity.second_step_ended"))?;
    let code = input["code"].as_str().unwrap_or_default();
    let setting_up = platform::is_setting_up(&handle, token)
        .await
        .unwrap_or(false);
    match platform::finish(&handle, key, token, code, now).await {
        Ok(grant) => {
            if let Err(err) = xlarge_platform::door::came_in(&handle, client, now).await {
                tracing::warn!(error = %err, "a right second step was not taken back");
            }
            // Who came in, and that an app was set up: never the code.
            let principal = Principal {
                user: grant.user.id.clone(),
                email: grant.user.email.clone(),
                role: grant.user.role()?,
                session: None,
                kind: "person".into(),
                portal: None,
                guest: None,
                lendings: Vec::new(),
                connector: None,
                modules: grant.user.modules.clone(),
                added: grant.user.added.clone().filter(|added| !added.is_empty()),
                delegation: grant
                    .user
                    .delegation
                    .clone()
                    .filter(|held| xlarge_platform::identity::still_holds(held, now)),
                view_only: false,
                script_grants: None,
            };
            let noted = xlarge_platform::audit::write(
                &handle,
                xlarge_platform::audit::Record {
                    tenant: tenant.as_str(),
                    action: if setting_up {
                        "auth.second_step_set_up"
                    } else {
                        "auth.second_step"
                    },
                    principal: &principal,
                    input: Some(serde_json::json!({})),
                    before: None,
                    after: None,
                    subject: None,
                },
            )
            .await;
            if let Err(err) = noted {
                tracing::error!(error = %err, "a second step could not be written to the chain");
            }
            Ok(serde_json::to_value(grant).map_err(|_| AppError::internal("action.bad_output"))?)
        }
        // Counted already, before it was compared.
        Err(refused) => Err(refused.into()),
    }
}
