//! The page editor on the site host is a person's, never a connector's: a
//! connector's access token is for its own door (spec 036), and the editor is
//! not that door. A page saved from the editor is in the audit chain, like
//! every other write.

use axum::Router;
use tower::ServiceExt;

use super::*;
use crate::http::Api;
use crate::modules;

const SITE: &str = "acme.sites.test";

/// The same server, answering its workspace's site on `acme.sites.test`.
fn site_of(fixture: &Fixture) -> Router {
    crate::walk_helpers::router(Api {
        db: fixture.db.clone(),
        files: fixture.files.clone(),
        registry: modules::registry().expect("a registry"),
        served: crate::workspaces::Served::One(fixture.tenant.clone()),
        turns: crate::workspaces::Turns::default(),
        demo: None,
        sign_up: None,
        client_header: None,
        legal: None,
        site_domain: Some("sites.test".into()),
    })
}

async fn editor(
    site: &Router,
    method: &str,
    path: &str,
    token: Option<&str>,
    form: Option<&str>,
) -> (u16, String) {
    let mut builder = Request::builder()
        .method(method)
        .uri(path)
        .header("host", SITE)
        .header("accept-language", "en");
    if let Some(token) = token {
        builder = builder.header("authorization", format!("Bearer {token}"));
    }
    let body = match form {
        Some(form) => {
            builder = builder.header("content-type", "application/x-www-form-urlencoded");
            Body::from(form.to_string())
        }
        None => Body::empty(),
    };
    let response = site
        .clone()
        .oneshot(builder.body(body).expect("a request"))
        .await
        .expect("a response");
    let status = response.status().as_u16();
    let bytes = axum::body::to_bytes(response.into_body(), 1 << 22)
        .await
        .expect("a body");
    (status, String::from_utf8_lossy(&bytes).into_owned())
}

/// **A connector's token neither opens nor saves the page editor**, though
/// its person may write the website; the person's own session does both, and
/// the save is in the chain with the person's name and no connector.
#[tokio::test]
async fn a_connectors_token_neither_opens_nor_saves_the_page_editor() {
    offered();
    let fixture = ready().await;
    let owner = fixture.owner().await;
    open_it(&fixture, &owner).await;
    let connected = connect(&fixture, &owner).await;
    let (status, page) = call(
        &fixture,
        &owner,
        "website.create",
        json!({ "slug": "about", "title": "About" }),
    )
    .await;
    assert_eq!(status, 200, "{page}");
    let id = page["id"].as_str().expect("a page").to_string();
    let version = page["version"].as_i64().expect("a version");
    let site = site_of(&fixture);
    let path = format!("/edit/{id}");
    let save = |text: &str| {
        format!("version={version}&intent=save&kind_0=heading&text_0={text}&level_0=1")
    };

    let (status, body) = editor(&site, "GET", &path, Some(&connected.access), None).await;
    assert_eq!(status, 404, "a connector's token opens no editor: {body}");
    assert!(!body.contains("Add a block"), "{body}");
    assert!(
        !body.contains(&connected.access),
        "a refusal does not echo the token"
    );

    let (status, body) = editor(
        &site,
        "POST",
        &path,
        Some(&connected.access),
        Some(&save("Taken")),
    )
    .await;
    assert_eq!(status, 404, "a connector's token saves nothing: {body}");
    let in_the_field = format!("{}&session={}", save("Taken"), urlencode(&connected.access));
    let (status, body) = editor(&site, "POST", &path, None, Some(&in_the_field)).await;
    assert_eq!(status, 404, "nor carried in the form: {body}");
    let handle = fixture.db.tenant(&fixture.tenant).await.expect("a handle");
    let stored = xlarge_module_website::actions::blocks_of(&handle, &id)
        .await
        .expect("blocks");
    assert!(stored.is_empty(), "{stored:?}");

    let (status, body) = editor(&site, "GET", &path, Some(&owner), None).await;
    assert_eq!(status, 200, "the person's own session opens it: {body}");
    let (status, body) = editor(&site, "POST", &path, Some(&owner), Some(&save("Welcome"))).await;
    assert_eq!(status, 200, "{body}");
    assert!(body.contains("value=\"Welcome\""), "{body}");
    let chain = xlarge_platform::audit::all(&handle)
        .await
        .expect("the chain");
    let saved = chain
        .iter()
        .find(|entry| entry.action == "website.save_blocks")
        .expect("the save is in the chain");
    assert_eq!(saved.actor, connected.person);
    assert_eq!(saved.subject_id.as_deref(), Some(id.as_str()));
    assert!(saved.connector.is_none(), "{saved:?}");
    assert!(
        xlarge_platform::audit::verify(&handle)
            .await
            .expect("verified")
            .is_whole()
    );
}
