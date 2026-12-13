use super::*;

#[test]
fn a_password_verifies_against_its_own_hash_and_nothing_else() {
    let hash = hash_password("correct horse battery staple").expect("hashes");
    assert!(verify_password("correct horse battery staple", &hash));
    assert!(!verify_password("correct horse battery stapl", &hash));
    // Two hashes of one password differ: the salt is doing its work.
    let again = hash_password("correct horse battery staple").expect("hashes");
    assert_ne!(hash, again);
    assert!(hash.starts_with("$argon2id$"), "{hash}");
}

#[test]
fn a_token_is_never_stored_as_itself() {
    let token = random_token();
    assert_eq!(token.len(), 64);
    assert_ne!(digest(&token), token);
    assert_eq!(digest(&token).len(), 64);
    assert_eq!(digest(&token), digest(&token), "the digest is stable");
    assert_ne!(random_token(), random_token());
}

#[test]
fn a_code_is_six_digits_and_moves() {
    let codes: Vec<String> = (0..20).map(|_| six_digits()).collect();
    for code in &codes {
        assert_eq!(code.len(), 6, "{code}");
        assert!(code.chars().all(|c| c.is_ascii_digit()), "{code}");
    }
    assert!(
        codes.iter().collect::<std::collections::HashSet<_>>().len() > 1,
        "twenty codes in a row cannot all be the same"
    );
}

#[test]
fn a_role_that_is_not_a_role_is_refused() {
    assert_eq!("owner".parse::<Role>().expect("a role"), Role::Owner);
    let err = "admin".parse::<Role>().expect_err("not a role");
    assert_eq!(err.code, "identity.unknown_role");
}

#[test]
fn the_machine_is_not_a_person() {
    let system = Principal::system();
    assert!(system.is_system());
    assert!(system.session.is_none());
    assert!(!system.is_person());
    // The operator at the server's own command line is not a person at a
    // keyboard either, but the person-only check lets it through: it holds
    // the machine's authority and has no session to prove itself on.
    let operator = Principal::operator();
    assert!(operator.is_operator());
    assert!(!operator.is_person());
    assert!(operator.session.is_none());
    // Every other kind the platform makes is refused an act that asks a
    // person: only a person, or the command line's operator, can answer
    // the question (security review 2026-11-27, finding 3).
    for kind in [
        "system",
        "public",
        "scheduled",
        "automation",
        "script",
        "guest",
        "agent",
        "stream",
        "portal",
        "app_user",
        "key:Deploy",
    ] {
        let principal = Principal {
            kind: kind.into(),
            ..Principal::system()
        };
        assert!(!principal.is_person(), "{kind}");
    }
    assert!(
        Principal {
            kind: "person".into(),
            ..Principal::system()
        }
        .is_person()
    );
}

#[tokio::test]
async fn the_company_row_of_one_person_is_written_by_many_at_once() -> Result<()> {
    // The shell opens the describe, the bell and presence together, and
    // each writes this person's `company_actor` row. Two writers used to
    // collide, and the request that lost was answered "no session": the
    // browser signed the person straight back out.
    let db = crate::db::Db::in_memory().await?;
    let handle = db.tenant(&crate::db::TenantId::parse("acme")?).await?;
    migrate(&handle).await?;
    let user = create_user(
        &handle,
        NewUser {
            email: "owner@example.com".into(),
            name: "Owner".into(),
            role: Role::Owner,
            password: Some("a long enough password".into()),
        },
    )
    .await?;
    let companies = vec![DEFAULT_COMPANY.to_string()];
    let mut tasks = Vec::new();
    for _ in 0..16 {
        let handle = handle.clone();
        let user = user.id.clone();
        let companies = companies.clone();
        tasks.push(tokio::spawn(async move {
            sync_company_actor(&handle, &user, &companies).await
        }));
    }
    for task in tasks {
        task.await.expect("the write runs")?;
    }
    Ok(())
}
