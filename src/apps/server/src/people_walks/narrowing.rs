//! The walks of what a person may see: a hidden tax number, a reader's screens, chosen modules.
#![cfg(test)]

use crate::walk_helpers::*;

/// The staff role does not see a partner's tax number — for a person it
/// is their national identity number — and the others do (spec 023). A
/// manager opening the partner's card is in the chain; a list, and a
/// read that hid the number, are not.
#[tokio::test]
async fn the_staff_role_does_not_see_a_partner_s_tax_number() {
    let server = ready().await;
    let owner = server.owner().await;
    let staff = server.joins(Role::Staff).await;
    let manager = server.joins(Role::Manager).await;
    let (status, made) = server
        .post(
            serde_json::json!({ "surfaceId": "", "action": "partners.create", "context": {
                "name": "Ayse Kaya", "taxNumber": "10000000146"
            } }),
            Some(&owner),
        )
        .await;
    assert_eq!(status, 200, "{made}");
    let id = made["id"].clone();
    let one = serde_json::json!({ "surfaceId": "", "action": "partners.get",
                                  "context": { "id": id } });
    let all = serde_json::json!({ "surfaceId": "", "action": "partners.list",
                                  "context": { "limit": 200 } });
    let chain = || async {
        let handle = server.db.tenant(&server.tenant).await.expect("a handle");
        let mut response = handle
            .conn()
            .query(
                "SELECT actor, after FROM audit WHERE action IN ['partners.get', 'partners.list']",
            )
            .await
            .expect("the chain");
        let entries: Vec<serde_json::Value> = response.take(0).expect("entries");
        entries
    };

    let (status, seen) = server.post(one.clone(), Some(&staff)).await;
    assert_eq!(status, 200, "{seen}");
    assert!(seen["taxNumber"].is_null(), "{seen}");
    assert_eq!(seen["name"], "Ayse Kaya");
    let (_, listed) = server.post(all.clone(), Some(&staff)).await;
    let row = listed["rows"]
        .as_array()
        .expect("rows")
        .iter()
        .find(|row| row["id"] == id)
        .expect("the partner");
    assert!(row["taxNumber"].is_null(), "{row}");
    assert!(chain().await.is_empty(), "a masked read is not recorded");

    let (_, listed) = server.post(all, Some(&manager)).await;
    assert!(listed.to_string().contains("10000000146"));
    assert!(chain().await.is_empty(), "a list is not recorded");
    let (_, seen) = server.post(one, Some(&manager)).await;
    assert_eq!(seen["taxNumber"], "10000000146");
    let entries = chain().await;
    assert_eq!(entries.len(), 1, "{entries:?}");
    let handle = server.db.tenant(&server.tenant).await.expect("a handle");
    let actor = entries[0]["actor"].as_str().expect("an account");
    assert_eq!(
        xlarge_platform::identity::get_by_id(&handle, actor)
            .await
            .expect("the account")
            .email,
        "manager@example.com"
    );
    assert_eq!(entries[0]["after"]["policy"], "partners.tax_number");
    assert!(
        !entries[0].to_string().contains("10000000146"),
        "the chain says it was shown, not what it was"
    );
}

/// A read-only colleague reads a customer's card: its screen is drawn, less
/// the forms and buttons they may not use, where such a screen used to be
/// refused whole for carrying one. A screen that is nothing but a form they
/// may not send is still refused (the phase-3 audit).
#[tokio::test]
async fn a_reader_is_shown_what_they_may_read_without_what_they_may_not_do() {
    let server = ready().await;
    let owner = server.owner().await;
    let (status, partner) = server
        .post(
            serde_json::json!({ "surfaceId": "", "action": "partners.create",
                                "context": { "name": "Well Water Co", "kind": "customer" } }),
            Some(&owner),
        )
        .await;
    assert_eq!(status, 200, "{partner}");
    let staff = server.joins(Role::Staff).await;
    let (status, screen) = server
        .post(
            serde_json::json!({ "surfaceId": "", "action": "screen:partners.partner",
                                "context": { "id": partner["id"] } }),
            Some(&staff),
        )
        .await;
    assert_eq!(status, 200, "{screen}");
    let drawn = screen.to_string();
    // The card, which is what the screen reads.
    assert!(
        drawn.contains("Well Water Co"),
        "the customer is not on it: {drawn}"
    );
    // Quoted whole: `partners.archived.` is the card's state, not a button.
    for write in ["\"partners.archive\"", "\"partners.fill_from_company\""] {
        assert!(
            !drawn.contains(write),
            "{write} was offered to a reader: {drawn}"
        );
    }
    // The owner still has them.
    let (status, screen) = server
        .post(
            serde_json::json!({ "surfaceId": "", "action": "screen:partners.partner",
                                "context": { "id": partner["id"] } }),
            Some(&owner),
        )
        .await;
    assert_eq!(status, 200, "{screen}");
    assert!(screen.to_string().contains("\"partners.archive\""));

    let (status, refused) = server
        .post(server.action("screen:partners.form"), Some(&staff))
        .await;
    assert_eq!(status, 403, "{refused}");
}

/// A person narrowed to chosen modules (spec 037) opens those and nothing
/// else, at every door, from the next call of the session they already
/// hold: an action, a screen, the menu, an export, a file of a closed
/// module's record. The explainer says what the door does, module by
/// module; the leaders are never narrowed, and a manager narrows nobody
/// above or beside them.
#[tokio::test]
async fn a_narrowed_person_opens_the_chosen_modules_at_every_door() {
    let server = ready().await;
    let owner = server.owner().await;
    let operator = server.joins(Role::Operator).await;
    let manager = server.joins(Role::Manager).await;

    // A document with a file, before the narrowing: documents will close.
    let (_, attached) = server
        .send_json(an_upload(&owner, "procedure.pdf", None))
        .await;
    let file = attached["id"].as_str().expect("an id").to_string();
    let (status, document) = server
        .post(
            serde_json::json!({ "surfaceId": "", "action": "documents.register",
                                "context": { "title": "Procedure", "file": file } }),
            Some(&owner),
        )
        .await;
    assert_eq!(status, 200, "{document}");
    let (status, _) = server
        .get(&format!("/api/v1/files/{file}"), Some(&operator))
        .await;
    assert_eq!(status, 200, "the operator reads it before the narrowing");

    // Leaders are never narrowed, and a manager narrows nobody beside them.
    for (who, token, target) in [
        ("owner narrowing a manager", &owner, "manager@example.com"),
        (
            "manager narrowing a manager",
            &manager,
            "manager@example.com",
        ),
    ] {
        let (status, refused) = server
            .post(
                serde_json::json!({ "surfaceId": "", "action": "identity.set_modules",
                                    "context": { "email": target, "modules": ["products"] } }),
                Some(token),
            )
            .await;
        assert_eq!(status, 400, "{who}: {refused}");
        assert_eq!(
            refused["code"], "identity.leaders_are_not_narrowed",
            "{who}"
        );
    }
    let (status, refused) = server
        .post(
            serde_json::json!({ "surfaceId": "", "action": "identity.set_modules",
                                "context": { "email": "operator@example.com", "modules": ["no_such"] } }),
            Some(&manager),
        )
        .await;
    assert_eq!(status, 400, "{refused}");
    assert_eq!(refused["code"], "identity.no_such_module");

    let (status, narrowed) = server
        .post(
            serde_json::json!({ "surfaceId": "", "action": "identity.set_modules",
                                "context": { "email": "operator@example.com",
                                             "modules": ["products", "stock"] } }),
            Some(&manager),
        )
        .await;
    assert_eq!(status, 200, "{narrowed}");

    // The same session, at its next call.
    let (status, _) = server
        .post(server.action("products.list"), Some(&operator))
        .await;
    assert_eq!(status, 200);
    let (status, refused) = server
        .post(server.action("partners.list"), Some(&operator))
        .await;
    assert_eq!(status, 403, "{refused}");
    assert_eq!(refused["code"], "entitlement.not_for_this_person");
    let (status, refused) = server
        .post(server.action("screen:partners.list"), Some(&operator))
        .await;
    assert_eq!(status, 403, "{refused}");
    let (status, refused) = server
        .get("/api/v1/export/partners.list?shape=csv", Some(&operator))
        .await;
    assert_eq!(status, 403, "{refused}");
    let (status, refused) = server
        .get(&format!("/api/v1/files/{file}"), Some(&operator))
        .await;
    assert_eq!(status, 403, "{refused}");
    assert_eq!(refused["code"], "entitlement.not_for_this_person");
    // A file that names no record yet, whoever told them its id: not
    // theirs, unless they put it there or it is the workspace's picture.
    let (_, stray) = server.send_json(an_upload(&owner, "stray.pdf", None)).await;
    let stray = stray["id"].as_str().expect("an id").to_string();
    let (status, refused) = server
        .get(&format!("/api/v1/files/{stray}"), Some(&operator))
        .await;
    assert_eq!(status, 403, "{refused}");
    let (_, mine) = server
        .send_json(an_upload(&operator, "mine.pdf", None))
        .await;
    let mine = mine["id"].as_str().expect("an id").to_string();
    let (status, _) = server
        .get(&format!("/api/v1/files/{mine}"), Some(&operator))
        .await;
    assert_eq!(status, 200, "their own upload");
    let (status, logo) = server
        .send_json(
            Request::builder()
                .method("POST")
                .uri("/api/v1/files")
                .header("authorization", format!("Bearer {owner}"))
                .header("content-type", "image/png")
                .header("x-file-name", "logo.png")
                .body(Body::from(ONE_PIXEL_PNG.to_vec()))
                .expect("a request"),
        )
        .await;
    assert_eq!(status, 200, "{logo}");
    let (status, branded) = server
        .post(
            serde_json::json!({ "surfaceId": "", "action": "branding.set_logo",
                                "context": { "logo": logo["id"] } }),
            Some(&owner),
        )
        .await;
    assert_eq!(status, 200, "{branded}");
    let (status, _) = server
        .get(
            &format!("/api/v1/files/{}", logo["id"].as_str().expect("an id")),
            Some(&operator),
        )
        .await;
    assert_eq!(status, 200, "the workspace's picture");
    // And no file is linked to a record by a bare id.
    let (status, refused) = server
        .send_json(an_upload(
            &owner,
            "bare.pdf",
            Some(("x-file-about", "12345")),
        ))
        .await;
    assert_eq!(status, 400, "{refused}");
    assert_eq!(refused["code"], "files.about_names_its_record");
    let (status, menu) = server
        .post(server.action("shell.describe"), Some(&operator))
        .await;
    assert_eq!(status, 200, "{menu}");
    let drawn = menu["nav"].to_string();
    assert!(drawn.contains("products."), "{drawn}");
    assert!(!drawn.contains("partners."), "{drawn}");
    assert!(!drawn.contains("documents."), "{drawn}");

    // The explainer says what the door does, for every module.
    let person = narrowed["id"].as_str().expect("an id").to_string();
    let (status, shown) = server
        .post(
            serde_json::json!({ "surfaceId": "", "action": "identity.access",
                                "context": { "id": person } }),
            Some(&manager),
        )
        .await;
    assert_eq!(status, 200, "{shown}");
    let rows = shown["rows"].as_array().expect("rows");
    assert!(rows.len() > 3, "{shown}");
    for row in rows {
        let module = row["module"].as_str().expect("a module");
        let Some(screen) = row["screen"].as_str() else {
            continue;
        };
        let (status, _) = server
            .post(server.action(&format!("screen:{screen}")), Some(&operator))
            .await;
        assert_eq!(
            row["open"] == true,
            status != 403,
            "{module}: the explainer says {} and the door said {status}",
            row["why"]
        );
    }

    // Closed and opened again one module at a time, from its row.
    let (status, _) = server
        .post(
            serde_json::json!({ "surfaceId": "", "action": "identity.open_module",
                                "context": { "id": format!("{person}#partners") } }),
            Some(&manager),
        )
        .await;
    assert_eq!(status, 200);
    let (status, _) = server
        .post(server.action("partners.list"), Some(&operator))
        .await;
    assert_eq!(status, 200, "opened again");
    let (status, widened) = server
        .post(
            serde_json::json!({ "surfaceId": "", "action": "identity.set_modules",
                                "context": { "email": "operator@example.com", "modules": null } }),
            Some(&owner),
        )
        .await;
    assert_eq!(status, 200, "{widened}");
    let (status, _) = server
        .get(&format!("/api/v1/files/{file}"), Some(&operator))
        .await;
    assert_eq!(status, 200, "every module again");
}

/// Closing one module from a workspace's whole set (spec 037, spec 145).
///
/// The browser walk names that module by the label on its row and then
/// expects the person's menu to have lost it. The row stays, under that same
/// label, so the screen can still say why. Every other module of the
/// workspace stays open: a longer list is not a reason to drop the rest.
#[tokio::test]
async fn closing_one_module_of_the_workspace_drops_only_that_entry() {
    let server = ready().await;
    let owner = server.owner().await;
    let operator = server.joins(Role::Operator).await;
    let handle = server.db.tenant(&server.tenant).await.expect("a handle");
    let person = identity::get_user(&handle, "operator@example.com")
        .await
        .expect("the operator");
    assert!(
        person.modules.is_none(),
        "a new operator reaches every module"
    );

    let (status, closed) = server
        .post(
            serde_json::json!({
                "surfaceId": "",
                "action": "identity.close_module",
                "context": { "id": format!("{}#partners", person.id) }
            }),
            Some(&owner),
        )
        .await;
    assert_eq!(status, 200, "{closed}");
    let kept = closed["modules"]
        .as_array()
        .expect("the list that was kept");
    assert!(kept.iter().all(|module| module != "partners"), "{closed}");
    assert!(kept.len() > 20, "the workspace's set, minus one: {closed}");

    let (status, shown) = server
        .post(
            serde_json::json!({
                "surfaceId": "",
                "action": "identity.access",
                "context": { "id": person.id }
            }),
            Some(&owner),
        )
        .await;
    assert_eq!(status, 200, "{shown}");
    let rows = shown["rows"].as_array().expect("rows");
    let partners: Vec<_> = rows
        .iter()
        .filter(|row| row["module"] == "partners")
        .collect();
    assert_eq!(partners.len(), 1, "{shown}");
    assert_eq!(partners[0]["name"], "partners.nav.partners");
    assert_eq!(partners[0]["open"], false);
    assert_eq!(partners[0]["why"], "narrowed_away");
    assert_eq!(partners[0]["mayOpen"], true);
    assert_eq!(
        rows.iter()
            .filter(|row| row["name"] == "partners.nav.partners")
            .count(),
        1,
        "the walk's cell is this module alone: {shown}"
    );
    let away = rows
        .iter()
        .filter(|row| row["why"] == "narrowed_away")
        .count();
    assert_eq!(away, 1, "only the closed module: {shown}");
    let in_workspace = rows
        .iter()
        .filter(|row| row["why"] != "not_in_workspace")
        .count();
    assert_eq!(kept.len() + 1, in_workspace, "{shown}");

    let (status, menu) = server
        .post(server.action("shell.describe"), Some(&operator))
        .await;
    assert_eq!(status, 200, "{menu}");
    let labels: Vec<&str> = menu["nav"]
        .as_array()
        .expect("nav")
        .iter()
        .filter_map(|entry| entry["label"].as_str())
        .collect();
    assert!(!labels.contains(&"partners.nav.partners"), "{labels:?}");
    assert!(
        labels.contains(&"products.nav.products"),
        "the rest of the workspace stays: {labels:?}"
    );
    assert!(
        labels.contains(&"auth.nav.account"),
        "where they are signed in stays: {labels:?}"
    );
}
