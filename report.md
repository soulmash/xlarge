# Modules 4: reading report

Modules: campaigns, content_templates, crm, ohs, partners, quality, recall, workplace.

Read at `main` of yerly-tech/xlarge, commit `ded65fa73cc3f01a22df151e1992e71e11c2dc13` (2026-12-30). No product code was changed.

41 findings: 35 have a temporary test that states the right behaviour, was run and fails today; 6 were only read. Each entry says which, and names any part of it that was only read. A few turn on what was intended, and they say so. The temporary tests are quoted here and are not in the repository.

## In short

1. Every campaign mail shows raw `<img ...>` markup, and opens are never counted (test run, high)
2. Merging two leads leaves the WhatsApp conversation on the hidden one (test run, high)
3. An older consent typed in after a withdrawal puts the person back on the mailing list (test run, high)
4. Bounces behind the newest 200 mails are never recorded, so refused addresses are mailed again (test run, high)
5. A lead dragged to another pipeline's stage disappears from the Pipeline figures (test run, high)
6. A second company can never switch its inquiry form on (test run, high)
7. A campaign can be scheduled for after its own expiry, and then never goes (test run, high)
8. Emptying Subject or Category on a ready text, or Worth or Likelihood on a lead, silently keeps the old value (test run, high)
9. A reveal rule without a country, or without a page, is refused (test run, high)
10. A company whose name has a non-ASCII capital is never recognised, so it becomes a new lead each time (test run, high)
11. A lead made from WhatsApp is not offered the leads with the same phone number (test run, high)
12. "Add recipients" and segments leave out customers after the first 5,000 by name (test run, high)
13. An applied activity plan is on nobody's activity list until the lead is opened (test run, high)
14. An SMS campaign sent from an old copy sends and charges, then answers "somebody changed it" (test run, high)
15. A lead is refused "no assignment rule" because another company's rule came first (test run, high)
16. A reader who clicked first is never counted for the subject trial (test run, high)
17. SMS campaigns and İYS evidence stop at 200, and SMS counts at 2,000, without a word (test run, high)
18. A won lead given an existing customer on its card gets no deal (test run, medium)
19. A ready text put away cannot be found or brought back (read only, high)
20. Merging asks for "the other lead's id", which no screen shows (read only, medium)
21. Three stored codes have no words: `bounced`, `mined`, `revealed` (read only, high)
22. A reveal rule cannot be switched off from the screen (read only, medium)
23. A batch's traceability pack mixes in another product's batch with the same code (test run, high)
24. An incident is closed while one of its work orders is still open in another company (test run, high)
25. Two partners cannot be joined when only the newer one has the tax number or the GLN (test run, high)
26. The new partner form has no country, so a foreign customer's tax number is refused (test run, high)
27. Meal marks close at the hour of the company one is working in, not the menu's (test run, high)
28. A partner whose name has capitals outside ASCII is not recognised by its own name (test run, high)
29. An IBAN or a foreign tax number holding a letter of another alphabet panics instead of being refused (test run, high)
30. The mail add-in names an archived partner in place of the one in use (test run, high)
31. Starting an investigation answers with an error although it was started (test run, high)
32. A checklist's runs past the latest 200 are on no screen (test run, high)
33. The photo sent with an incident is shown nowhere (read only, medium)
34. A search for a check point or a checklist looks only in the first 1000 names (test run, high)
35. A join leaves the company with two default addresses (test run, high)
36. A partner that moves keeps its old place on the map (test run, medium)
37. Joining a customer and a supplier leaves only the older one's kind (test run, medium)
38. The map stops at 2000 partners and gives 2000 as their number (test run, high)
39. A month's catering heads and cost leave out everything past 2000 records (test run, high)
40. The daily pass forgets at most twenty packs (test run, high)
41. "I will not eat" is offered after the cut-off and always refused (read only, high)

## Findings: crm, campaigns, content_templates

All line numbers are of main at ded65fa. "RUN" means the test below was added to the module, run together with the other new tests of that module, and failed on the line quoted.

### 1. Every campaign mail shows raw `<img ...>` markup, and opens are never counted

- **Where:** `src/modules/campaigns/src/sending/tracking.rs:48`, `src/platform/src/mail.rs:372`
- **What happens:** A campaign is written as plain text and the outbox sends every mail as `text/plain`. The sending adds an HTML picture tag to the end of the words, so each recipient reads `<img src=".../mail/open?t=..." width="1" ...>` under the letter. No mail program loads a picture from a plain text mail, so an open is never counted, and only a link typed as `href="..."` is made a counted link, which would show as raw markup too.
- **Code:**

```
out.push_str(&format!(
    "<img src=\"{base}/mail/open?t={token}\" width=\"1\" height=\"1\" alt=\"\" \
     style=\"display:none\" />"
));
```

- **Tried to refute:** Looked for an HTML part anywhere on the way out: `deliver` builds one plain part (or a mixed mail with a plain part and files), and no other path sends the outbox. The example text on the screen is plain. Existing tests read the token out of the stored body and never look at what is sent.
- **Fix size:** medium: send an HTML part beside the plain one for a campaign mail and put the pixel and the counted links only there; or, smaller, leave the pixel out of plain mail.
- **Proof:** RUN, in `src/modules/campaigns/tests/rules.rs`:

```rust
#[tokio::test]
async fn tmp4a_a_plain_mail_carries_no_markup() -> Result<()> {
    let db = Db::in_memory()
        .await?
        .with_clock(Clock::fixed("2026-10-14T09:00:00Z").expect("an instant"));
    let handle = workspace(&db, "acme").await?;
    let owner = signed_in(&db, &handle, "acme", "olga@example.com", Role::Owner).await?;
    consents(&owner, &["a@example.com"]).await?;
    sending_on(&owner).await?;
    a_campaign(&owner, "a@example.com", "2026-10-14T08:00").await?;
    sending::send_due(&owner, Limits::default(), 25).await?;
    let bodies = mail_bodies(&handle).await?;
    // The outbox sends every body as text/plain (platform mail.rs, SinglePart::plain).
    assert!(!bodies[0].contains("<img"), "{}", bodies[0]);
    Ok(())
}
```

It failed with:

```
src/modules/campaigns/tests/rules.rs:1534:5:
Dear customer, our new prices.<img src="/mail/open?t=bfa5516b..." width="1" height="1" alt="" style="display:none" />
```

- **Confidence:** high. The stored body is proven by the run; that the mail leaves as plain text is read in the platform.

### 2. Merging two leads leaves the WhatsApp conversation on the hidden one

- **Where:** `src/modules/crm/src/merge.rs:538`, `src/modules/crm/src/inbound/place.rs:166`
- **What happens:** A person writes on WhatsApp and a lead is made. The seller merges it into the older lead. The kept lead shows no message and offers no reply in the window, and every later message from that person is again filed under the lead that was merged away, where nobody looks.
- **Code:**

```
UPDATE crm_activity SET
    lead = type::record('crm_lead', $kept),
    version = version + 1
WHERE lead = type::record('crm_lead', $merged)
  AND company_ref = type::record('company', $company_ref);
```

- **Tried to refute:** The merge moves activities, tags, files and platform activities; nothing in `merge.rs` names `crm_whatsapp_thread` or `crm_whatsapp_message`, and `place_on_thread` answers the thread's own lead without asking `merged_into`. The README lists notes, activities, files and tags as joined and says nothing that leaves the conversation out on purpose. `crm_deal.lead` is not moved either (read only).
- **Fix size:** small to medium: move the thread, its messages and the deal's lead in the merge transaction; decide what happens when both leads have a thread.
- **Proof:** RUN, in `src/modules/crm/tests/whatsapp.rs`:

```rust
#[tokio::test]
async fn tmp4a_a_merged_lead_s_whatsapp_follows_to_the_lead_that_is_kept() -> Result<()> {
    let (ready, system) = opened().await?;
    let older = xlarge_module_crm::pipeline::create(
        &ready.owner,
        serde_json::from_value(serde_json::json!({ "title": "Older mill" })).expect("a lead"),
    )
    .await?;
    let raw = hello("wamid.tmp4a-1");
    assert_eq!(deliver(&ready, &system, &raw, Some(&sign(raw.as_bytes()))).await?.status, 200);
    let mut found = ready
        .handle
        .conn()
        .query("SELECT VALUE record::id(id) FROM crm_lead WHERE source = 'whatsapp'")
        .await
        .map_err(AppError::from)?;
    let other: Vec<String> = found.take(0).map_err(AppError::from)?;
    let kept = xlarge_module_crm::merge::merge(
        &ready.owner,
        xlarge_module_crm::model::MergePair {
            id: older.id.clone(),
            version: older.version,
            other: other[0].clone(),
            other_version: None,
        },
    )
    .await?;
    assert_eq!(kept.row.id, older.id, "the older lead is kept");
    let raw = hello("wamid.tmp4a-2");
    assert_eq!(deliver(&ready, &system, &raw, Some(&sign(raw.as_bytes()))).await?.status, 200);
    let shown = xlarge_module_crm::thread::show(
        &ready.owner,
        serde_json::json!({ "lead": older.id }),
    )
    .await?;
    assert_eq!(
        shown["rows"].as_array().map(Vec::len),
        Some(2),
        "the kept lead shows no message: {shown}"
    );
    Ok(())
}
```

It failed with:

```
src/modules/crm/tests/whatsapp.rs:2365:5:
assertion `left == right` failed: the kept lead shows no message: {... "lead":null, ... "rows":[]}
  left: Some(0)
 right: Some(2)
```

- **Confidence:** high

### 3. An older consent typed in after a withdrawal puts the person back on the mailing list

- **Where:** `src/modules/campaigns/src/sending/consent.rs:116`
- **What happens:** Somebody presses the withdrawal link on 14 October. A colleague then types in a paper form dated 1 October. The withdrawal is wiped and the next campaign goes to that person.
- **Code:**

```
    UPDATE contact_consent SET address = $address, address_hash = $address_hash,
        partner = IF $partner = NONE THEN partner ELSE type::record('partner', $partner) END, given_on = $given,
        how = $how, withdrawn_on = NONE, version = version + 1
        WHERE company = type::record('company', $company)
          AND (address = $address OR address_hash = $address_hash);
};",
```

- **Tried to refute:** The function's own comment says "given again after a withdrawal with its new day", so a consent given again later is meant; the day is never compared with the withdrawal, and the screen says nothing. An existing test records an earlier day after a withdrawal and expects it to stand, but that test is about erasure and the date looks incidental; it would need a new date with the fix.
- **Fix size:** small: refuse (or keep the withdrawal) when `given_on` is before `withdrawn_on`.
- **Proof:** RUN, in `src/modules/campaigns/tests/rules.rs`:

```rust
#[tokio::test]
async fn tmp4a_an_older_consent_does_not_undo_a_withdrawal() -> Result<()> {
    let db = Db::in_memory()
        .await?
        .with_clock(Clock::fixed("2026-10-14T09:00:00Z").expect("an instant"));
    let handle = workspace(&db, "acme").await?;
    let owner = signed_in(&db, &handle, "acme", "olga@example.com", Role::Owner).await?;
    consents(&owner, &["a@example.com"]).await?;
    sending::withdraw(
        &owner,
        xlarge_module_campaigns::model::Withdrawing {
            address: "a@example.com".into(),
        },
    )
    .await?;
    // A paper of 1 October is typed in after the withdrawal of 14 October.
    let _ = sending::record_consent(
        &owner,
        Consenting {
            address: "a@example.com".into(),
            partner: None,
            given_on: "2026-10-01".into(),
            how: "An older paper form".into(),
        },
    )
    .await;
    sending_on(&owner).await?;
    a_campaign(&owner, "a@example.com", "2026-10-14T08:00").await?;
    let sent = sending::send_due(&owner, Limits::default(), 25).await?;
    assert_eq!((sent.queued, sent.skipped), (0, 1), "mailed after withdrawing");
    Ok(())
}
```

It failed with:

```
src/modules/campaigns/tests/rules.rs:1517:5:
assertion `left == right` failed: mailed after withdrawing
  left: (1, 0)
 right: (0, 1)
```

- **Confidence:** high that it happens; medium on the wanted rule for the same day.

### 4. Bounces behind the newest 200 mails are never recorded, so refused addresses are mailed again

- **Where:** `src/modules/campaigns/src/mailing.rs:745`, `src/platform/src/page.rs:31`
- **What happens:** The sweep reads one page of the whole outbox, newest first. It asks for 500 and gets 200, and never asks for the next page. One sending pass can queue 500 mails, so a mail refused for good that has 200 newer mails above it is never marked as a bounce, and the next campaign writes to that address again.
- **Code:**

```
    &xlarge_platform::page::Page {
        cursor: None,
        limit: Some(500),
        query: None,
    },
)
```

- **Tried to refute:** The limit is clamped in the platform, `next_cursor` is not read, and no other code records held mails as bounces. A control run with three recipients instead of 201 passed, so only the distance matters.
- **Fix size:** small: follow the cursor, or read only held and given-up campaign mails not yet recorded.
- **Proof:** RUN, in `src/modules/campaigns/tests/rules.rs`:

```rust
#[tokio::test]
async fn tmp4a_a_held_mail_behind_two_hundred_newer_is_a_bounce() -> Result<()> {
    let db = Db::in_memory()
        .await?
        .with_clock(Clock::fixed("2026-10-14T09:00:00Z").expect("an instant"));
    let handle = workspace(&db, "acme").await?;
    let owner = signed_in(&db, &handle, "acme", "olga@example.com", Role::Owner).await?;
    let all: Vec<String> = (0..201).map(|n| format!("p{n:03}@example.com")).collect();
    let refs: Vec<&str> = all.iter().map(String::as_str).collect();
    handle
        .conn()
        .query(
            "FOR $a IN $all { CREATE contact_consent SET address = $a, given_on = '2026-10-01', how = 'form' };",
        )
        .bind(("all", all.clone()))
        .await?
        .check()?;
    sending_on(&owner).await?;
    a_campaign(&owner, &refs.join("\n"), "2026-10-14T08:00").await?;
    sending::send_due(&owner, Limits::default(), 25).await?;
    // The mail server refused the first address for good.
    handle
        .conn()
        .query("UPDATE mail SET state = 'held', version += 1 WHERE address = 'p000@example.com'")
        .await?
        .check()?;
    sending::send_due(&owner, Limits::default(), 25).await?;
    assert!(
        xlarge_module_campaigns::mailing::hard_bounced(&handle, "p000@example.com").await?,
        "the refused address is not marked"
    );
    Ok(())
}
```

It failed with:

```
src/modules/campaigns/tests/rules.rs:1565:5:
the refused address is not marked
```

- **Confidence:** high

### 5. A lead dragged to another pipeline's stage disappears from the Pipeline figures

- **Where:** `src/modules/crm/src/pipeline/leads.rs:391`, `src/modules/crm/src/pipeline/figures.rs:66`, `src/modules/crm/surfaces/leads.toml:131`
- **What happens:** With a second pipeline (for example Service), the leads board shows its stages as columns too. A lead dropped there is accepted, stays active, and its worth is gone from the Pipeline screen's totals.
- **Code:**

```
stage(handle, &input.stage).await?;
if stage_company(handle, &input.stage).await? != company {
    return Err(AppError::not_found("crm.no_such_stage").on_field("stage"));
}
```

- **Tried to refute:** A deal in the same case is refused with `crm.stage_other_pipeline` (`src/modules/crm/src/deals/moving.rs:35`). For a lead only the company is compared. The figures keep only stages of the Sales pipeline, so the lead is counted nowhere.
- **Fix size:** small: refuse a stage outside the lead's pipeline as deals do, and give the board only those stages.
- **Proof:** RUN, in `src/modules/crm/tests/rules.rs`:

```rust
#[tokio::test]
async fn tmp4a_a_lead_in_another_pipeline_s_stage_is_refused_or_counted() -> Result<()> {
    let world = ready().await?;
    let service = deals::add_pipeline(&world.handle, NewPipeline { name: "Service".into() }).await?;
    let stage = pipeline::add_stage(
        &world.handle,
        NewStage {
            name: "Visit".into(),
            after: None,
            pipeline: Some(service.id),
        },
    )
    .await?;
    let lead = a_lead(&world.seller, "Oven", Some("500"), Some(50)).await?;
    let before = pipeline::pipeline(&world.owner).await?;
    assert_eq!(before.worth, Decimal::from(500));
    // What the board sends when the card is dragged on that column.
    let moved = pipeline::move_to(
        &world.seller,
        Moving {
            id: lead.id.clone(),
            version: lead.version,
            stage: stage.id,
        },
    )
    .await;
    let after = pipeline::pipeline(&world.owner).await?;
    assert_eq!(
        after.worth,
        Decimal::from(500),
        "moved: {}, and the active lead left the figures",
        moved.is_ok()
    );
    Ok(())
}
```

It failed with:

```
src/modules/crm/tests/rules.rs:2696:5:
assertion `left == right` failed: moved: true, and the active lead left the figures
  left: 0
 right: 500
```

- **Confidence:** high

### 6. A second company can never switch its inquiry form on

- **Where:** `src/modules/crm/src/pipeline/form.rs:43`, `src/modules/crm/src/pipeline/form.rs:64`
- **What happens:** The form of a company with no saved row is shown with version 0. Saving creates the row (at version 1), then looks for version 0, answers "somebody changed it" and rolls back. Reloading gives version 0 again, so it fails every time.
- **Code:**

```
"IF array::len(SELECT VALUE id FROM crm_form
     WHERE company_ref = type::record('company', $company)) = 0 {
     CREATE type::record('crm_form', $form_id)
         SET company_ref = type::record('company', $company);
 };
```

- **Tried to refute:** The first company has its row from the seed, so only later companies are hit. The reveal and WhatsApp settings of the same module handle version 0. No other code makes the row for a new company.
- **Fix size:** small: treat version 0 as "no row yet" as the two neighbours do.
- **Proof:** RUN, in `src/modules/crm/tests/company.rs`:

```rust
#[tokio::test]
async fn tmp4a_the_second_company_switches_its_form_on() -> Result<()> {
    let world = ready().await?;
    let read = pipeline::form(world.b.handle()).await?;
    let change = serde_json::from_value(json!({ "id": read.id, "version": read.version, "open": true }))
        .expect("the screen's input");
    let after = pipeline::set_form(world.b.handle(), change).await;
    assert!(matches!(&after, Ok(form) if form.open), "{after:?}");
    Ok(())
}
```

It failed with:

```
src/modules/crm/tests/company.rs:416:5:
Err(AppError { code: "crm.stale", params: {}, field: Some("version"), status: 400 })
```

- **Confidence:** high

### 7. A campaign can be scheduled for after its own expiry, and then never goes

- **Where:** `src/modules/campaigns/src/sending.rs:534`, `src/modules/campaigns/src/sending/dispatch.rs:83`
- **What happens:** A campaign whose content is erased on 1 January is scheduled for 5 January. The screen says Scheduled. The job skips every expired campaign, so it never goes and nobody is told.
- **Code:**

```
let send_at = instant(ctx, &input.send_at)?;
let found = campaign(ctx, &was.id).await?;
if found.recipients.is_empty() {
    return Err(AppError::new("campaigns.nobody_chosen").on_field("sendAt"));
}
step(ctx, &was.id, input.version, "scheduled", Some(send_at)).await?;
```

- **Tried to refute:** Neither `schedule` nor `step` reads `retention_until`. The SMS send does check it (`privacy::current`). The existing expiry test covers only a campaign scheduled before its expiry.
- **Fix size:** small: refuse a sending time at or after the expiry, on the field.
- **Proof:** RUN, in `src/modules/campaigns/tests/rules.rs`:

```rust
#[tokio::test]
async fn tmp4a_a_campaign_after_its_expiry_is_not_scheduled() -> Result<()> {
    let db = Db::in_memory()
        .await?
        .with_clock(Clock::fixed("2026-10-14T09:00:00Z").expect("an instant"));
    let handle = workspace(&db, "acme").await?;
    let owner = signed_in(&db, &handle, "acme", "olga@example.com", Role::Owner).await?;
    // The content is erased on 1 January 2027; the campaign is to go after it.
    let made = a_campaign(&owner, "a@example.com", "2027-01-05T09:00").await;
    assert!(made.is_err(), "scheduled for a time it can never go at");
    Ok(())
}
```

It failed with:

```
src/modules/campaigns/tests/rules.rs:1484:5:
scheduled for a time it can never go at
```

- **Confidence:** high

### 8. Emptying Subject or Category on a ready text, or Worth or Likelihood on a lead, silently keeps the old value

- **Where:** `src/modules/content_templates/src/texts.rs:222`, `src/modules/crm/src/pipeline/leads.rs:340`, `src/apps/web/src/components/detail.tsx:432`
- **What happens:** The person empties the box and saves. The screen sends `null`, the server reads that as "not mentioned", answers success, and the old value comes back. A ready text that once had a subject can therefore never stop being offered as a mail template. The cost of a campaign is built the same way (read only).
- **Code:**

```
SET title = $title ?? title, category = $category ?? category,
    language = $language ?? language, kind = $kind,
    subject = $subject ?? subject,
    body = $body ?? body, version = version + 1
WHERE version = $version RETURN VALUE id);
```

- **Tried to refute:** Contract rule 17 says `null` clears, and the web client says so where it sends it. The other fields of the lead card use the "was it mentioned" form; these do not. For worth and likelihood a refusal would also be right; a silent success is not.
- **Fix size:** small: the same mentioned/cleared pair the neighbouring fields use.
- **Proof:** RUN, in `src/modules/content_templates/tests/rules.rs`:

```rust
#[tokio::test]
async fn tmp4a_an_emptied_subject_and_category_are_empty() -> Result<()> {
    let db = Db::in_memory().await?;
    let handle = workspace(&db, "acme").await?;
    let mia = signed_in(&db, &handle, "acme", "mia@example.com", Role::Manager).await?;
    let made = texts::write(
        &mia,
        Writing {
            subject: Some("Hello {partner.name}".into()),
            ..a_text("partner", "Dear {partner.name}")
        },
    )
    .await?;
    // What the screen sends when the box is emptied: null.
    let change: Writing = serde_json::from_value(serde_json::json!({
        "id": made.id, "version": made.version, "subject": null, "category": null
    }))
    .expect("the screen's own input");
    let after = texts::write(&mia, change).await?;
    assert_eq!((after.subject, after.category), (None, None));
    Ok(())
}
```

It failed with:

```
src/modules/content_templates/tests/rules.rs:292:5:
assertion `left == right` failed
  left: (Some("Hello {partner.name}"), Some("Letters"))
 right: (None, None)
```

- **Second proof, the lead:** RUN, in `src/modules/crm/tests/rules.rs`:

```rust
#[tokio::test]
async fn tmp4a_an_emptied_worth_is_nought() -> Result<()> {
    let world = ready().await?;
    let lead = a_lead(&world.seller, "Oven", Some("500"), Some(50)).await?;
    let after = pipeline::update(
        &world.seller,
        serde_json::from_value(json!({ "id": lead.id, "version": lead.version, "worth": null, "likelihood": null }))
            .expect("the screen's input"),
    )
    .await?;
    assert_eq!((after.worth, after.likelihood), (Decimal::ZERO, 0));
    Ok(())
}
```

It failed with:

```
src/modules/crm/tests/rules.rs:2745:5:
assertion `left == right` failed
  left: (500, 50)
 right: (0, 0)
```

- **Confidence:** high for the ready text, medium for the lead

### 9. A reveal rule without a country, or without a page, is refused

- **Where:** `src/modules/crm/src/reveal.rs:575`, `src/modules/crm/schema.surql:527`
- **What happens:** The schema says an empty country matches every country and an empty page every page, and the form lets either stay empty. Saving such a rule is refused as an invalid value, so a rule for one page and any country cannot be made.
- **Code:**

```
.bind("country", country.unwrap_or_default())
.bind("page", page.unwrap_or_default())
```

- **Tried to refute:** An empty text is written where the schema accepts only NONE or a filled value. Nothing between turns it into NONE.
- **Fix size:** small: bind the option and write `$country ?? NONE`.
- **Proof:** RUN, in `src/modules/crm/tests/outside.rs`:

```rust
#[tokio::test]
async fn tmp4a_a_rule_without_a_country_is_taken() -> Result<()> {
    let _guard = REVEAL_LOCK.lock().await;
    let ready = ready().await?;
    let by_page = ready
        .registry
        .call(&ready.owner, "crm.add_reveal_rule", serde_json::json!({"page": "/pricing"}))
        .await;
    let by_country = ready
        .registry
        .call(&ready.owner, "crm.add_reveal_rule", serde_json::json!({"country": "TR"}))
        .await;
    assert!(by_page.is_ok() && by_country.is_ok(), "{by_page:?} {by_country:?}");
    Ok(())
}
```

It failed with:

```
src/modules/crm/tests/outside.rs:571:5:
Err(AppError { code: "db.invalid_value", ... field: Some("country"), ... }) Err(AppError { code: "db.invalid_value", ... field: Some("page"), ... })
```

- **Confidence:** high

### 10. A company whose name has a non-ASCII capital is never recognised, so it becomes a new lead each time

- **Where:** `src/modules/crm/src/mine.rs:246`, `src/modules/partners/src/published.rs:741`
- **What happens:** Lead mining and visitor reveal first ask whether the company is already known. "Çelik Yapı" is lowered in Rust for ASCII letters only and compared with the database's full lower case, so it never matches. Three page views gave three leads; a repeated mining run would do the same.
- **Code:**

```
string::lowercase(string::trim(title)) = $name
OR (company != NONE AND string::lowercase(string::trim(company)) = $name)
```

- **Tried to refute:** With no e-mail there is no other match. The module's duplicate finder uses `fold_key`, which would work here. The visitor reveal is only reachable as an action today; mining has a screen and uses the same function (the mining run itself was not tested).
- **Fix size:** small: compare `fn::fold_key` with `fold_key` in both places.
- **Proof:** RUN, in `src/modules/crm/tests/outside.rs`:

```rust
#[tokio::test]
async fn tmp4a_a_known_company_with_a_turkish_capital_is_known() -> Result<()> {
    let _guard = REVEAL_LOCK.lock().await;
    let ready = ready().await?;
    xlarge_module_partners::credits::top_up(&ready.handle, 100, None, None).await?;
    // turkish-on-purpose: a capital outside ASCII
    *REVEAL.company.lock().expect("company") = Some(Company {
        name: "Çelik Yapı".into(),
        business: true,
        ..Company::default()
    });
    REVEAL.calls.store(0, Ordering::SeqCst);
    for (action, input) in [
        ("crm.set_reveal", serde_json::json!({"open": true, "version": 0})),
        ("crm.add_reveal_rule", serde_json::json!({"country": "TR", "page": "/"})),
    ] {
        ready.registry.call(&ready.owner, action, input).await?;
    }
    for _ in 0..3 {
        ready
            .registry
            .call(
                &ready.owner,
                "crm.reveal_visitor",
                serde_json::json!({"ip": "93.184.216.77", "page": "/pricing", "country": "TR"}),
            )
            .await?;
    }
    let mut found = ready
        .handle
        .conn()
        .query("RETURN array::len(SELECT VALUE id FROM crm_lead)")
        .await
        .map_err(xlarge_platform::AppError::from)?;
    let leads: Option<i64> = found.take(0).map_err(xlarge_platform::AppError::from)?;
    assert_eq!(leads, Some(1), "one company, three page views");
    Ok(())
}
```

It failed with:

```
src/modules/crm/tests/outside.rs:555:5:
assertion `left == right` failed: one company, three page views
  left: Some(3)
 right: Some(1)
```

- **Confidence:** high

### 11. A lead made from WhatsApp is not offered the leads with the same phone number

- **Where:** `src/modules/crm/src/inbound/write.rs:65`, `src/modules/crm/src/duplicates.rs:132`
- **What happens:** WhatsApp gives the number as digits (905551112233) and the lead keeps it so. Every other lead keeps +905551112233. "Possible duplicates" compares the two as they are, so the same person's earlier leads are not shown.
- **Code:**

```
OR ($phone != '' AND phone != NONE AND phone = $phone)
```

- **Tried to refute:** The README says a lead is offered those that share "its phone as E.164". Nothing in the inbound path adds the plus.
- **Fix size:** small: keep the lead's phone in E.164 on the way in, and put right the rows already there.
- **Proof:** RUN, in `src/modules/crm/tests/whatsapp.rs`:

```rust
#[tokio::test]
async fn tmp4a_a_whatsapp_lead_is_offered_the_leads_with_its_number() -> Result<()> {
    let (ready, system) = opened().await?;
    for title in ["Mill one", "Mill two"] {
        xlarge_module_crm::pipeline::create(
            &ready.owner,
            serde_json::from_value(serde_json::json!({ "title": title, "phone": "+905551112233" }))
                .expect("a lead"),
        )
        .await?;
    }
    let raw = envelope(
        DOOR_PHONE,
        &format!("[{}]", contact("Ada", None, Some("905551112233"))),
        &format!("[{}]", text_message("wamid.tmp4a-3", None, Some("905551112233"), BODY)),
        "[]",
    );
    assert_eq!(deliver(&ready, &system, &raw, Some(&sign(raw.as_bytes()))).await?.status, 200);
    let mut found = ready
        .handle
        .conn()
        .query("SELECT VALUE record::id(id) FROM crm_lead WHERE source = 'whatsapp'")
        .await
        .map_err(AppError::from)?;
    let third: Vec<String> = found.take(0).map_err(AppError::from)?;
    let offered =
        xlarge_module_crm::duplicates::suggestions(ready.owner.handle(), &third[0]).await?;
    assert_eq!(offered.len(), 2, "the two leads with this number are not offered");
    Ok(())
}
```

It failed with:

```
src/modules/crm/tests/whatsapp.rs:2400:5:
assertion `left == right` failed: the two leads with this number are not offered
  left: 0
 right: 2
```

- **Confidence:** high

### 12. "Add recipients" and segments leave out customers after the first 5,000 by name

- **Where:** `src/modules/partners/src/published.rs:547`, `src/modules/campaigns/src/sending.rs:420`
- **What happens:** A workspace with more than 5,000 customers with an address adds "all customers" to a campaign. Those late in the alphabet are left out and nothing says so.
- **Code:**

```
ORDER BY name LIMIT 5000",
```

- **Tried to refute:** No cursor, no count and no message; the campaign shows 5,000 waiting as if that were all.
- **Fix size:** small: read in pages by id until none is left.
- **Proof:** RUN, in `src/modules/campaigns/tests/rules.rs`:

```rust
#[tokio::test]
async fn tmp4a_customers_past_five_thousand_are_added() -> Result<()> {
    let db = Db::in_memory().await?;
    let handle = workspace(&db, "acme").await?;
    let owner = signed_in(&db, &handle, "acme", "olga@example.com", Role::Owner).await?;
    let one = xlarge_module_partners::actions::create(
        &handle,
        serde_json::from_value(serde_json::json!({ "name": "Zed", "kind": "customer", "email": "zed@example.com" }))
            .expect("a partner"),
    )
    .await?;
    handle
        .conn()
        .query(
            "LET $one = (SELECT * OMIT id FROM ONLY type::record('partner', $id));
             FOR $n IN 0..5000 { CREATE partner CONTENT object::extend($one, {
                 name: 'A' + <string>$n, code: 'X' + <string>$n, email: 'a' + <string>$n + '@example.com' }) };",
        )
        .bind(("id", one.id.clone()))
        .await?
        .check()?;
    let made = sending::create(
        &owner,
        NewCampaign {
            title: "All".into(),
            subject: "All".into(),
            body: "All".into(),
            cost: None,
            purpose: "News".into(),
            retention_until: "2027-06-01T00:00".into(),
        },
    )
    .await?;
    let added = sending::add_recipients(
        &owner,
        Adding {
            id: made.row.id,
            kind: Some("customer".into()),
            city: None,
            addresses: None,
            list: None,
            segment: None,
        },
    )
    .await?;
    assert_eq!(added.waiting, 5001);
    Ok(())
}
```

It failed with:

```
src/modules/campaigns/tests/rules.rs:1635:5:
assertion `left == right` failed
  left: 5000
 right: 5001
```

- **Confidence:** high; only large workspaces

### 13. An applied activity plan is on nobody's activity list until the lead is opened

- **Where:** `src/modules/crm/src/plans.rs:673`
- **What happens:** A manager applies a plan and three calls are given to people. The steps are not on their platform activity list (no reminder of today's call) until somebody opens that lead.
- **Code:**

```
"FOR $step IN $steps {
     CREATE crm_activity SET
         company_ref = type::record('company', $company),
         lead = type::record('crm_lead', $lead),
         kind = $step.kind,
         text = $step.text,
```

- **Tried to refute:** `add_activity`, `done_activity` and the stage robot's to-do all call `pipeline::mirror_saved` after writing. `apply` does not, and only opening the lead mirrors it later.
- **Fix size:** small: call `mirror_lead` after the transaction.
- **Proof:** RUN, in `src/modules/crm/tests/plans.rs`:

```rust
#[tokio::test]
async fn tmp4a_an_applied_plan_is_among_the_person_s_activities() -> Result<()> {
    let world = ready().await?;
    let plan = plans::add_plan(&world.handle, NewPlan { name: "P".into() }).await?;
    plans::add_step(
        &world.handle,
        NewStep {
            plan: plan.id.clone(),
            id: None,
            kind: "call".into(),
            summary: "Call and qualify".into(),
            days_after: Some(0),
            assignee: None,
            person: None,
        },
    )
    .await?;
    let waiting = lead(&world.seller, "A lead", "0", 0, "2026-11-01", None).await?;
    plans::apply(
        &world.seller,
        Apply {
            plan: plan.id,
            id: None,
            lead: waiting.id.clone(),
            on: Some("2026-10-13".into()),
        },
    )
    .await?;
    let listed = xlarge_platform::activities::of(
        &world.seller,
        &json!({ "id": waiting.id, "table": "crm.lead" }),
    )
    .await?;
    assert_eq!(listed.len(), 1, "the step is on nobody's activity list");
    Ok(())
}
```

It failed with:

```
src/modules/crm/tests/plans.rs:717:5:
assertion `left == right` failed: the step is on nobody's activity list
  left: 0
 right: 1
```

- **Confidence:** high

### 14. An SMS campaign sent from an old copy sends and charges, then answers "somebody changed it"

- **Where:** `src/modules/campaigns/src/sms.rs:288`, `src/modules/campaigns/src/sms.rs:188`
- **What happens:** Somebody adds numbers after the sender read the campaign. The send delivers to all of them, charges the wallet, and only then compares the version, refuses, and leaves the campaign a draft. Adding numbers from an old copy likewise writes the numbers before it refuses. There is no screen for either yet, so this is for callers of the actions.
- **Code:**

```
"LET $done = (UPDATE type::record('sms_campaign', $id) SET
     state = 'sent', sent_at = time::now(), version = version + 1
     WHERE version = $version AND company = type::record('company', $company) RETURN VALUE id);
 IF array::len($done) = 0 {{ THROW '{STALE}' }};"
```

- **Tried to refute:** The version is read nowhere before the loop. The claim per number stops a double send, not a stale one.
- **Fix size:** small: move the campaign to "sending" at the version read before the first number; add numbers and the version step in one transaction.
- **Proof:** RUN, in `src/modules/campaigns/tests/rules.rs`:

```rust
#[tokio::test]
async fn tmp4a_a_stale_sms_send_sends_nothing() -> Result<()> {
    let _turn = SMS_TURN.lock().await;
    let db = Db::in_memory().await?;
    let (_handle, owner, made) = tmp4a_sms(&db).await?;
    let id = made.row.id.clone();
    let read = xlarge_module_campaigns::sms::add_recipients(
        &owner,
        tmp4a_numbers(&id, made.row.version, "0555 111 22 33"),
    )
    .await?;
    // Somebody else adds a number after the sender read the campaign.
    xlarge_module_campaigns::sms::add_recipients(
        &owner,
        tmp4a_numbers(&id, read.row.version, "0555 111 22 66"),
    )
    .await?;
    current_iys(&owner, &["+905551112233", "+905551112266"]).await?;
    let before = SMS_FAKE.calls();
    SMS_FAKE.script([Ok("T-1".to_string()), Ok("T-2".to_string())]);
    let refused = xlarge_module_campaigns::sms::send(
        &owner,
        xlarge_module_campaigns::sms::SmsAt {
            id,
            version: read.row.version,
        },
    )
    .await;
    refused_with(refused, "campaigns.stale");
    assert_eq!(SMS_FAKE.calls() - before, 0, "a refused send sent messages");
    Ok(())
}
```

It failed with:

```
src/modules/campaigns/tests/rules.rs:1452:5:
assertion `left == right` failed: a refused send sent messages
  left: 2
 right: 0
```

- **Second proof, the adding:** RUN, in `src/modules/campaigns/tests/rules.rs`:

```rust
#[tokio::test]
async fn tmp4a_a_stale_adding_adds_no_number() -> Result<()> {
    let _turn = SMS_TURN.lock().await;
    let db = Db::in_memory().await?;
    let (handle, owner, made) = tmp4a_sms(&db).await?;
    let id = made.row.id.clone();
    refused_with(
        xlarge_module_campaigns::sms::add_recipients(
            &owner,
            tmp4a_numbers(&id, made.row.version + 7, "0555 111 22 33"),
        )
        .await,
        "campaigns.stale",
    );
    let after = xlarge_module_campaigns::sms::campaign(&handle, &id).await?;
    assert_eq!(after.recipients.len(), 0, "a refused adding added a number");
    Ok(())
}
```

It failed with:

```
src/modules/campaigns/tests/rules.rs:1471:5:
assertion `left == right` failed: a refused adding added a number
  left: 1
 right: 0
```

Both use these helpers:

```rust
async fn tmp4a_sms(db: &Db) -> Result<(Handle, Ctx, xlarge_module_campaigns::sms::SmsCampaign)> {
    second_step::serve(second_step::Served {
        key: || Some(&*SMS_KEY),
        everybody: || false,
        issuer: || "XL".to_string(),
    });
    let _ = sms::stand_in(&*SMS_FAKE);
    let handle = workspace(db, "acme").await?;
    xlarge_module_partners::credits::top_up(&handle, 100, None, None).await?;
    let owner = signed_in(db, &handle, "acme", "owner@acme.com", Role::Owner).await?;
    xlarge_module_communication::sms::set_settings(
        &owner,
        xlarge_module_communication::sms::Setting {
            open: true,
            provider: "netgsm".into(),
            sender: Some("ACME".into()),
            key: Some("user\npass".into()),
            version: None,
        },
    )
    .await?;
    let made = xlarge_module_campaigns::sms::create(
        &owner,
        xlarge_module_campaigns::sms::NewSmsCampaign {
            title: "Autumn".into(),
            body: "Our new prices are here.".into(),
            purpose: "Product news".into(),
            retention_until: "2027-06-01T00:00".into(),
        },
    )
    .await?;
    Ok((handle, owner, made))
}

fn tmp4a_numbers(id: &str, version: i64, phone: &str) -> xlarge_module_campaigns::sms::SmsNumbers {
    xlarge_module_campaigns::sms::SmsNumbers {
        id: id.into(),
        version,
        phones: vec![phone.into()],
        iys_consent: true,
        name: None,
    }
}
```

- **Confidence:** high

### 15. A lead is refused "no assignment rule" because another company's rule came first

- **Where:** `src/modules/crm/src/depth.rs:475`
- **What happens:** A person who works in two companies assigns a lead of the second. The rules of both companies are looked through together; the first company's rule wins, and is then refused as the wrong company's, though the lead's own company has a rule that matches. Deals are the same. No screen calls it yet.
- **Code:**

```
let Some(rule) = chosen(live_rules(ctx.handle()).await?, region.as_deref()) else {
    return Err(AppError::new("crm.no_assign_rule").on_field("region"));
};
if rule.company != company {
    return Err(AppError::new("crm.no_assign_rule").on_field("region"));
}
```

- **Tried to refute:** A person of one company sees only that company's rules, so only somebody in several is hit.
- **Fix size:** small: keep only the record's company's rules before choosing.
- **Proof:** RUN, in `src/modules/crm/tests/company.rs`:

```rust
#[tokio::test]
async fn tmp4a_a_lead_is_assigned_by_its_own_company_s_rule() -> Result<()> {
    use xlarge_module_crm::depth::{self, Assign, NewRule, NewTeam};
    let world = ready().await?;
    for (ctx, name, sequence, email) in [
        (&world.a, "First team", 10, "a@example.com"),
        (&world.b, "South team", 20, "b@example.com"),
    ] {
        let team = depth::save_team(
            ctx.handle(),
            NewTeam {
                name: name.into(),
                members: vec![email.into()],
            },
        )
        .await?;
        depth::save_rule(
            ctx.handle(),
            NewRule {
                sequence,
                region: None,
                team: team.id,
            },
        )
        .await?;
    }
    let south = pipeline::create(&world.b, lead("South", "South Employer", "10")).await?;
    let given = depth::assign_lead(
        &world.multi,
        Assign {
            id: south.id.clone(),
            version: south.version,
            region: None,
        },
    )
    .await;
    assert!(given.is_ok(), "the South rule matches: {:?}", given.err());
    Ok(())
}
```

It failed with:

```
src/modules/crm/tests/company.rs:456:5:
the South rule matches: Some(AppError { code: "crm.no_assign_rule", params: {}, field: Some("region"), status: 400 })
```

- **Confidence:** high

### 16. A reader who clicked first is never counted for the subject trial

- **Where:** `src/modules/campaigns/src/sending/tracking.rs:169`, `src/modules/campaigns/src/sending/tracking.rs:116`
- **What happens:** A click marks the recipient as opened but does not count the open for the trial. A pixel loaded later finds the recipient already opened and does not count either. The subject whose readers clicked can lose.
- **Code:**

```
    SET opened_at = IF opened_at IS NONE THEN time::now() ELSE opened_at END,
        clicked_at = time::now()
WHERE token_hash = $digest AND company = type::record('company', $company)
  AND clicked_at IS NONE {READ_AND};"
```

- **Tried to refute:** The comment in `opened` says one pixel has to move both numbers; `clicked` moves one. Trials are not on a screen yet. It depends on opens being counted at all (first finding).
- **Fix size:** small: count the open in `clicked` when it is the first sign of the reader.
- **Proof:** RUN, in `src/modules/campaigns/tests/trial.rs`:

```rust
#[tokio::test]
async fn tmp4a_a_click_with_images_off_moves_the_trial() -> Result<()> {
    let db = Db::in_memory()
        .await?
        .with_clock(Clock::fixed("2026-10-15T10:00:00Z").expect("an instant"));
    let handle = workspace(&db).await?;
    let owner = owner(&db, &handle).await?;
    let all = ["a@example.com", "b@example.com", "c@example.com", "d@example.com"];
    consented(&owner, &all).await?;
    let made = sending::create(
        &owner,
        NewCampaign {
            title: "Autumn".into(),
            subject: "Subject A".into(),
            body: "See <a href=\"https://example.com/offer\">it</a>.".into(),
            cost: None,
            purpose: "Customer campaign".into(),
            retention_until: "2027-01-01T00:00".into(),
        },
    )
    .await?;
    let id = made.row.id.clone();
    let added = sending::add_recipients(
        &owner,
        Adding {
            id: id.clone(),
            kind: None,
            city: None,
            addresses: Some(all.join("\n")),
            list: None,
            segment: None,
        },
    )
    .await?;
    trial::start(
        &owner,
        TrialStart {
            id: id.clone(),
            subject_b: "Subject B".into(),
            sample: 2,
            wait_hours: 4,
        },
    )
    .await?;
    sending::schedule(
        &owner,
        Scheduling {
            id: id.clone(),
            version: added.row.version,
            send_at: "2026-10-15T09:00".into(),
        },
    )
    .await?;
    sending::set_settings(
        &owner,
        SettingsChange {
            id: None,
            version: 0,
            sending_on: true,
        },
    )
    .await?;
    sending::send_due(&owner, Limits::default(), 25).await?;
    let mut found = handle
        .conn()
        .query("SELECT VALUE body FROM mail WHERE kind = 'campaign' AND address = 'b@example.com'")
        .await?;
    let bodies: Vec<String> = found.take(0)?;
    let token = bodies[0]
        .split("/mail/open?t=")
        .nth(1)
        .and_then(|rest| rest.split('"').next())
        .expect("a token")
        .to_string();
    let link = identity::digest_of("https://example.com/offer");
    assert!(sending::clicked(&handle, &token, &link).await?.is_some());
    // The pictures are allowed afterwards.
    let _ = sending::opened(&handle, &token).await?;
    assert_eq!(sending::campaign(&owner, &id).await?.opened, 1);
    let due = at(&db, "2026-10-15T14:00:00Z").await?;
    sending::send_due(&due, Limits::default(), 25).await?;
    let letters = subjects(due.handle()).await?;
    assert_eq!(letters[2].1, "Subject B", "the subject that was clicked lost");
    Ok(())
}
```

It failed with:

```
src/modules/campaigns/tests/trial.rs:521:5:
assertion `left == right` failed: the subject that was clicked lost
  left: "Subject A"
 right: "Subject B"
```

- **Confidence:** high

### 17. SMS campaigns and İYS evidence stop at 200, and SMS counts at 2,000, without a word

- **Where:** `src/modules/campaigns/src/iys.rs:310`, `src/modules/campaigns/src/sms.rs:105`, `src/modules/campaigns/src/sms.rs:124`
- **What happens:** The SMS screen lists the newest 200 pieces of evidence and has no search, so the evidence for number 201 cannot be found there. The list of SMS campaigns stops at 200 the same way. An SMS campaign's sent and skipped numbers are counted over its first 2,000 recipients only (read only); the mail campaign counts them all in the database.
- **Code:**

```
"SELECT {FIELDS} FROM iys_evidence WHERE {READ_IN}
 ORDER BY checked_at DESC LIMIT 200"
```

- **Tried to refute:** No cursor in the answer and none in `src/modules/campaigns/surfaces/sms.toml`. Sending reads the evidence by number and is not affected.
- **Fix size:** small to medium: page both lists, count in the database.
- **Proof:** RUN, in `src/modules/campaigns/tests/rules.rs`:

```rust
#[tokio::test]
async fn tmp4a_the_evidence_past_two_hundred_is_shown() -> Result<()> {
    let db = Db::in_memory().await?;
    let handle = workspace(&db, "acme").await?;
    let owner = signed_in(&db, &handle, "acme", "olga@example.com", Role::Owner).await?;
    handle
        .conn()
        .query(
            "FOR $n IN 0..201 { CREATE iys_evidence SET phone = '+9055511' + <string>(10000 + $n),
                 phone_hash = crypto::sha256(<string>$n), registry_ref = 'R', status = 'refused',
                 checked_at = time::now() };",
        )
        .await?
        .check()?;
    assert_eq!(xlarge_module_campaigns::iys::evidence(&owner).await?.len(), 201);
    Ok(())
}
```

It failed with:

```
src/modules/campaigns/tests/rules.rs:1586:5:
assertion `left == right` failed
  left: 200
 right: 201
```

- **Confidence:** high for the evidence list, medium for the rest (read)

### 18. A won lead given an existing customer on its card gets no deal

- **Where:** `src/modules/crm/src/pipeline/leads.rs:93`, `src/modules/crm/src/pipeline/leads.rs:346`
- **What happens:** A lead is won without a customer. The screen offers "make a customer", which also opens the deal. If the seller instead picks the customer that already exists on the card, the button goes away and no deal is ever made for that won lead.
- **Code:**

```
needs_partner: open && row.state == "won" && row.partner.is_none(),
```

- **Tried to refute:** Winning with a customer and "make a customer" both write the deal; `update` does not, and no button does it afterwards. The README describes only the first two ways, so it may be a gap rather than a slip.
- **Fix size:** small: write the deal when a won lead with none is given its customer.
- **Proof:** RUN, in `src/modules/crm/tests/rules.rs`:

```rust
#[tokio::test]
async fn tmp4a_a_won_lead_given_its_customer_on_the_card_has_a_deal() -> Result<()> {
    let world = ready().await?;
    let lead = a_lead(&world.seller, "Oven", Some("500"), Some(50)).await?;
    let won = pipeline::win(
        &world.seller,
        Winning {
            id: lead.id.clone(),
            version: lead.version,
            pipeline: None,
        },
    )
    .await?;
    let partner = xlarge_module_partners::actions::create(
        &world.handle,
        serde_json::from_value(json!({ "name": "Aegean Foods", "kind": "customer" }))
            .expect("a partner"),
    )
    .await?;
    pipeline::update(
        &world.seller,
        serde_json::from_value(json!({ "id": won.id, "version": won.version, "partner": partner.id }))
            .expect("a change"),
    )
    .await?;
    let deals = deals::deals(&world.seller, Page::default(), DealFilter::default()).await?;
    assert_eq!(deals.rows.len(), 1, "a won lead with a customer has no deal");
    Ok(())
}
```

It failed with:

```
src/modules/crm/tests/rules.rs:2731:5:
assertion `left == right` failed: a won lead with a customer has no deal
  left: 0
 right: 1
```

- **Confidence:** medium

### 19. A ready text put away cannot be found or brought back

- **Where:** `src/modules/content_templates/src/texts.rs:122`, `src/modules/content_templates/surfaces/text.toml:20`
- **What happens:** The screen has a button to put a text away. After that it is on no list, there is no "show put away" choice, and no screen has the button to bring it back, though the action exists.
- **Code:**

```
"SELECT {FIELDS} FROM ready_text WHERE archived = false
```

- **Tried to refute:** The filter has no `includeArchived` and `content_templates.restore` is on no surface and nowhere in the web client. The header of `text.toml` says "put away and brought back". Contract rule 16 asks for both.
- **Fix size:** small: the filter, a switch on the list and a restore button.
- **Proof:** read only, no test was run. The list filter and the missing button are plain in the files.
- **Confidence:** high

### 20. Merging asks for "the other lead's id", which no screen shows

- **Where:** `src/modules/crm/surfaces/lead.toml:220`, `src/modules/crm/surfaces/lead.toml:317`
- **What happens:** The merge form is a plain text box for a record id. The table of possible duplicates on the same screen shows the names but no id, no link and no merge button, so a person cannot fill the form in.
- **Code:**

```
id = "other"
type = "Field"
parent = "merge"
field = "other"
label = "crm.field.other"
input = "text"
```

- **Tried to refute:** Leads can be picked by name elsewhere (`src/modules/crm/surfaces/activity_plan.toml:103`, `from = "crm.leads"`). Whether an id can be found some other way in the client was not checked in full.
- **Fix size:** small: the same picker here.
- **Proof:** read only, no test was run. It is a screen definition.
- **Confidence:** medium

### 21. Three stored codes have no words: `bounced`, `mined`, `revealed`

- **Where:** `src/modules/campaigns/schema.surql:83`, `src/modules/crm/src/pipeline.rs:65`, `src/modules/campaigns/surfaces/campaign.toml:199`, `src/modules/crm/surfaces/lead.toml:83`
- **What happens:** A recipient skipped for a bounce, and a lead found by mining or by a visit, show a raw key instead of words. The two sources are also missing from the choices on the lead card.
- **Code:**

```
ASSERT $value = NONE OR $value IN ['no_consent', 'withdrawn', 'bounced'];
```

- **Tried to refute:** Searched the whole source tree for `campaigns.reason.bounced`, `crm.source.mined` and `crm.source.revealed`: none in any language.
- **Fix size:** small: three words in three languages, and the two choices.
- **Proof:** read only, no test was run. The words are simply absent.
- **Confidence:** high that they are missing; what exactly the client shows was not looked at

### 22. A reveal rule cannot be switched off from the screen

- **Where:** `src/modules/crm/src/actions/defs_mine.rs:63`, `src/modules/crm/surfaces/reveal.toml:67`
- **What happens:** The screen adds rules and lists them. The action that puts one away exists, but no screen has it, so a wrong rule stays and goes on spending credits when reveal is used.
- **Code:**

```
id = "rules"
type = "Table"
parent = "root"
rows = "/reveal/rules"
```

- **Tried to refute:** Searched every surface and the web client for the action name.
- **Fix size:** small: a row button.
- **Proof:** read only, no test was run. It is a missing button.
- **Confidence:** medium

## Findings: ohs, partners, quality, recall, workplace

Paths are from the repository root. Every test below was added as a temporary file (`tests/tmp_4b.rs` of the module) and asserts the right behaviour.

### 23. A batch's traceability pack mixes in another product's batch with the same code

- **Where:** `src/modules/recall/src/packs.rs:329`
- **What happens:** a batch code is unique for one product only, so two products can both have `B-7`. The pack asks stock for the moves of the code alone, and names the other product's purchases, production orders and deliveries as this batch's. In a recall the wrong customers are followed.
- **Code:**
```rust
let trail = xlarge_module_stock::published::trace(handle, lot_code).await?;
```
- **Tried to refute:** the index is `stock_lot FIELDS product, code_key UNIQUE`. `trace` filters by `lot.code_key` only, and answers each line with its `sku`, which `story` never compares. `used_into`, a few lines later, does take the product.
- **Fix size:** small. Keep only the lines whose `sku` is the batch's own.
- **Proof:** RUN. `PAINT-1` and `STD-1` both hold a batch `B-7`; the pack of the first is made.
```rust
assert!(!text.contains("SO-88") && !text.contains("PO-99"),
    "PAINT-1's pack names STD-1's documents: {text}");
```
`PAINT-1's pack names STD-1's documents: purchase PO-22 / purchase PO-99 / delivery SO-5 / delivery SO-88`
- **Confidence:** high

### 24. An incident is closed while one of its work orders is still open in another company

- **Where:** `src/modules/ohs/src/incidents.rs:620`
- **What happens:** incidents are one register for the workspace, work orders belong to a company. `published::jobs` leaves out the ones the person may not see, and `close` takes a missing one for a finished one. A manager of the first company closes an incident whose action, opened in the second, was never done. The rule in the README is "closes only when every linked work order is closed or cancelled".
- **Code:**
```rust
let jobs = xlarge_module_work_orders::published::jobs(handle, &was.jobs).await?;
if let Some(open) = jobs
    .iter()
    .find(|job| !xlarge_module_work_orders::published::is_done(job))
```
- **Tried to refute:** nothing compares the number of jobs found with `was.jobs`, and the schema's event checks only the state step.
- **Fix size:** small. Refuse when fewer jobs come back than the incident names, or ask work orders whether all are done without showing them.
- **Proof:** RUN. A manager working in "south" adds the action; a manager of the first company alone closes the incident.
```rust
refused_with(
    incidents::close(&max, At { id: id.clone(), version: with_job.listed.version })
        .await.map(|closed| closed.listed.state),
    "ohs.actions_open",
);
```
`expected ohs.actions_open, got "closed"`
- **Confidence:** high

### 25. Two partners cannot be joined when only the newer one has the tax number or the GLN

- **Where:** `src/modules/partners/src/merge.rs:327`
- **What happens:** the same company was entered twice, the first time without a tax number and later with one. The person joins them. The kept (older) partner is given the number while the other still holds it, so the unique index refuses the whole join. The person sees a bare `db.duplicate`, which `merge` does not translate. The same happens with a GLN. This is the case the help describes: "the older one is kept and fills what it left empty from the other".
- **Code:**
```
UPDATE $k SET
    tax_number = $tax_number ?? tax_number,
    ...
UPDATE $g SET archived = true, merged_into = $k, version = version + 1;
```
- **Tried to refute:** the indexes `partner_tax_number` and `partner_gln` are UNIQUE with no exception for archived rows; `$g` is never emptied. The existing merge tests only cover a kept partner that already has the number.
- **Fix size:** small. Clear `tax_number` and `gln` on `$g` before `$k` takes them, in the same transaction, only when they move. Decide whether the archived row should remember them.
- **Proof:** RUN
```rust
let older = actions::create(&handle, named("Acme Kimya")).await?;
let newer = actions::create(&handle, NewPartner {
    tax_number: Some("1234567890".into()), ..named("ACME KIMYA") }).await?;
let merged = merge::merge(&handle, &who(), &older.id, &newer.id).await;
assert!(merged.is_ok(), "the merge is refused: {merged:?}");
```
`the merge is refused: Err(AppError { code: "db.duplicate", params: {"index": "partner_tax_number"}, field: None, status: 409 })`; with a GLN, `params: {"index": "partner_gln"}`.
- **Confidence:** high

### 26. The new partner form has no country, so a foreign customer's tax number is refused

- **Where:** `src/modules/partners/surfaces/form.toml:135` (province is asked, country is not)
- **What happens:** the check of a tax number follows the country, and no country means Türkiye. The form asks for street, province and district but not for the country. `DE123456789` typed for a German customer is refused as not being a tax number, and nothing on the form can put that right. The person has to save without the number, open the partner, set the country and then add the number. The form is also the one a spreadsheet is loaded through (`import = true`).
- **Code:**
```rust
match country.map(|code| code.to_ascii_uppercase()).as_deref() {
    None | Some("TR") => tax_number_checked(text),
    Some(country) => crate::tax::foreign_tax_id(country, text),
}
```
- **Tried to refute:** `NewPartner` takes `country`, the partner's own screen has it, and `partners.field.country` is in the dictionaries. No comment or test says it was left out on purpose.
- **Fix size:** small. One field on the form; perhaps one line of help.
- **Proof:** RUN. One test looks for a component whose `field` is `country`; the other creates a partner from what the form can send.
`the form has no country`
`Err(AppError { code: "partners.not_a_tax_number", params: {}, field: Some("taxNumber"), status: 400 })`
- **Confidence:** high

### 27. Meal marks close at the hour of the company one is working in, not the menu's

- **Where:** `src/modules/workplace/src/cafeteria.rs:220`, `:234` and `:342`
- **What happens:** somebody who belongs to two companies sees both companies' menus in one list. The cut-off hour is read for the company they are working in. If that one closes at 10:00 and the menu's own at 15:00, the mark is refused at 11:00; the other way round it is accepted after that kitchen has counted.
- **Code:**
```rust
let row = row(handle, id).await?;
let hour = settings(handle).await?.cutoff_hour;
```
- **Tried to refute:** `settings` takes `company::write_company(handle, None)`, the current company, while `row` and `menus` read every company of the person. The recent change "What hangs from a company's record is read in that company" did not touch this module's settings.
- **Fix size:** small. Read the menu's company with it and ask for that company's settings.
- **Proof:** RUN. South closes at 15:00, the first company at 10:00; South's menu is opened while working in the first.
`South's own hour  left: "2026-10-15 10:00"  right: "2026-10-15 15:00"`
- **Confidence:** high

### 28. A partner whose name has capitals outside ASCII is not recognised by its own name

- **Where:** `src/modules/partners/src/published.rs:741`
- **What happens:** lead mining asks `partner_named` whether a found company is already a partner. The asked name is folded in Rust with ASCII rules and the stored one by the database with Unicode rules. "ÇELİK MAKİNE" is therefore not equal to itself, and an existing customer comes back as a new lead. The lead check beside it, `src/modules/crm/src/mine.rs:246`, folds the same way.
- **Code:**
```rust
let name = name.trim().to_ascii_lowercase();
...
WHERE string::lowercase(string::trim(name)) = $name
```
- **Tried to refute:** the contract forbids exactly this ("Fold a code with `fn::fold_key`, never in Rust"). The caller compares nothing else by name; only a matching e-mail address would still catch it.
- **Fix size:** small. `fn::fold_key` on both sides, here and in `crm`.
- **Proof:** RUN
```rust
actions::create(&handle, named(name)).await?;
assert!(published::partner_named(&handle, name, None).await?,
    "{name} is a partner and is not known");
```
`ÇELİK MAKİNE is a partner and is not known`
- **Confidence:** high

### 29. An IBAN or a foreign tax number holding a letter of another alphabet panics instead of being refused

- **Where:** `src/modules/partners/src/depth.rs:88`, `src/modules/partners/src/tax.rs:162` and `:171`
- **What happens:** the text is cut by byte position before it is known to be ASCII. "TİR33..." typed as an IBAN, or a Cypriot or French number with one such letter, ends the request in a panic instead of `partners.bad_iban` on the box.
- **Code:**
```rust
let shaped = iban.len() >= 15
    && iban.len() <= 34
    && iban[..2].chars().all(|c| c.is_ascii_alphabetic())
```
- **Tried to refute:** nothing before it filters the characters; `to_ascii_uppercase` leaves such a letter as it is. A look-alike that was only read: `src/modules/bank/src/banking.rs`, `iban_of`, has the same lines.
- **Fix size:** small. Refuse text that is not ASCII first.
- **Proof:** RUN
```rust
let refused = depth::iban_of("TİR330006100519786457841326");
assert_eq!(refused.expect_err("not an iban").code, "partners.bad_iban");
```
`panicked at src/modules/partners/src/depth.rs:88:16: end byte index 2 is not a char boundary; it is inside 'İ'`; for the tax number, `src/modules/partners/src/tax.rs:162:44: end byte index 8 is not a char boundary`.
- **Confidence:** high (what the client shows after the panic was not checked)

### 30. The mail add-in names an archived partner in place of the one in use

- **Where:** `src/modules/partners/src/addin.rs:44`
- **What happens:** two partners share an address and the older one was archived. The add-in shows the archived one beside the mail, because the query takes the oldest and never looks at `archived`.
- **Code:**
```
WHERE string::lowercase(email) = string::lowercase($email)
   OR string::lowercase(string::trim(email)) = string::lowercase($email)
ORDER BY created_at, id
LIMIT 1
```
- **Tried to refute:** the existing test chooses the older of two *live* partners. `id_for_email` and `ids_for_email` in the same module both ask for `archived = false`.
- **Fix size:** small. The same condition, or live ones first.
- **Proof:** RUN
```rust
actions::archive(&handle, &old.id, old.version).await?;
// a live partner with the same address follows
assert_eq!(known.partner.map(|one| one.name), Some(live.name));
```
`left: Some("Closed Desk")  right: Some("Live Desk")`
- **Confidence:** high

### 31. Starting an investigation answers with an error although it was started

- **Where:** `src/modules/ohs/src/incidents.rs:508`
- **What happens:** the state is written first and the investigator is told after it. If the notification fails, the manager sees a failure and tries again, and is then told the step cannot be made now. `report` in the same file was already given the opposite treatment, with a comment and a test.
- **Code:**
```rust
tell(ctx, &now, To::Person(user.id), "investigate").await?;
incident(ctx, &now.id).await
```
- **Tried to refute:** `step` commits before `tell`, and nothing takes it back.
- **Fix size:** small. The same `let _ = tell(...)` as in `report`.
- **Proof:** RUN. An event on `notification` that throws, as in the existing test of `report`.
```rust
assert_eq!(now.listed.state, "investigating", "the step was written");
assert!(answer.is_ok(), "the step was written and refused: {answer:?}");
```
`the step was written and refused: Err(AppError { code: "notify.down", params: {}, field: None, status: 400 })`
- **Confidence:** high

### 32. A checklist's runs past the latest 200 are on no screen

- **Where:** `src/modules/quality/src/checklists.rs:81`
- **What happens:** runs are listed only under their checklist, the latest 200 of them, without a word that there are more. A run still open behind 200 newer ones can no longer be reached and finished; a list run daily loses its older history from the screen in about seven months.
- **Code:**
```
ORDER BY started_at DESC LIMIT 200;
```
- **Tried to refute:** the module has no action that lists runs. For checks, the comment says "last two hundred" on purpose; here it says only "its runs, newest first".
- **Fix size:** medium. A paged list of runs, open ones first.
- **Proof:** RUN. One run started, then 200 more. `the open first run is on no list: 200 shown`
- **Confidence:** high

### 33. The photo sent with an incident is shown nowhere

- **Where:** `src/modules/ohs/surfaces/incident.toml` (no row for it), `src/modules/ohs/src/incidents.rs:172`
- **What happens:** the report form takes a photo. The incident's screen neither shows it nor says there is one, and the answer carries only `hasPhoto`, which no screen reads. The investigator never learns of it.
- **Code:**
```rust
has_photo: row.photo.is_some(),
```
- **Tried to refute:** no surface in `src/modules/*/surfaces` reads `files.list` or `files.get`, and nothing in the web client reads `hasPhoto`.
- **Fix size:** medium. Show the picture on the incident, or at least a flag. Whether a photo of an injury is for the health readers alone has to be decided first.
- **Proof:** read only, no test was run: it is an absence on a screen.
- **Confidence:** medium

### 34. A search for a check point or a checklist looks only in the first 1000 names

- **Where:** `src/modules/quality/src/issues.rs:129`, `src/modules/quality/src/checklists.rs:51`
- **What happens:** the list is read up to 1000 by name and searched afterwards, and `next_cursor` is always none. The thousand and first point cannot be found by its full name, so nobody can record a check on it. The areas picker of `workplace` had the same defect and now walks every page.
- **Code:**
```rust
"SELECT {POINT_FIELDS} FROM check_point ORDER BY name LIMIT 1000"
...
next_cursor: None,
```
- **Tried to refute:** both screens have `search = true`. No other action finds a point by its name.
- **Fix size:** small to medium. Put the search in the query, or page both lists as the other lists of the module are.
- **Proof:** RUN, one test for each list.
```rust
// 1000 points named "A point n", then "Zinc bath"
let found = issues::points(&world.handle, &looking_for("zinc bath")).await?;
assert_eq!(found.rows.len(), 1, "Zinc bath is there and not found");
```
`assertion left == right failed: Zinc bath is there and not found  left: 0  right: 1` (both)
- **Confidence:** high on the behaviour; it matters only to a workspace with that many

### 35. A join leaves the company with two default addresses

- **Where:** `src/modules/partners/src/merge.rs`, `UPDATE partner SET parent = $k, version = version + 1`
- **What happens:** both partners had a default address. The addresses move to the kept partner with their marks, so the customer's account page lists two as "Default" until somebody chooses again.
- **Code:**
```
UPDATE partner SET parent = $k, version = version + 1
    WHERE parent = $g;
```
- **Tried to refute:** the schema says "one address under a company may be the default"; only `prefer_place` clears the others and no event does.
- **Fix size:** small. Drop the mark on the moved ones when the kept partner has its own.
- **Proof:** RUN. Two companies, each with a preferred delivery address, joined.
`assertion left == right failed: default addresses after the merge  left: 2  right: 1`
- **Confidence:** high

### 36. A partner that moves keeps its old place on the map

- **Where:** `src/modules/partners/src/actions.rs:90`
- **What happens:** coordinates are filled from the address. When the city or address is changed later they stay, so the map lists the new address with the old coordinates. No screen offers to work them out again.
- **Code:**
```rust
if edit.city.is_some() {
    assignments.push("city = $city");
}
```
- **Tried to refute:** the schema says nothing is looked up in the background, which explains not fetching new ones but not keeping wrong ones.
- **Fix size:** small. Clear both when a part of the address changes and no coordinates are sent.
- **Proof:** RUN. A partner in Ankara with coordinates is changed to Izmir.
`Izmir is drawn at Ankara's place  left: Some(39.9)  right: None`
- **Confidence:** medium (the behaviour is proven; whether it is wanted is the maintainer's to say)

### 37. Joining a customer and a supplier leaves only the older one's kind

- **Where:** `src/modules/partners/src/merge.rs:327` (the update never names `kind`)
- **What happens:** one company was entered once as a customer and once as a supplier. After the join it is only a customer: it is missing from the purchase order's picker, and nothing says so.
- **Code:**
```rust
pub async fn suppliers(handle: &Handle, page: Page) -> Result<Listing<Partner>> {
    list_of(handle, page, false, true, None).await
}
```
- **Tried to refute:** the documented rule is "where both say something, the kept one speaks", so this may be meant. But a partner has a kind called `both`, and no text or test mentions the kind in a join. It can be corrected by hand on the partner's screen.
- **Fix size:** small. `both` when the two differ.
- **Proof:** RUN. `the joined partner is no supplier  left: "customer"  right: "both"`
- **Confidence:** medium

### 38. The map stops at 2000 partners and gives 2000 as their number

- **Where:** `src/modules/partners/src/places.rs:314`
- **What happens:** with more than 2000 partners on the map, the rest by name are missing, and the figure above the list, which should be how many have a place, reads 2000.
- **Code:**
```rust
     ORDER BY name LIMIT 2000;",
...
let count = rows.len();
```
- **Tried to refute:** no `more` flag, cursor or text on the screen says the list was cut.
- **Fix size:** small to medium. Count apart from the read, and say there are more, or page it.
- **Proof:** RUN. 2001 partners with coordinates. `left: Number(2000)  right: 2001`
- **Confidence:** high on the behaviour; it matters only to a large workspace

### 39. A month's catering heads and cost leave out everything past 2000 records

- **Where:** `src/modules/workplace/src/catering.rs:92`
- **What happens:** the month's two totals are added up from the rows read, at most 2000. Beyond that both are too low and nothing says so. The cleaning board in the same module was given a `more` flag for this.
- **Code:**
```
ORDER BY day DESC, what LIMIT {MOST}
```
- **Tried to refute:** `Month` has no flag and the screen no text for it.
- **Fix size:** small. Total in a query of its own, and a `more` flag for the list.
- **Proof:** RUN. 2001 records of one head. `the month's heads leave some out  left: 2000  right: 2001`
- **Confidence:** high on the behaviour; few workspaces have so many in a month

### 40. The daily pass forgets at most twenty packs

- **Where:** `src/modules/recall/src/packs.rs:219`
- **What happens:** the help says a pack's files are removed when its seven days pass. The job runs once a day and takes twenty. After a day with more than twenty packs the rest keep their files and read as ready for days longer. The link itself does stop in time.
- **Code:**
```
WHERE state = 'ready' AND until != NONE AND until < <datetime>$now
ORDER BY id LIMIT 20
```
- **Tried to refute:** `forget` does not loop, and the job is `Schedule::Daily`. The same limit in `waiting` does no harm, since that job runs every minute.
- **Fix size:** small. Repeat until a read comes back empty.
- **Proof:** RUN. 25 packs past their day, one pass.
`assertion left == right failed: packs past their day are left  left: Number(20)  right: 25`
- **Confidence:** high on the behaviour; low impact

### 41. "I will not eat" is offered after the cut-off and always refused

- **Where:** `src/modules/workplace/surfaces/menu.toml:36`
- **What happens:** the button depends only on having said yes. After the cut-off it stays beside the text that marks have closed, and pressing it answers with a refusal. "I will eat" is hidden then.
- **Code:**
```toml
action = "workplace.skip"
when = "/menu/mine"
```
- **Tried to refute:** `mark` refuses both ways after the cut-off, and the help says to use it before.
- **Fix size:** small. A `maySkip` in the answer, as the cleaning task has `canFinish`.
- **Proof:** read only, no test was run.
- **Confidence:** high; small

## What was read

### crm, campaigns, content_templates

Read in full: `src/`, `schema.surql`, `extends.surql`, `module.toml`, surfaces, README and English help of the three modules; the tests of content_templates; the tests of campaigns except parts of `company.rs`; the English words of campaigns and content_templates; the doors in partners, sales, invoice and the platform outbox that they call.

NOT read in full: the crm tests (all names and comments, bodies only in part); the crm words and all Turkish and German words and help (searched only); `docs/module-contract.md` (large parts only); the changes of the last 60 commits (only one was read, for campaigns and crm); the web client (parts of the table, detail and field components). The full test suites of the modules were not run, only the new tests.

### ohs, partners, quality, recall, workplace

- Read in full: `src/`, `schema.surql`, `extends.surql`, `module.toml`, `surfaces/`, `tests/` and the English help of ohs, partners, quality, recall and workplace, except as below; the callers in `crm/src/mine.rs` and `campaigns`, and the functions used from stock, work orders, purchase and manufacturing.
- Not read in full: the German and Turkish help, and the dictionaries beyond the lines a finding needed. Callers in other modules were read only around the call.

## Dropped

### crm, campaigns, content_templates

- An address the campaign takes but the outbox refuses, stopping every pass: a test over 17 odd addresses passed, none differed.
- `add_stage` with both `after` and `pipeline`: documented on the input.
- The campaign screen shows at most 2,000 recipients: said in a comment on purpose, and the counts are whole.
- Jobs at UTC hours, and each company's own share of the day's mails: the README says so.
- An expired campaign that stays "sending": the help says "up to the expiry time".
- An order named as brought counts in its own currency: `order_net` gives the order's net, but no path was found on a screen and the conversion was not proven.
- `{quote.valid_until}` and `{invoice.due_on}` are filled as 2026-10-14 while `{today}` is 14.10.2026: seen, but no rule or test says which is meant.
- SMS title and text are measured in bytes, so Turkish texts reach the limit earlier: a clear refusal, API only.
- A draft campaign's subject and text cannot be changed on its screen: a missing feature, the action exists.
- A partner's leads stop at 50: small, read only, no proof made.
- An inquiry whose marketing tags fail to save answers an error after the lead is kept: no way found to make it fail.
- The deals form offers suppliers as customer: refused with a clear message.
- No screens for teams, SMS recipients and trials: the help says the last two are not there yet.

### ohs, partners, quality, recall, workplace

- partners, duplicates found only inside one page: documented and tested as such.
- partners, `fill_from_company` asks by a public mail domain (such as gmail.com) before the name: tested as the intended order, and the answer depends on the registry.
- partners, no screen for joining, bank accounts, contacts, tags or working out coordinates: the actions exist for other callers; nothing says a screen was meant.
- partners, credit ledger shows the latest 500 moves and 100 purchases: the balance is not computed from them.
- partners, tag search matches only the start of a name: documented.
- workplace, monthly tasks drift from the 31st to the 28th: the help says a month after the last completion.
- workplace, cleaning board stops at 2000: the answer says `more`.
- ohs, a review dated later than today is accepted: an existing test does it.
- ohs, changing the review cycle leaves the next review as it is: documented in the code.
- ohs, `hurtEmployee` is on no form: an incident takes words there, and nothing shows that a picker was meant.
- quality, "Complaints open" on the overview leaves out resolved ones while the management review counts them: two definitions, neither stated as the right one.
- recall, sales orders past the first 500: already known.
- recall, an address added later is not used for a notice: the help says so.
