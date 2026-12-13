//! A staff card's health card (spec 118): the blood group, read and written
//! by the health readers the owner names alone (spec 115), the owner too only
//! when named; with none named, by nobody, which the card says. Never in the
//! chain: the actions mark it personal, so the chain keeps that it changed.

use serde::{Deserialize, Serialize};
use surrealdb::types::SurrealValue;
use xlarge_platform::context::Ctx;
use xlarge_platform::error::{AppError, Result};

use crate::incidents;

const STALE: &str = "{\"code\":\"ohs.stale\",\"field\":\"version\"}";

/// The blood groups, as they are kept and as the screen's choice names them.
pub const BLOOD_GROUPS: [&str; 8] = [
    "o_pos", "o_neg", "a_pos", "a_neg", "b_pos", "b_neg", "ab_pos", "ab_neg",
];

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HealthCard {
    /// The staff card, by its id.
    pub id: String,
    /// Whether anybody is named to read the health details.
    pub no_readers: bool,
    /// Whether the person asking is one of them.
    pub reader: bool,
    /// Whether the card is shown at all: to a reader, or to say there is none.
    pub visible: bool,
    /// Shown to a health reader alone.
    pub blood_group: Option<String>,
    /// Nought before the card has a row of its own.
    pub version: i64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BloodGroup {
    pub id: String,
    #[serde(default)]
    pub version: i64,
    #[serde(default)]
    pub blood_group: Option<String>,
}

#[derive(Debug, Clone, Deserialize, SurrealValue)]
struct Row {
    blood_group: Option<String>,
    version: i64,
}

async fn staff_card(ctx: &Ctx, card: &str) -> Result<String> {
    let card = card.trim().trim_start_matches("employees:");
    xlarge_module_employees::published::card(ctx.handle(), card)
        .await?
        .map(|staff| staff.id)
        .ok_or_else(|| AppError::not_found("ohs.no_such_card").with("id", card))
}

/// What a staff card's screen is shown of its health card.
pub async fn of_card(ctx: &Ctx, card: &str) -> Result<HealthCard> {
    let card = staff_card(ctx, card).await?;
    let no_readers = incidents::reader_ids(ctx.handle()).await?.is_empty();
    let reader = incidents::is_health_reader(ctx).await?;
    if !reader {
        return Ok(HealthCard {
            id: card,
            no_readers,
            visible: no_readers,
            ..HealthCard::default()
        });
    }
    let mut found = ctx
        .handle()
        .conn()
        .query("SELECT blood_group, version FROM type::record('ohs_health_card', $id)")
        .bind(("id", card.clone()))
        .await
        .map_err(AppError::from)?;
    let row: Option<Row> = found.take(0).map_err(AppError::from)?;
    Ok(HealthCard {
        id: card,
        no_readers,
        reader,
        visible: true,
        blood_group: row.as_ref().and_then(|row| row.blood_group.clone()),
        version: row.map_or(0, |row| row.version),
    })
}

/// The blood group written, or cleared, by a health reader at the version
/// read: refused to everybody else, a manager's or the owner's role
/// notwithstanding.
pub async fn set_blood_group(ctx: &Ctx, input: BloodGroup) -> Result<HealthCard> {
    let card = staff_card(ctx, &input.id).await?;
    if !incidents::is_health_reader(ctx).await? {
        return Err(AppError::forbidden("ohs.not_a_health_reader"));
    }
    let group = xlarge_platform::wire::tidy(input.blood_group);
    if group
        .as_deref()
        .is_some_and(|group| !BLOOD_GROUPS.contains(&group))
    {
        return Err(AppError::new("ohs.no_such_blood_group").on_field("bloodGroup"));
    }
    let guarded = if input.version == 0 {
        ctx.handle().guarded(format!(
            "IF record::exists(type::record('ohs_health_card', $id)) {{ THROW '{STALE}' }};
             CREATE type::record('ohs_health_card', $id)
                 SET employee = type::record('employees', $id), blood_group = $group ?? NONE;"
        ))
    } else {
        ctx.handle().guarded(format!(
            "LET $done = (UPDATE type::record('ohs_health_card', $id)
                 SET blood_group = $group ?? NONE, version = version + 1
                 WHERE version = $version RETURN VALUE id);
             IF array::len($done) = 0 {{ THROW '{STALE}' }};"
        ))
    };
    guarded
        .bind("id", &card)
        .bind("version", input.version)
        .bind("group", group)
        .run()
        .await?;
    of_card(ctx, &card).await
}
