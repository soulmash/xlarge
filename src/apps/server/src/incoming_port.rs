//! Wires a lead and a ticket into the incoming-mail port the platform owns
//! (ADR 0050). The call lives in this file so `modules.rs` still names each
//! module once.

use std::sync::Arc;

use xlarge_platform::context::Ctx;
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::identity::{self, Role};
use xlarge_platform::inbound::KeptFile;
use xlarge_platform::incoming::{Arrived, OpeningMail};

/// The host calls this from `registry`, once, when it mounts the modules.
pub fn wire() {
    xlarge_platform::incoming::land_leads_with(Arc::new(|ctx, arrived| {
        Box::pin(async move { land_lead(&ctx, arrived).await })
    }));
    xlarge_platform::incoming::land_tickets_with(Arc::new(|ctx, arrived| {
        Box::pin(async move { land_ticket(&ctx, arrived).await })
    }));
    xlarge_platform::incoming::land_openings_with(Arc::new(|ctx, mail| {
        Box::pin(async move { land_opening(&ctx, mail).await })
    }));
    // An attachment on a webhook letter becomes a document (spec 195).
    xlarge_platform::inbound::keep_documents_with(Arc::new(|ctx, kept| {
        Box::pin(async move { keep_document(&ctx, kept).await })
    }));
}

fn cut(text: &str, most: usize) -> String {
    text.trim().chars().take(most).collect()
}

/// A mail becomes a lead in the first stage, from the address it was sent
/// from. The body is the note. The source is `other`, which the pipeline
/// already accepts.
pub async fn land_lead(ctx: &Ctx, arrived: Arrived) -> Result<String> {
    let title = {
        let title = cut(&arrived.subject, 200);
        if title.is_empty() {
            "Mail".to_string()
        } else {
            title
        }
    };
    let contact = arrived
        .from_name
        .as_deref()
        .map(|name| cut(name, 200))
        .filter(|name| !name.is_empty());
    let email = {
        let email = arrived.from_address.trim();
        (!email.is_empty() && email.len() <= 254).then(|| email.to_string())
    };
    let note = {
        let note = cut(&arrived.body, 2000);
        (!note.is_empty()).then_some(note)
    };
    // Under the letter's own id when it was claimed: a letter read again
    // finds its lead there.
    let id = if arrived.record.is_empty() {
        xlarge_platform::ids::new_id()
    } else {
        arrived.record.clone()
    };
    let row = xlarge_module_crm::pipeline::create_under(
        ctx,
        &id,
        xlarge_module_crm::model::NewLead {
            title,
            company: None,
            contact,
            email,
            phone: None,
            source: Some("other".to_string()),
            salesperson: None,
            worth: None,
            likelihood: None,
            priority: None,
            referred_by: None,
            closes_on: None,
            note,
            partner: None,
            stage: None,
        },
    )
    .await?;
    Ok(row.id)
}

/// A mail becomes a ticket for the partner that address already is in the
/// mailbox's own company, or a new customer of that name when that company
/// knows nobody at it: never a partner another company serves.
/// A sender the receiving server did not prove is marked on the
/// ticket for staff to see. The ticket is written under the letter's own id,
/// so a letter read again opens no second one.
pub async fn land_ticket(ctx: &Ctx, arrived: Arrived) -> Result<String> {
    let email = arrived.from_address.trim().to_string();
    if email.is_empty() {
        return Err(AppError::new("mail.incoming_no_address"));
    }
    let company = xlarge_platform::company::write_company(ctx.handle(), None)?;
    let partner =
        match xlarge_module_helpdesk::desk::partner_for_mail(ctx.handle(), &email, &company).await?
        {
            Some(id) => id,
            None => {
                let name = arrived
                    .from_name
                    .as_deref()
                    .map(|name| cut(name, 200))
                    .filter(|name| !name.is_empty())
                    .unwrap_or_else(|| cut(&email, 200));
                xlarge_module_partners::actions::create(
                    ctx.handle(),
                    xlarge_module_partners::model::NewPartner {
                        code: None,
                        name,
                        kind: xlarge_module_partners::model::Kind::Customer,
                        tax_number: None,
                        email: Some(email),
                        phone: None,
                        address: None,
                        city: None,
                        street: None,
                        street_number: None,
                        unit: None,
                        zip: None,
                        country: None,
                        province: None,
                        gln: None,
                        leitweg_id: None,
                        endpoint_scheme: None,
                        endpoint_id: None,
                        latitude: None,
                        longitude: None,
                        parent: None,
                        relation: None,
                    },
                )
                .await?
                .id
            }
        };
    let title = {
        let title = cut(&arrived.subject, 200);
        if title.is_empty() {
            "Mail".to_string()
        } else {
            title
        }
    };
    let body = {
        let body = cut(&arrived.body, 8000);
        (!body.is_empty()).then_some(body)
    };
    let id = if arrived.record.is_empty() {
        xlarge_platform::ids::new_id()
    } else {
        arrived.record.clone()
    };
    xlarge_module_helpdesk::desk::create_from_mail(
        ctx,
        &id,
        xlarge_module_helpdesk::model::NewTicket {
            partner,
            title,
            priority: Some("normal".to_string()),
            body,
        },
        !arrived.sender_proved,
    )
    .await
}

/// A file on an inbound letter becomes a document. The caller is a person
/// when a manager takes the letter. A machine finds the first owner, because
/// a document names a real account. A file a document already holds is not
/// made a second one: a delivery that finishes a letter hands it over again.
async fn keep_document(ctx: &Ctx, kept: KeptFile) -> Result<()> {
    if xlarge_module_documents::documents::holds_file(ctx.handle(), &kept.attachment).await? {
        return Ok(());
    }
    let actor = if ctx.principal().is_system() {
        let owner = identity::list_users(ctx.handle())
            .await?
            .into_iter()
            .find(|user| user.role().ok() == Some(Role::Owner) && user.state == "active")
            .ok_or_else(|| AppError::new("mail.inbound_no_owner"))?;
        ctx.as_scheduled_by(&owner.id).await?
    } else {
        ctx.clone()
    };
    let title = {
        let title = cut(&kept.name, 200);
        if title.is_empty() {
            "attachment".to_string()
        } else {
            title
        }
    };
    let note = {
        let note = cut(&kept.about, 500);
        (!note.is_empty()).then_some(note)
    };
    xlarge_module_documents::documents::register(
        &actor,
        xlarge_module_documents::model::NewDocument {
            title,
            category: None,
            partner: None,
            note,
            reference: None,
            file: Some(kept.attachment),
            review_on: None,
        },
    )
    .await?;
    Ok(())
}

/// A mail to an opening's address becomes an applicant there. The files,
/// the CV among them, are kept by recruitment.
pub async fn land_opening(ctx: &Ctx, mail: OpeningMail) -> Result<String> {
    xlarge_module_recruitment::mail::land(ctx, mail).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use xlarge_platform::context::Ctx;
    use xlarge_platform::db::{Db, TenantId};
    use xlarge_platform::files::Store;
    use xlarge_platform::identity::{self, NewUser, Role};
    use xlarge_platform::incoming::Arrived;
    use xlarge_platform::tenant::{self, NewTenant};

    const PASSWORD: &str = "a long enough password";

    async fn owner() -> Ctx {
        let db = Db::in_memory().await.expect("a database");
        tenant::create(
            &db,
            NewTenant {
                key: "acme".into(),
                name: "Acme".into(),
                timezone: None,
                base_currency: None,
                state: None,
            },
        )
        .await
        .expect("a tenant");
        let handle = db
            .tenant(&TenantId::parse("acme").expect("the key"))
            .await
            .expect("the handle");
        identity::migrate(&handle).await.expect("identity");
        xlarge_module_partners::migrate(&handle)
            .await
            .expect("partners");
        xlarge_module_crm::migrate(&handle).await.expect("crm");
        xlarge_module_helpdesk::migrate(&handle)
            .await
            .expect("helpdesk");
        xlarge_module_crm::seed(&handle).await.expect("stages");
        identity::create_user(
            &handle,
            NewUser {
                email: "owner@acme.test".into(),
                name: "Owner".into(),
                role: Role::Owner,
                password: Some(PASSWORD.into()),
            },
        )
        .await
        .expect("the owner");
        let grant = identity::sign_in(&handle, "owner@acme.test", PASSWORD)
            .await
            .expect("signed in");
        Ctx::open(&db, &Store::in_memory(), "acme", &grant.token)
            .await
            .expect("a context")
    }

    fn arrived(name: &str, email: &str, subject: &str, body: &str) -> Arrived {
        Arrived {
            from_address: email.into(),
            from_name: Some(name.into()),
            subject: subject.into(),
            body: body.into(),
            message_id: "m@example.com".into(),
            record: String::new(),
            sender_proved: true,
        }
    }

    async fn customer(ctx: &Ctx, name: &str, email: &str) -> String {
        xlarge_module_partners::actions::create(
            ctx.handle(),
            serde_json::from_value(
                serde_json::json!({ "name": name, "kind": "customer", "email": email }),
            )
            .expect("a partner"),
        )
        .await
        .expect("the partner")
        .id
    }

    /// A letter is filed under a partner the mailbox's own company serves,
    /// never under one another company serves because the From line names
    /// that partner's address; and a ticket whose sender the receiving server
    /// did not prove says so to staff.
    #[tokio::test]
    async fn a_letter_is_filed_only_under_a_partner_of_its_own_company_and_says_when_unproved() {
        wire();
        let ctx = owner().await;
        // One company: every partner is its own.
        let bea = customer(&ctx, "Bea", "bea@example.com").await;
        let first = land_ticket(
            &ctx,
            arrived("Bea", "bea@example.com", "Door", "It sticks."),
        )
        .await
        .expect("a ticket");
        let first = xlarge_module_helpdesk::desk::ticket(&ctx, &first)
            .await
            .expect("the ticket");
        assert_eq!(first.row.partner, bea);
        assert!(!first.row.sender_unproved, "a proved sender is not marked");

        // A second company, serving Cem: Cem's address names no partner of
        // the mailbox's company.
        ctx.handle()
            .conn()
            .query("CREATE company:south SET name = 'South'")
            .await
            .expect("a second company")
            .check()
            .expect("the company");
        let cem = customer(&ctx, "Cem", "cem@example.com").await;
        ctx.handle()
            .conn()
            .query(
                "CREATE ticket SET company = company:south, code = 'S-1',
                     partner = type::record('partner', $cem), title = 'Old', due_on = '2026-01-01'",
            )
            .bind(("cem", cem.clone()))
            .await
            .expect("a ticket of the south")
            .check()
            .expect("the south's ticket");
        let mut forged = arrived("Cem", "cem@example.com", "Pay me", "New bank details.");
        forged.sender_proved = false;
        let filed = land_ticket(&ctx, forged).await.expect("a ticket");
        let filed = xlarge_module_helpdesk::desk::ticket(&ctx, &filed)
            .await
            .expect("the ticket");
        assert_ne!(
            filed.row.partner, cem,
            "a letter was filed under a partner another company serves"
        );
        assert!(
            filed.row.sender_unproved,
            "an unproved sender is shown to staff"
        );

        // Bea has a ticket in this company, so a letter from her still finds her.
        let again = land_ticket(&ctx, arrived("Bea", "bea@example.com", "Again", "Still."))
            .await
            .expect("a ticket");
        let again = xlarge_module_helpdesk::desk::ticket(&ctx, &again)
            .await
            .expect("the ticket");
        assert_eq!(again.row.partner, bea);
    }

    #[tokio::test]
    async fn a_mail_becomes_a_lead_and_a_ticket() {
        wire();
        assert!(xlarge_platform::incoming::leads_are_wired());
        assert!(xlarge_platform::incoming::tickets_are_wired());
        assert!(xlarge_platform::incoming::openings_are_wired());
        let ctx = owner().await;
        let lead = land_lead(
            &ctx,
            arrived("Ada", "ada@example.com", "A press", "Please call me."),
        )
        .await
        .expect("a lead");
        let mut found = ctx
            .handle()
            .conn()
            .query("SELECT title, email, source, note FROM type::record('crm_lead', $id)")
            .bind(("id", lead))
            .await
            .expect("read");
        let row: Option<serde_json::Value> = found.take(0).expect("a row");
        let row = row.expect("the lead");
        assert_eq!(row["title"], "A press");
        assert_eq!(row["email"], "ada@example.com");
        assert_eq!(row["source"], "other");
        assert_eq!(row["note"], "Please call me.");

        let ticket = land_ticket(
            &ctx,
            arrived(
                "Bea",
                "bea@example.com",
                "The door sticks",
                "It will not close.",
            ),
        )
        .await
        .expect("a ticket");
        let mut found = ctx
            .handle()
            .conn()
            .query(
                "SELECT title, partner.email AS email FROM type::record('ticket', $id);
                 SELECT VALUE body FROM ticket_message WHERE ticket = type::record('ticket', $id);",
            )
            .bind(("id", ticket))
            .await
            .expect("read");
        let row: Option<serde_json::Value> = found.take(0).expect("the ticket");
        let row = row.expect("the ticket row");
        assert_eq!(row["title"], "The door sticks");
        assert_eq!(row["email"], "bea@example.com");
        let bodies: Vec<String> = found.take(1).expect("the thread");
        assert_eq!(bodies, vec!["It will not close.".to_string()]);
    }
}
