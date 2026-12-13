//! Joining two leads into the older one (spec 178, A36).
//!
//! The older lead stays. An empty field is filled from the other. Where both
//! are filled and they differ, the lead written later wins. Nought worth and
//! nought likelihood count as empty: the column says nought when nobody said.
//! Notes, activities, files and tags are joined, not picked. The other lead
//! is not deleted. It is marked with the id that was kept, and one merge row
//! remembers the pair, both notes, and a state the books would not allow
//! onto the kept lead.
//!
//! A tag is a name a person types. Nothing here assigns a lead to somebody:
//! the owner settled the merge, not a rule that picks a salesperson.

use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use serde::Deserialize;
use surrealdb::types::SurrealValue;
use xlarge_platform::company::{self, READ_IN_REF};
use xlarge_platform::context::Ctx;
use xlarge_platform::db::Handle;
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::wire::tidy;

use crate::model::{Lead, MergePair, NewTag, Tag};
use crate::pipeline;

const NOTE_CAP: usize = 2000;

const RAW: &str = "record::id(id) AS id, \
     record::id(company_ref ?? type::record('company', 'the')) AS company_ref, title, company, contact, email, phone, message, \
     source, IF salesperson = NONE THEN NONE ELSE record::id(salesperson) END AS salesperson, \
     worth, likelihood, priority, referred_by, closes_on, note, \
     IF partner = NONE THEN NONE ELSE record::id(partner) END AS partner, \
     record::id(stage) AS stage, state, \
     IF lost_reason = NONE THEN NONE ELSE record::id(lost_reason) END AS lost_reason, \
     lost_note, decided_on, \
     IF won_pipeline = NONE THEN NONE ELSE record::id(won_pipeline) END AS won_pipeline, \
     created_at, updated_at, merged_into, version";

#[derive(Debug, Clone, Deserialize, SurrealValue)]
struct RawLead {
    id: String,
    company_ref: String,
    title: String,
    company: Option<String>,
    contact: Option<String>,
    email: Option<String>,
    phone: Option<String>,
    message: Option<String>,
    source: String,
    salesperson: Option<String>,
    worth: Decimal,
    likelihood: i64,
    priority: String,
    referred_by: Option<String>,
    closes_on: Option<String>,
    note: Option<String>,
    partner: Option<String>,
    stage: String,
    state: String,
    lost_reason: Option<String>,
    lost_note: Option<String>,
    decided_on: Option<String>,
    won_pipeline: Option<String>,
    created_at: DateTime<Utc>,
    updated_at: Option<DateTime<Utc>>,
    merged_into: Option<String>,
    version: i64,
}

struct Card {
    title: String,
    company: Option<String>,
    contact: Option<String>,
    email: Option<String>,
    phone: Option<String>,
    message: Option<String>,
    source: String,
    salesperson: Option<String>,
    worth: Decimal,
    likelihood: i64,
    priority: String,
    referred_by: Option<String>,
    closes_on: Option<String>,
    note: Option<String>,
    partner: Option<String>,
    state: String,
    lost_reason: Option<String>,
    lost_note: Option<String>,
    decided_on: Option<String>,
    won_pipeline: Option<String>,
    /// The other lead's state, when that move is not one the books allow.
    other_state: Option<String>,
    kept_note: Option<String>,
    merged_note: Option<String>,
}

/// The lead was already merged into another. Further writes are refused.
pub(crate) fn refuse_merged(id: &str, merged_into: &Option<String>) -> Result<()> {
    if merged_into.is_some() {
        Err(AppError::new("crm.merged_already").with("id", id))
    } else {
        Ok(())
    }
}

/// Put one tag on a lead. The same name again changes nothing, and the row
/// that holds the name is what comes back.
pub async fn tag(ctx: &Ctx, input: NewTag) -> Result<Tag> {
    let name = tidy(Some(input.name)).unwrap_or_default();
    if name.is_empty() {
        return Err(AppError::new("crm.tag_needed").on_field("name"));
    }
    if name.chars().count() > 40 {
        return Err(AppError::new("crm.tag_long").on_field("name"));
    }
    let row = pipeline::lead_row(ctx.handle(), &input.id).await?;
    let company = pipeline::lead_company(ctx.handle(), &row.id).await?;
    company::write_company(ctx.handle(), Some(&company))?;
    refuse_merged(&row.id, &row.merged_into)?;
    ctx.handle()
        .guarded(
            "LET $have = (SELECT VALUE id FROM crm_lead_tag
                 WHERE lead = type::record('crm_lead', $lead) AND name = $name
                   AND company_ref = type::record('company', $company) LIMIT 1);
             IF array::len($have) = 0 {
                 CREATE crm_lead_tag SET company_ref = type::record('company', $company),
                     lead = type::record('crm_lead', $lead), name = $name;
             };",
        )
        .bind("company", company)
        .bind("lead", &row.id)
        .bind("name", &name)
        .run()
        .await?;
    let (open, companies) = company::bound(ctx.handle());
    let mut response = ctx
        .handle()
        .company_read()
        .conn()
        .query(format!(
            "SELECT record::id(id) AS id, record::id(lead) AS lead, name FROM crm_lead_tag
             WHERE lead = type::record('crm_lead', $lead) AND name = $name
               AND {READ_IN_REF} LIMIT 1"
        ))
        .bind(("lead", row.id.clone()))
        .bind(("name", name))
        .bind(("xl_open", open))
        .bind(("xl_companies", companies))
        .await
        .map_err(AppError::from)?;
    let saved: Option<Tag> = response.take(0).map_err(AppError::from)?;
    saved
        .filter(|tag| !tag.id.is_empty())
        .ok_or_else(|| AppError::not_found("crm.no_such_lead").with("id", &row.id))
}

/// Join `other` into whichever of the two was opened first.
pub async fn merge(ctx: &Ctx, input: MergePair) -> Result<Lead> {
    let left = tidy(Some(input.id)).unwrap_or_default();
    let right = tidy(Some(input.other)).unwrap_or_default();
    let left_version = input.version;
    let right_version = input.other_version;
    if left.is_empty() || right.is_empty() {
        return Err(AppError::not_found("crm.no_such_lead").on_field("other"));
    }
    if left == right {
        return Err(AppError::new("crm.merge_same").on_field("other"));
    }
    let left = raw(ctx.handle(), &left).await?;
    let right = raw(ctx.handle(), &right).await?;
    if left.company_ref != right.company_ref {
        return Err(AppError::not_found("crm.no_such_lead").on_field("other"));
    }
    company::write_company(ctx.handle(), Some(&left.company_ref))?;
    refuse_merged(&left.id, &left.merged_into)?;
    refuse_merged(&right.id, &right.merged_into)?;
    // The versions the caller read, before any file moves. A lead that
    // changed since then is left as it is.
    if left.version != left_version {
        return Err(AppError::new("crm.stale")
            .with("id", &left.id)
            .on_field("version"));
    }
    if let Some(right_version) = right_version
        && right.version != right_version
    {
        return Err(AppError::new("crm.stale")
            .with("id", &right.id)
            .on_field("version"));
    }
    let (kept, other) = if opened_first(&left, &right) {
        (left, right)
    } else {
        (right, left)
    };
    let kept_newer = stamp(&kept) >= stamp(&other);
    let card = fold(&kept, &other, kept_newer);
    let stage = stage_of(ctx.handle(), &kept, &other, kept_newer).await?;
    let add = tags_to_add(ctx.handle(), &kept.id, &other.id).await?;
    // Files move first, and move back if the books refuse the join, so a
    // failed merge does not leave them on the lead that was not kept.
    let about_kept = format!("crm_lead:{}", kept.id);
    let about_other = format!("crm_lead:{}", other.id);
    let files = xlarge_platform::files::about(ctx.handle(), &about_other).await?;
    for file in &files {
        xlarge_platform::files::set_about(ctx.handle(), &file.id, Some(&about_kept)).await?;
    }
    let written = write(ctx, &kept, &other, &card, &stage, &add).await;
    if let Err(err) = written {
        for file in &files {
            let _ =
                xlarge_platform::files::set_about(ctx.handle(), &file.id, Some(&about_other)).await;
        }
        return Err(err);
    }
    pipeline::mirror_lead(ctx, &kept.id).await?;
    take_platform_activities(ctx, &other.id, &kept.id).await?;
    pipeline::lead(ctx, &kept.id).await
}

fn opened_first(left: &RawLead, right: &RawLead) -> bool {
    if left.created_at != right.created_at {
        left.created_at < right.created_at
    } else {
        left.id <= right.id
    }
}

fn stamp(lead: &RawLead) -> DateTime<Utc> {
    lead.updated_at.unwrap_or(lead.created_at)
}

fn fold(kept: &RawLead, other: &RawLead, kept_newer: bool) -> Card {
    let (note, kept_note, merged_note) = join_notes(kept.note.clone(), other.note.clone());
    let decision = decide(kept, other, kept_newer);
    Card {
        title: pick(&kept.title, &other.title, kept_newer),
        company: fill_text(&kept.company, &other.company, kept_newer),
        contact: fill_text(&kept.contact, &other.contact, kept_newer),
        email: fill_text(&kept.email, &other.email, kept_newer),
        phone: fill_text(&kept.phone, &other.phone, kept_newer),
        message: fill_text(&kept.message, &other.message, kept_newer),
        source: pick(&kept.source, &other.source, kept_newer),
        salesperson: fill_text(&kept.salesperson, &other.salesperson, kept_newer),
        worth: fill_nought(kept.worth, other.worth, kept_newer),
        likelihood: fill_zero(kept.likelihood, other.likelihood, kept_newer),
        priority: fill_priority(&kept.priority, &other.priority, kept_newer),
        referred_by: fill_text(&kept.referred_by, &other.referred_by, kept_newer),
        closes_on: fill_text(&kept.closes_on, &other.closes_on, kept_newer),
        note,
        partner: fill_text(&kept.partner, &other.partner, kept_newer),
        state: decision.state,
        lost_reason: decision.lost_reason,
        lost_note: decision.lost_note,
        decided_on: decision.decided_on,
        won_pipeline: decision.won_pipeline,
        other_state: decision.other_state,
        kept_note,
        merged_note,
    }
}

struct Decision {
    state: String,
    lost_reason: Option<String>,
    lost_note: Option<String>,
    decided_on: Option<String>,
    won_pipeline: Option<String>,
    other_state: Option<String>,
}

fn decide(kept: &RawLead, other: &RawLead, kept_newer: bool) -> Decision {
    if kept.state == other.state {
        return Decision {
            state: kept.state.clone(),
            lost_reason: fill_text(&kept.lost_reason, &other.lost_reason, kept_newer),
            lost_note: fill_text(&kept.lost_note, &other.lost_note, kept_newer),
            decided_on: fill_text(&kept.decided_on, &other.decided_on, kept_newer),
            won_pipeline: fill_text(&kept.won_pipeline, &other.won_pipeline, kept_newer),
            other_state: None,
        };
    }
    // The kept lead was written later, so its state stands.
    if kept_newer {
        return stand(kept, None);
    }
    // The other lead was written later. Take its state when the books allow
    // that one step. Won does not become lost, and lost does not become won.
    if !legal(&kept.state, &other.state) {
        return stand(kept, Some(other.state.clone()));
    }
    match other.state.as_str() {
        "lost" => {
            let reason = tidy(other.lost_reason.clone());
            let note = tidy(other.lost_note.clone());
            if reason.is_none() && note.is_none() {
                return stand(kept, Some("lost".into()));
            }
            Decision {
                state: "lost".into(),
                lost_reason: reason,
                lost_note: note,
                decided_on: other.decided_on.clone().or(kept.decided_on.clone()),
                won_pipeline: kept.won_pipeline.clone(),
                other_state: None,
            }
        }
        "won" => Decision {
            state: "won".into(),
            lost_reason: None,
            lost_note: None,
            decided_on: other.decided_on.clone().or(kept.decided_on.clone()),
            won_pipeline: other.won_pipeline.clone().or(kept.won_pipeline.clone()),
            other_state: None,
        },
        _ => Decision {
            state: "active".into(),
            lost_reason: None,
            lost_note: None,
            decided_on: None,
            won_pipeline: kept.won_pipeline.clone(),
            other_state: None,
        },
    }
}

fn stand(kept: &RawLead, other_state: Option<String>) -> Decision {
    Decision {
        state: kept.state.clone(),
        lost_reason: kept.lost_reason.clone(),
        lost_note: kept.lost_note.clone(),
        decided_on: kept.decided_on.clone(),
        won_pipeline: kept.won_pipeline.clone(),
        other_state,
    }
}

fn legal(from: &str, to: &str) -> bool {
    matches!(
        (from, to),
        ("active", "won") | ("active", "lost") | ("won", "active") | ("lost", "active")
    )
}

fn pick(kept: &str, other: &str, kept_newer: bool) -> String {
    if kept == other || kept_newer {
        kept.to_string()
    } else {
        other.to_string()
    }
}

fn fill_text(kept: &Option<String>, other: &Option<String>, kept_newer: bool) -> Option<String> {
    match (tidy(kept.clone()), tidy(other.clone())) {
        (None, None) => None,
        (Some(kept), None) => Some(kept),
        (None, Some(other)) => Some(other),
        (Some(kept), Some(other)) if kept == other || kept_newer => Some(kept),
        (Some(_), Some(other)) => Some(other),
    }
}

/// Nought means nobody said, so the other's number fills it.
fn fill_nought(kept: Decimal, other: Decimal, kept_newer: bool) -> Decimal {
    match (kept == Decimal::ZERO, other == Decimal::ZERO) {
        (true, false) => other,
        (false, true) => kept,
        (false, false) if !kept_newer && kept != other => other,
        _ => kept,
    }
}

/// Low is the start, the same way nought worth means nobody said.
fn fill_priority(kept: &str, other: &str, kept_newer: bool) -> String {
    match (kept == "low", other == "low") {
        (true, false) => other.to_string(),
        (false, true) => kept.to_string(),
        (false, false) if !kept_newer && kept != other => other.to_string(),
        _ => kept.to_string(),
    }
}

fn fill_zero(kept: i64, other: i64, kept_newer: bool) -> i64 {
    match (kept == 0, other == 0) {
        (true, false) => other,
        (false, true) => kept,
        (false, false) if !kept_newer && kept != other => other,
        _ => kept,
    }
}

/// The kept note, then the other's, in the lead's note up to the column's
/// own limit. Both originals stay on the merge row.
fn join_notes(
    kept: Option<String>,
    other: Option<String>,
) -> (Option<String>, Option<String>, Option<String>) {
    let kept_full = tidy(kept);
    let other_full = tidy(other);
    let joined = match (kept_full.clone(), other_full.clone()) {
        (None, None) => None,
        (Some(kept), None) => Some(kept),
        (None, Some(other)) => Some(other),
        (Some(kept), Some(other)) if kept == other => Some(kept),
        (Some(kept), Some(other)) => Some(format!("{kept}\n{other}")),
    };
    let shown = joined.map(|text| text.chars().take(NOTE_CAP).collect());
    (shown, kept_full, other_full)
}

async fn stage_of(
    handle: &Handle,
    kept: &RawLead,
    other: &RawLead,
    kept_newer: bool,
) -> Result<String> {
    let wanted = if kept.stage == other.stage || kept_newer {
        kept.stage.clone()
    } else {
        other.stage.clone()
    };
    if wanted == kept.stage || !stage_archived(handle, &wanted).await? {
        Ok(wanted)
    } else {
        Ok(kept.stage.clone())
    }
}

async fn stage_archived(handle: &Handle, id: &str) -> Result<bool> {
    let (open, companies) = company::bound(handle);
    let mut response = handle
        .company_read()
        .conn()
        .query(format!(
            "SELECT VALUE archived FROM type::record('crm_stage', $id) WHERE {READ_IN_REF}"
        ))
        .bind(("id", id.to_string()))
        .bind(("xl_open", open))
        .bind(("xl_companies", companies))
        .await
        .map_err(AppError::from)?;
    let rows: Vec<bool> = response.take(0).map_err(AppError::from)?;
    Ok(rows.first().copied().unwrap_or(true))
}

async fn raw(handle: &Handle, id: &str) -> Result<RawLead> {
    let (open, companies) = company::bound(handle);
    let mut response = handle
        .company_read()
        .conn()
        .query(format!(
            "SELECT {RAW} FROM type::record('crm_lead', $id) WHERE {READ_IN_REF}"
        ))
        .bind(("id", id.to_string()))
        .bind(("xl_open", open))
        .bind(("xl_companies", companies))
        .await
        .map_err(AppError::from)?;
    let row: Option<RawLead> = response.take(0).map_err(AppError::from)?;
    row.filter(|row| !row.id.is_empty())
        .ok_or_else(|| AppError::not_found("crm.no_such_lead").with("id", id))
}

async fn tags_to_add(handle: &Handle, kept: &str, other: &str) -> Result<Vec<String>> {
    let have = tag_names(handle, kept).await?;
    let theirs = tag_names(handle, other).await?;
    Ok(theirs
        .into_iter()
        .filter(|name| !have.contains(name))
        .collect())
}

pub(crate) async fn tag_names(handle: &Handle, lead: &str) -> Result<Vec<String>> {
    let (open, companies) = company::bound(handle);
    let mut response = handle
        .company_read()
        .conn()
        .query(format!(
            "SELECT VALUE name FROM crm_lead_tag
             WHERE lead = type::record('crm_lead', $lead) AND {READ_IN_REF} ORDER BY name"
        ))
        .bind(("lead", lead.to_string()))
        .bind(("xl_open", open))
        .bind(("xl_companies", companies))
        .await
        .map_err(AppError::from)?;
    response.take(0).map_err(AppError::from)
}

async fn write(
    ctx: &Ctx,
    kept: &RawLead,
    other: &RawLead,
    card: &Card,
    stage: &str,
    tags: &[String],
) -> Result<()> {
    company::write_company(ctx.handle(), Some(&kept.company_ref))?;
    ctx.handle()
        .guarded(
            "LET $kept_row = (UPDATE type::record('crm_lead', $kept) SET
                 title = $title,
                 company = $company ?? NONE,
                 contact = $contact ?? NONE,
                 email = $email ?? NONE,
                 phone = $phone ?? NONE,
                 message = $message ?? NONE,
                 source = $source,
                 salesperson = IF $salesperson THEN type::record('app_user', $salesperson) ELSE NONE END,
                 worth = <decimal>$worth,
                 likelihood = $likelihood,
                 priority = $priority,
                 referred_by = $referred ?? NONE,
                 closes_on = $closes_on ?? NONE,
                 note = $note ?? NONE,
                 partner = IF $partner THEN type::record('partner', $partner) ELSE NONE END,
                 stage = type::record('crm_stage', $stage),
                 state = $state,
                 lost_reason = IF $lost_reason THEN type::record('crm_reason', $lost_reason) ELSE NONE END,
                 lost_note = $lost_note ?? NONE,
                 decided_on = $decided_on ?? NONE,
                 won_pipeline = IF $won_pipeline THEN type::record('crm_pipeline', $won_pipeline) ELSE NONE END,
                 updated_at = <datetime>$now,
                 version = version + 1
             WHERE version = $kept_version AND merged_into = NONE
               AND company_ref = type::record('company', $company_ref)
             RETURN VALUE id);
             IF array::len($kept_row) = 0 { THROW '{\"code\":\"crm.stale\",\"field\":\"version\"}' };
             LET $gone = (UPDATE type::record('crm_lead', $merged) SET
                 merged_into = $kept,
                 updated_at = <datetime>$now,
                 version = version + 1
             WHERE version = $merged_version AND merged_into = NONE
               AND company_ref = type::record('company', $company_ref)
             RETURN VALUE id);
             IF array::len($gone) = 0 { THROW '{\"code\":\"crm.stale\",\"field\":\"version\"}' };
             UPDATE crm_activity SET
                 lead = type::record('crm_lead', $kept),
                 version = version + 1
             WHERE lead = type::record('crm_lead', $merged)
               AND company_ref = type::record('company', $company_ref);
             FOR $name IN $tags {
                 LET $have = (SELECT VALUE id FROM crm_lead_tag
                     WHERE lead = type::record('crm_lead', $kept) AND name = $name
                       AND company_ref = type::record('company', $company_ref) LIMIT 1);
                 IF array::len($have) = 0 {
                     CREATE crm_lead_tag SET
                         company_ref = type::record('company', $company_ref),
                         lead = type::record('crm_lead', $kept), name = $name;
                 };
             };
             CREATE crm_lead_merge SET
                 company_ref = type::record('company', $company_ref),
                 kept = type::record('crm_lead', $kept),
                 merged = type::record('crm_lead', $merged),
                 kept_note = $kept_note ?? NONE,
                 merged_note = $merged_note ?? NONE,
                 other_state = $other_state ?? NONE;",
        )
        .bind("company_ref", &kept.company_ref)
        .bind("kept", &kept.id)
        .bind("kept_version", kept.version)
        .bind("merged", &other.id)
        .bind("merged_version", other.version)
        .bind("title", &card.title)
        .bind("company", card.company.clone())
        .bind("contact", card.contact.clone())
        .bind("email", card.email.clone())
        .bind("phone", card.phone.clone())
        .bind("message", card.message.clone())
        .bind("source", &card.source)
        .bind("salesperson", card.salesperson.clone())
        .bind("worth", card.worth.to_string())
        .bind("likelihood", card.likelihood)
        .bind("priority", &card.priority)
        .bind("referred", card.referred_by.clone())
        .bind("closes_on", card.closes_on.clone())
        .bind("note", card.note.clone())
        .bind("partner", card.partner.clone())
        .bind("stage", stage)
        .bind("state", &card.state)
        .bind("lost_reason", card.lost_reason.clone())
        .bind("lost_note", card.lost_note.clone())
        .bind("decided_on", card.decided_on.clone())
        .bind("won_pipeline", card.won_pipeline.clone())
        .bind("now", ctx.now())
        .bind("tags", tags)
        .bind("kept_note", card.kept_note.clone())
        .bind("merged_note", card.merged_note.clone())
        .bind("other_state", card.other_state.clone())
        .run()
        .await?;
    Ok(())
}

async fn take_platform_activities(ctx: &Ctx, from: &str, to: &str) -> Result<()> {
    // The activity names the lead the way the mirror already does. The word
    // is not a table this module owns, so it is not written next to `table:`.
    let table = "crm.lead";
    let left =
        xlarge_platform::activities::of(ctx, &serde_json::json!({ "table": table, "id": from }))
            .await?;
    for row in left {
        if row.assignee.is_empty() {
            continue;
        }
        xlarge_platform::activities::keep(
            ctx,
            xlarge_platform::activities::Keep {
                id: row.id,
                type_code: row.type_code,
                summary: row.summary,
                note: row.note,
                due_on: row.due_on,
                assignee: row.assignee,
                record_table: table.into(),
                record_id: to.to_string(),
                done: row.done,
            },
        )
        .await?;
    }
    Ok(())
}
