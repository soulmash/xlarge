//! A subject trial (gap B35). Subject A is the campaign's own subject. A
//! sample is sent A and B in turn. After the wait, counted on the workspace
//! clock from the first of those, the subject that was opened more goes to
//! the rest. A tie keeps A. A campaign with no trial is sent as it was.

use chrono::{DateTime, TimeDelta, Utc};
use serde::Deserialize;
use surrealdb::types::SurrealValue;
use xlarge_platform::company::{self, READ_AND, READ_IN};
use xlarge_platform::context::Ctx;
use xlarge_platform::db::Handle;
use xlarge_platform::error::{AppError, Result};

use crate::model::{CampaignRow, TrialStart};

/// The subject to send, and whether a sample place was taken for it.
pub struct Slot {
    pub subject: String,
    /// `a` or `b` when this place is part of the sample.
    pub variant: String,
    pub reserved: bool,
}

impl Slot {
    pub(crate) fn plain(subject: String) -> Self {
        Self {
            subject,
            variant: String::new(),
            reserved: false,
        }
    }
}

#[derive(Debug, Deserialize, SurrealValue)]
struct TrialRow {
    company: String,
    subject_b: String,
    sample: i64,
    wait_hours: i64,
    started_at: Option<DateTime<Utc>>,
    taken: i64,
    opens_a: i64,
    opens_b: i64,
    winner: Option<String>,
}

#[derive(Debug, Deserialize, SurrealValue)]
struct CampaignFace {
    company: String,
    subject: String,
    state: String,
}

/// Whether this campaign is trying two subjects.
pub async fn on(handle: &Handle, campaign_id: &str) -> Result<bool> {
    Ok(load(handle, campaign_id).await?.is_some())
}

/// The subject for the next recipient, or nothing while the sample has gone
/// and the wait has not. A sample place, once returned, is this call's until
/// [`give_back`].
pub async fn choose(ctx: &Ctx, campaign: &CampaignRow) -> Result<Option<Slot>> {
    company::write_company(ctx.handle(), Some(&campaign.company))?;
    let Some(mut trial) = load(ctx.handle(), &campaign.id).await? else {
        return Ok(Some(Slot::plain(campaign.subject.clone())));
    };
    if trial.winner.is_none() && trial.taken >= trial.sample {
        let due = trial
            .started_at
            .and_then(|start| start.checked_add_signed(TimeDelta::hours(trial.wait_hours)));
        if due.is_some_and(|due| due <= ctx.now()) {
            let winner = if trial.opens_b > trial.opens_a {
                "b"
            } else {
                "a"
            };
            settle(ctx, &campaign.id, &campaign.company, winner).await?;
            if let Some(fresh) = load(ctx.handle(), &campaign.id).await? {
                trial = fresh;
            }
        }
    }
    if let Some(winner) = trial.winner.as_deref() {
        let subject = if winner == "b" {
            trial.subject_b
        } else {
            campaign.subject.clone()
        };
        return Ok(Some(Slot::plain(subject)));
    }
    if trial.taken < trial.sample {
        let Some(taken) = reserve(ctx, &campaign.id, &campaign.company).await? else {
            return Ok(None);
        };
        // `taken` is the count after this place. The first place is A.
        let variant = if taken % 2 == 1 { "a" } else { "b" };
        let subject = if variant == "a" {
            campaign.subject.clone()
        } else {
            trial.subject_b
        };
        return Ok(Some(Slot {
            subject,
            variant: variant.to_string(),
            reserved: true,
        }));
    }
    Ok(None)
}

/// The mail did not go. The sample place is free again.
pub async fn give_back(
    ctx: &Ctx,
    campaign_id: &str,
    company_id: &str,
    recipient_id: &str,
    slot: &Slot,
) -> Result<()> {
    company::write_company(ctx.handle(), Some(company_id))?;
    if !slot.reserved {
        return Ok(());
    }
    ctx.handle()
        .conn()
        .query(
            "UPDATE type::record('campaign_recipient', $id) SET variant = NONE
             WHERE variant != NONE AND company = type::record('company', $company)",
        )
        .bind(("company", company_id.to_string()))
        .bind(("id", recipient_id.to_string()))
        .await
        .map_err(AppError::from)?
        .check()
        .map_err(AppError::from)?;
    ctx.handle()
        .conn()
        .query(
            "UPDATE type::record('campaign_trial', $id) SET
                 taken = taken - 1,
                 started_at = IF (taken - 1) = 0 THEN NONE ELSE started_at END,
                 version = version + 1
             WHERE taken > 0 AND winner = NONE AND company = type::record('company', $company)",
        )
        .bind(("company", company_id.to_string()))
        .bind(("id", campaign_id.to_string()))
        .await
        .map_err(AppError::from)?
        .check()
        .map_err(AppError::from)?;
    Ok(())
}

/// Remember which subject this recipient was sent, so an open counts once.
pub async fn keep(ctx: &Ctx, recipient_id: &str, company_id: &str, slot: &Slot) -> Result<()> {
    company::write_company(ctx.handle(), Some(company_id))?;
    if !slot.reserved {
        return Ok(());
    }
    ctx.handle()
        .conn()
        .query(
            "UPDATE type::record('campaign_recipient', $id) SET variant = $variant
             WHERE variant = NONE AND company = type::record('company', $company)",
        )
        .bind(("company", company_id.to_string()))
        .bind(("id", recipient_id.to_string()))
        .bind(("variant", slot.variant.clone()))
        .await
        .map_err(AppError::from)?
        .check()
        .map_err(AppError::from)?;
    Ok(())
}

/// One open of a sample mail. A second open of the same mail counts nothing,
/// and an open after the winner was chosen changes nothing.
pub async fn note_open(ctx: &Ctx, recipient_id: &str) -> Result<bool> {
    count_open(ctx.handle(), recipient_id).await
}

/// The same count `note_open` makes, for the pixel, which has the handle and
/// not the caller's context. `opened` stays false until this write, so a
/// pixel that already set `opened_at` still moves the trial once.
pub(crate) async fn count_open(handle: &Handle, recipient_id: &str) -> Result<bool> {
    let (open, companies) = company::bound(handle);
    let mut response = handle
        .conn()
        .query(format!(
            "UPDATE type::record('campaign_recipient', $id) SET opened = true
             WHERE opened = false AND variant != NONE {READ_AND}
             RETURN VALUE variant"
        ))
        .bind(("id", recipient_id.to_string()))
        .bind(("xl_open", open))
        .bind(("xl_companies", companies.clone()))
        .await
        .map_err(AppError::from)?;
    let marked: Vec<String> = response.take(0).map_err(AppError::from)?;
    let Some(variant) = marked.into_iter().next() else {
        return Ok(false);
    };
    let campaign = campaign_of_recipient(handle, recipient_id).await?;
    let Some((campaign, company_id)) = campaign else {
        return Ok(false);
    };
    company::write_company(handle, Some(&company_id))?;
    handle
        .guarded(format!(
            "UPDATE type::record('campaign_trial', $id) SET
                 opens_a = opens_a + IF $variant = 'a' THEN 1 ELSE 0 END,
                 opens_b = opens_b + IF $variant = 'b' THEN 1 ELSE 0 END,
                 version = version + 1
             WHERE winner = NONE AND company = type::record('company', $company) {READ_AND}"
        ))
        .bind("id", campaign)
        .bind("company", company_id)
        .bind("variant", variant)
        .bind("xl_open", open)
        .bind("xl_companies", companies)
        .run()
        .await?;
    Ok(true)
}

/// Start a trial on a draft or a scheduled campaign. Once.
pub async fn start(ctx: &Ctx, input: TrialStart) -> Result<()> {
    let face = face(ctx.handle(), &input.id).await?;
    company::write_company(ctx.handle(), Some(&face.company))?;
    if !matches!(face.state.as_str(), "draft" | "scheduled") {
        return Err(AppError::new("campaigns.trial.closed").on_field("id"));
    }
    let subject_b = checked(&input.subject_b)?;
    if subject_b == face.subject {
        return Err(AppError::new("campaigns.trial.same").on_field("subjectB"));
    }
    if !(2..=10000).contains(&input.sample) {
        return Err(AppError::new("campaigns.trial.sample").on_field("sample"));
    }
    if !(1..=168).contains(&input.wait_hours) {
        return Err(AppError::new("campaigns.trial.wait").on_field("waitHours"));
    }
    if load(ctx.handle(), &input.id).await?.is_some() {
        return Err(AppError::new("campaigns.trial.closed").on_field("id"));
    }
    let created = ctx
        .handle()
        .conn()
        .query(
            "CREATE type::record('campaign_trial', $id) SET
                 company = type::record('company', $company),
                 campaign = type::record('campaign', $id),
                 subject_b = $subject, sample = $sample, wait_hours = $hours",
        )
        .bind(("company", face.company.clone()))
        .bind(("id", input.id))
        .bind(("subject", subject_b))
        .bind(("sample", input.sample))
        .bind(("hours", input.wait_hours))
        .await
        .map_err(AppError::from)
        .and_then(|response| response.check().map_err(AppError::from));
    if let Err(err) = created {
        if err.code == "db.duplicate" {
            return Err(AppError::new("campaigns.trial.closed").on_field("id"));
        }
        return Err(err);
    }
    Ok(())
}

async fn campaign_of_recipient(
    handle: &Handle,
    recipient_id: &str,
) -> Result<Option<(String, String)>> {
    let (open, companies) = company::bound(handle);
    let mut response = handle
        .conn()
        .query(format!(
            "SELECT record::id(campaign) AS campaign,
                    record::id(company ?? type::record('company', 'the')) AS company
             FROM type::record('campaign_recipient', $id) WHERE {READ_IN}"
        ))
        .bind(("id", recipient_id.to_string()))
        .bind(("xl_open", open))
        .bind(("xl_companies", companies))
        .await
        .map_err(AppError::from)?;
    let found: Option<serde_json::Value> = response.take(0).map_err(AppError::from)?;
    Ok(found.and_then(|row| {
        Some((
            row["campaign"].as_str()?.to_string(),
            row["company"].as_str().unwrap_or("the").to_string(),
        ))
    }))
}

async fn load(handle: &Handle, campaign_id: &str) -> Result<Option<TrialRow>> {
    let (open, companies) = company::bound(handle);
    let mut response = handle
        .company_read()
        .conn()
        .query(format!(
            "SELECT record::id(company ?? type::record('company', 'the')) AS company,
                    subject_b, sample, wait_hours, started_at, taken, opens_a, opens_b, winner
             FROM ONLY type::record('campaign_trial', $id) WHERE {READ_IN}"
        ))
        .bind(("id", campaign_id.to_string()))
        .bind(("xl_open", open))
        .bind(("xl_companies", companies))
        .await
        .map_err(AppError::from)?;
    response.take(0).map_err(AppError::from)
}

async fn face(handle: &Handle, campaign_id: &str) -> Result<CampaignFace> {
    let (open, companies) = company::bound(handle);
    let mut response = handle
        .company_read()
        .conn()
        .query(format!(
            "SELECT record::id(company ?? type::record('company', 'the')) AS company, subject, state
             FROM ONLY type::record('campaign', $id) WHERE {READ_IN}"
        ))
        .bind(("id", campaign_id.to_string()))
        .bind(("xl_open", open))
        .bind(("xl_companies", companies))
        .await
        .map_err(AppError::from)?;
    let found: Option<CampaignFace> = response.take(0).map_err(AppError::from)?;
    found.ok_or_else(|| AppError::not_found("campaigns.no_such_campaign").on_field("id"))
}

async fn reserve(ctx: &Ctx, campaign_id: &str, company_id: &str) -> Result<Option<i64>> {
    company::write_company(ctx.handle(), Some(company_id))?;
    let mut response = ctx
        .handle()
        .conn()
        .query(
            "UPDATE type::record('campaign_trial', $id) SET
                 taken = taken + 1,
                 started_at = IF started_at = NONE THEN <datetime> $now ELSE started_at END,
                 version = version + 1
             WHERE winner = NONE AND taken < sample AND company = type::record('company', $company)
             RETURN VALUE taken",
        )
        .bind(("company", company_id.to_string()))
        .bind(("id", campaign_id.to_string()))
        .bind(("now", ctx.now().to_rfc3339()))
        .await
        .map_err(AppError::from)?;
    let taken: Vec<i64> = response.take(0).map_err(AppError::from)?;
    Ok(taken.into_iter().next())
}

async fn settle(ctx: &Ctx, campaign_id: &str, company_id: &str, winner: &str) -> Result<()> {
    company::write_company(ctx.handle(), Some(company_id))?;
    ctx.handle()
        .conn()
        .query(
            "UPDATE type::record('campaign_trial', $id) SET
                 winner = $winner, version = version + 1
             WHERE winner = NONE AND taken >= sample AND company = type::record('company', $company)",
        )
        .bind(("company", company_id.to_string()))
        .bind(("id", campaign_id.to_string()))
        .bind(("winner", winner.to_string()))
        .await
        .map_err(AppError::from)?
        .check()
        .map_err(AppError::from)?;
    Ok(())
}

fn checked(text: &str) -> Result<String> {
    let text = text.trim();
    if text.is_empty() || text.chars().count() > 200 {
        return Err(AppError::new("campaigns.say_it").on_field("subjectB"));
    }
    Ok(text.to_string())
}
