//! What the platform publishes about accounts: who can sign in, and nothing
//! more.

use xlarge_platform::db::{Db, TenantId};
use xlarge_platform::error::Result;
use xlarge_platform::identity::{self, NewUser, Role, UserState};
use xlarge_platform::page::Page;
use xlarge_platform::published::accounts_that_can_sign_in;

#[tokio::test]
async fn the_published_account_list_says_who_can_sign_in_and_nothing_more() -> Result<()> {
    let db = Db::in_memory().await?;
    let handle = db.tenant(&TenantId::parse("acme")?).await?;
    identity::migrate(&handle).await?;
    let mut emails = Vec::new();
    for n in 0..7 {
        let email = format!("person{n}@acme.test");
        identity::create_user(
            &handle,
            NewUser {
                email: email.clone(),
                name: format!("Person {n}"),
                role: if n == 0 { Role::Owner } else { Role::Staff },
                password: Some("a long enough password".into()),
            },
        )
        .await?;
        emails.push(email);
    }
    identity::set_state(&handle, "person6@acme.test", UserState::Disabled).await?;
    let left_out = identity::get_user(&handle, "person3@acme.test").await?.id;

    // Walked page by page, three at a time.
    let mut seen = Vec::new();
    let mut page = Page {
        cursor: None,
        limit: Some(3),
        query: None,
    };
    let mut ended = false;
    for _ in 0..10 {
        let listing = accounts_that_can_sign_in(&handle, &page, vec![left_out.clone()]).await?;
        assert!(
            listing.next_cursor.is_none() || listing.rows.len() == 3,
            "a page with more after it is full, even with accounts left out"
        );
        for row in &listing.rows {
            let shown = serde_json::to_value(row).expect("serialises");
            let mut keys: Vec<&str> = shown
                .as_object()
                .expect("a row")
                .keys()
                .map(String::as_str)
                .collect();
            keys.sort_unstable();
            assert_eq!(
                keys,
                ["email", "id", "label", "state"],
                "nothing more about an account"
            );
            seen.push(row.email.clone());
        }
        match listing.next_cursor {
            Some(cursor) => page.cursor = Some(cursor),
            None => {
                ended = true;
                break;
            }
        }
    }
    assert!(
        ended,
        "five accounts in pages of three never came to an end"
    );
    let expected: Vec<String> = ["0", "1", "2", "4", "5"]
        .iter()
        .map(|n| format!("person{n}@acme.test"))
        .collect();
    assert_eq!(
        seen, expected,
        "every account that can sign in, by e-mail; not the one left out, not the closed one"
    );
    Ok(())
}
