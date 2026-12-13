//! Meetings' answer to CRM's port (spec 196, ADR 0050): a deal's meetings are
//! planned here, in the module that keeps meetings, and asked for through the
//! trait CRM declares. This crate names CRM's trait and nothing else of it.

use std::collections::BTreeSet;
use std::future::Future;
use std::pin::Pin;

use xlarge_platform::context::Ctx;
use xlarge_platform::error::{AppError, Result};

use crate::model::{Attendee, Meeting};
use crate::register;

/// One process-wide answer. The host passes a reference to CRM's `wire`.
pub struct DealMeetingsOfMeetings;

pub static DEAL_MEETINGS: DealMeetingsOfMeetings = DealMeetingsOfMeetings;

fn one(meeting: Meeting) -> xlarge_module_crm::published::DealMeeting {
    let mut seen = BTreeSet::new();
    let attendees = meeting
        .attendees
        .into_iter()
        .filter_map(|Attendee { email, .. }| email)
        .filter(|email| seen.insert(email.to_lowercase()))
        .collect();
    xlarge_module_crm::published::DealMeeting {
        id: meeting.row.id.clone(),
        code: meeting.row.code.clone(),
        title: meeting.row.title.clone(),
        deal: meeting.row.deal.clone(),
        starts_at: meeting.row.starts_at,
        when: meeting.when,
        state: meeting.row.state,
        attendees,
    }
}

/// The ids of this deal's meetings, soonest first.
async fn planned_ids(ctx: &Ctx, deal: &str) -> Result<Vec<String>> {
    let handle = ctx.handle();
    let mut found = handle
        .conn()
        .query(
            "SELECT VALUE record::id(id) FROM meeting
             WHERE deal = $deal ORDER BY starts_at",
        )
        .bind(("deal", deal.to_string()))
        .await
        .map_err(AppError::from)?;
    found.take(0).map_err(AppError::from)
}

async fn meeting_by_id(ctx: &Ctx, id: &str) -> Result<xlarge_module_crm::published::DealMeeting> {
    Ok(one(register::meeting(ctx, id).await?))
}

impl xlarge_module_crm::published::DealMeetings for DealMeetingsOfMeetings {
    fn schedule<'a>(
        &'a self,
        ctx: &'a Ctx,
        input: xlarge_module_crm::published::NewDealMeeting,
    ) -> Pin<Box<dyn Future<Output = Result<xlarge_module_crm::published::DealMeeting>> + Send + 'a>>
    {
        Box::pin(async move {
            let deal = input.deal.trim();
            if deal.is_empty() || !deal.contains(':') {
                return Err(AppError::new("meetings.no_such_deal").on_field("deal"));
            }
            let title = input.title.trim();
            if title.is_empty() {
                return Err(AppError::new("meetings.title_needed").on_field("title"));
            }
            // Every person is known before anything is written, so a typo
            // leaves no half-planned meeting behind. The meeting, its deal
            // and its guests are then one statement.
            let mut people = Vec::new();
            for email in &input.attendees {
                people.push(register::person(ctx, email, "attendees").await?);
            }
            let made =
                register::plan_for_deal(ctx, deal, title, &input.starts_at, input.ends_at, &people)
                    .await?;
            Ok(one(made))
        })
    }

    fn on_deal<'a>(
        &'a self,
        ctx: &'a Ctx,
        deal: &'a str,
    ) -> Pin<
        Box<
            dyn Future<Output = Result<Vec<xlarge_module_crm::published::DealMeeting>>> + Send + 'a,
        >,
    > {
        Box::pin(async move {
            let mut meetings = Vec::new();
            for id in planned_ids(ctx, deal).await? {
                meetings.push(meeting_by_id(ctx, &id).await?);
            }
            Ok(meetings)
        })
    }

    fn upcoming<'a>(
        &'a self,
        ctx: &'a Ctx,
        deals: &'a [String],
    ) -> Pin<
        Box<
            dyn Future<Output = Result<Vec<xlarge_module_crm::published::DealMeeting>>> + Send + 'a,
        >,
    > {
        Box::pin(async move {
            let now = ctx.now();
            let mut meetings = Vec::new();
            for deal in deals {
                let mut listed = Vec::new();
                for id in planned_ids(ctx, deal).await? {
                    listed.push(meeting_by_id(ctx, &id).await?);
                }
                // The soonest one only: a list's row says one meeting.
                if let Some(next) = xlarge_module_crm::published::next_of(&listed, now) {
                    meetings.push(next);
                }
            }
            Ok(meetings)
        })
    }
}
