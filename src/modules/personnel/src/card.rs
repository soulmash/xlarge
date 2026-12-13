//! The personnel card (spec 118): what the staff card does not keep, read
//! and written by the person themself and by `personnel.admin`, nobody else;
//! the coming week's birthdays, by day and month; and an emergency contact
//! cleared once its person has left.

use chrono::{Datelike, Duration, NaiveDate};
use xlarge_platform::context::Ctx;
use xlarge_platform::db::Handle;
use xlarge_platform::error::{AppError, Result};

use crate::model::{
    Birthday, Birthdays, Extended, NewSchool, Numbered, Photo, Row, School, SchoolAt,
};

const FIELDS: &str = "record::id(id) AS id, work_email, birth_day, emergency_name, \
     emergency_relation, emergency_phone, notes, photo, version";

const STALE: &str = "{\"code\":\"personnel.stale\",\"field\":\"version\"}";

/// The fields `personnel.update` writes, each as it crosses the wire and as
/// it is kept; only these reach a query, so the names in it are this code's.
const WRITTEN: [(&str, &str); 6] = [
    ("workEmail", "work_email"),
    ("birthDay", "birth_day"),
    ("emergencyName", "emergency_name"),
    ("emergencyRelation", "emergency_relation"),
    ("emergencyPhone", "emergency_phone"),
    ("notes", "notes"),
];

const EMERGENCY: [&str; 3] = ["emergencyName", "emergencyRelation", "emergencyPhone"];

pub fn is_admin(ctx: &Ctx) -> bool {
    xlarge_platform::permission::allows_for(ctx.principal(), "personnel.admin")
}

/// Whether this card is the signed-in person's own.
async fn is_own(ctx: &Ctx, card: &str) -> Result<bool> {
    if ctx.principal().kind != "person" {
        return Ok(false);
    }
    Ok(
        xlarge_module_employees::published::of_user(ctx.handle(), ctx.actor())
            .await?
            .is_some_and(|mine| mine.id == card),
    )
}

/// The staff card asked about: there, and whether it has left.
async fn staff_card(
    handle: &Handle,
    card: &str,
) -> Result<xlarge_module_employees::published::EmployeeRef> {
    xlarge_module_employees::published::card(handle, card)
        .await?
        .ok_or_else(|| AppError::not_found("personnel.no_such_card").with("id", card))
}

/// The card named, or the signed-in person's own where none is.
async fn card_of(ctx: &Ctx, named: Option<&str>) -> Result<String> {
    if let Some(card) = named.map(str::trim).filter(|card| !card.is_empty()) {
        return Ok(card.trim_start_matches("employees:").to_string());
    }
    xlarge_module_employees::published::of_user(ctx.handle(), ctx.actor())
        .await?
        .map(|mine| mine.id)
        .ok_or_else(|| AppError::not_found("personnel.no_card_of_yours"))
}

/// One's own personnel card, for a person with no other way to their staff
/// card: answered as not shown where the account has no card.
pub async fn mine(ctx: &Ctx) -> Result<Extended> {
    match card_of(ctx, None).await {
        Ok(card) => of_card(ctx, &card).await,
        Err(_) => Ok(Extended {
            no_card: true,
            ..Extended::default()
        }),
    }
}

/// The person themself or `personnel.admin`; nobody else reads or writes it.
async fn may(ctx: &Ctx, card: &str) -> Result<bool> {
    Ok(is_admin(ctx) || is_own(ctx, card).await?)
}

pub async fn row(handle: &Handle, card: &str) -> Result<Option<Row>> {
    let mut found = handle
        .conn()
        .query(format!(
            "SELECT {FIELDS} FROM type::record('personnel_card', $id)"
        ))
        .bind(("id", card.to_string()))
        .await
        .map_err(AppError::from)?;
    found.take(0).map_err(AppError::from)
}

/// A card's schools, in the order they were added, each with its place.
async fn schools(handle: &Handle, card: &str) -> Result<Vec<(String, School)>> {
    let mut found = handle
        .conn()
        .query(
            "SELECT record::id(id) AS id, school, field, year, created_at FROM personnel_school
                 WHERE employee = type::record('employees', $id) ORDER BY created_at, id",
        )
        .bind(("id", card.to_string()))
        .await
        .map_err(AppError::from)?;
    let rows: Vec<serde_json::Value> = found.take(0).map_err(AppError::from)?;
    Ok(rows
        .into_iter()
        .filter_map(|row| {
            let id = row["id"].as_str()?.to_string();
            Some((
                id,
                School {
                    school: row["school"].as_str()?.to_string(),
                    field: row["field"].as_str().map(str::to_string),
                    year: row["year"].as_i64(),
                },
            ))
        })
        .collect())
}

/// What a staff card's screen shows of it.
pub async fn of_card(ctx: &Ctx, card: &str) -> Result<Extended> {
    let card = card.trim().trim_start_matches("employees:");
    let staff = staff_card(ctx.handle(), card).await?;
    if !may(ctx, card).await? {
        return Ok(Extended {
            id: card.to_string(),
            ..Extended::default()
        });
    }
    let admin = is_admin(ctx);
    let found = row(ctx.handle(), card).await?;
    let Some(row) = found else {
        return Ok(Extended {
            id: card.to_string(),
            shown: true,
            left: staff.archived,
            admin,
            ..Extended::default()
        });
    };
    Ok(Extended {
        id: card.to_string(),
        shown: true,
        no_card: false,
        left: staff.archived,
        work_email: row.work_email,
        birth_day: row.birth_day,
        emergency_name: row.emergency_name,
        emergency_relation: row.emergency_relation,
        emergency_phone: row.emergency_phone,
        notes: if admin { row.notes } else { None },
        admin,
        has_photo: row.photo.is_some(),
        photo: row.photo,
        education: schools(ctx.handle(), card)
            .await?
            .into_iter()
            .map(|(_, school)| school)
            .enumerate()
            .map(|(at, school)| Numbered {
                position: at + 1,
                school,
            })
            .collect(),
        version: row.version,
    })
}

/// One write to a card at the version read: a card with no row yet is made
/// at version nought, once.
async fn write(
    handle: &Handle,
    card: &str,
    version: i64,
    sets: &[String],
    binds: Vec<(String, serde_json::Value)>,
    then: &'static str,
) -> Result<()> {
    let guarded = if version == 0 {
        let mut all = vec!["employee = type::record('employees', $id)".to_string()];
        all.extend(sets.iter().cloned());
        let sets = all.join(", ");
        handle.guarded(format!(
            "IF record::exists(type::record('personnel_card', $id)) {{ THROW '{STALE}' }};
             CREATE type::record('personnel_card', $id) SET {sets};
             {then}"
        ))
    } else {
        let mut all = sets.to_vec();
        all.push("version = version + 1".to_string());
        let sets = all.join(", ");
        handle.guarded(format!(
            "LET $done = (UPDATE type::record('personnel_card', $id) SET {sets}
                 WHERE version = $version RETURN VALUE id);
             IF array::len($done) = 0 {{ THROW '{STALE}' }};
             {then}"
        ))
    };
    let mut query = guarded.bind("id", card).bind("version", version);
    for (name, value) in binds {
        query = query.bind(name, value);
    }
    query.run().await.map(|_| ())
}

fn text(value: &serde_json::Value, field: &str) -> Result<Option<String>> {
    match value {
        serde_json::Value::Null => Ok(None),
        serde_json::Value::String(text) => {
            let text = text.trim();
            Ok((!text.is_empty()).then(|| text.to_string()))
        }
        _ => Err(AppError::new("personnel.not_text").on_field(field)),
    }
}

/// What the card says, changed: only the fields sent, an empty one cleared.
/// The notes are `personnel.admin`'s alone; an emergency contact is not
/// written for somebody who has left.
pub async fn update(ctx: &Ctx, input: serde_json::Value) -> Result<Extended> {
    let serde_json::Value::Object(sent) = input else {
        return Err(AppError::new("personnel.bad_input"));
    };
    let card = card_of(ctx, sent.get("id").and_then(serde_json::Value::as_str)).await?;
    let version = sent
        .get("version")
        .and_then(serde_json::Value::as_i64)
        .unwrap_or(0);
    let staff = staff_card(ctx.handle(), &card).await?;
    if !may(ctx, &card).await? {
        return Err(AppError::forbidden("personnel.not_yours"));
    }
    if let Some(unknown) = sent.keys().find(|key| {
        *key != "id" && *key != "version" && !WRITTEN.iter().any(|(wire, _)| wire == key)
    }) {
        return Err(AppError::new("personnel.no_such_field")
            .with("field", unknown)
            .on_field(unknown));
    }
    if sent.contains_key("notes") && !is_admin(ctx) {
        return Err(AppError::forbidden("personnel.notes_are_hr").on_field("notes"));
    }
    let mut sets = Vec::new();
    let mut binds = Vec::new();
    for (wire, kept) in WRITTEN {
        let Some(value) = sent.get(wire) else {
            continue;
        };
        let mut value = text(value, wire)?;
        if wire == "birthDay" {
            value = value.map(|day| birth_day(ctx, &day)).transpose()?;
        }
        if wire == "workEmail" && value.as_deref().is_some_and(|email| !email.contains('@')) {
            return Err(AppError::new("personnel.not_an_email").on_field(wire));
        }
        if staff.archived && EMERGENCY.contains(&wire) && value.is_some() {
            return Err(AppError::new("personnel.left").on_field(wire));
        }
        sets.push(format!("{kept} = ${kept} ?? NONE"));
        binds.push((kept.to_string(), serde_json::json!(value)));
    }
    write(ctx.handle(), &card, version, &sets, binds, "").await?;
    of_card(ctx, &card).await
}

/// A birth day as a person means it, not after today.
fn birth_day(ctx: &Ctx, text: &str) -> Result<String> {
    let day = NaiveDate::parse_from_str(text, "%Y-%m-%d")
        .map_err(|_| AppError::new("personnel.not_a_day").on_field("birthDay"))?;
    if day > ctx.today().date {
        return Err(AppError::new("personnel.born_later").on_field("birthDay"));
    }
    Ok(day.format("%Y-%m-%d").to_string())
}

pub async fn add_school(ctx: &Ctx, input: NewSchool) -> Result<Extended> {
    let card = card_of(ctx, input.id.as_deref()).await?;
    staff_card(ctx.handle(), &card).await?;
    if !may(ctx, &card).await? {
        return Err(AppError::forbidden("personnel.not_yours"));
    }
    let school = input.school.trim();
    if school.is_empty() || school.chars().count() > 200 {
        return Err(AppError::new("personnel.say_the_school").on_field("school"));
    }
    if input
        .year
        .is_some_and(|year| !(1900..=2100).contains(&year))
    {
        return Err(AppError::new("personnel.bad_year").on_field("year"));
    }
    write(
        ctx.handle(),
        &card,
        input.version,
        &[],
        vec![
            ("school".into(), serde_json::json!(school)),
            (
                "field".into(),
                serde_json::json!(xlarge_platform::wire::tidy(input.field)),
            ),
            ("year".into(), serde_json::json!(input.year)),
        ],
        "CREATE personnel_school SET employee = type::record('employees', $id),
             school = $school, field = $field ?? NONE, year = $year ?? NONE;",
    )
    .await?;
    of_card(ctx, &card).await
}

pub async fn remove_school(ctx: &Ctx, at: SchoolAt) -> Result<Extended> {
    let card = card_of(ctx, at.id.as_deref()).await?;
    staff_card(ctx.handle(), &card).await?;
    if !may(ctx, &card).await? {
        return Err(AppError::forbidden("personnel.not_yours"));
    }
    let listed = schools(ctx.handle(), &card).await?;
    let at_place = usize::try_from(at.position)
        .ok()
        .and_then(|at| at.checked_sub(1));
    let Some((school, _)) = at_place.and_then(|at| listed.get(at)) else {
        return Err(AppError::not_found("personnel.no_such_school").on_field("position"));
    };
    write(
        ctx.handle(),
        &card,
        at.version,
        &[],
        vec![("school".into(), serde_json::json!(school))],
        "DELETE type::record('personnel_school', $school);",
    )
    .await?;
    of_card(ctx, &card).await
}

/// A photo, uploaded first, kept about the staff card so it goes with the
/// person; the platform keeps a picture without where it was taken.
pub async fn set_photo(ctx: &Ctx, input: Photo) -> Result<Extended> {
    let card = card_of(ctx, input.id.as_deref()).await?;
    staff_card(ctx.handle(), &card).await?;
    if !may(ctx, &card).await? {
        return Err(AppError::forbidden("personnel.not_yours"));
    }
    let file = xlarge_platform::files::get(ctx.handle(), input.photo.trim()).await?;
    if !file.content_type.starts_with("image/") {
        return Err(AppError::new("personnel.not_a_picture").on_field("photo"));
    }
    // A file already about some other record stays there. Tagging it here
    // would take it off that record, and a stale card write would leave the
    // tag behind. The card moves first; the files follow only when it did.
    let mine = format!("employees:{card}");
    if file.about.as_deref().is_some_and(|about| about != mine) {
        return Err(AppError::new("personnel.photo_belongs_elsewhere").on_field("photo"));
    }
    let previous = row(ctx.handle(), &card)
        .await?
        .and_then(|found| found.photo);
    write(
        ctx.handle(),
        &card,
        input.version,
        &["photo = $photo".to_string()],
        vec![("photo".into(), serde_json::json!(file.id))],
        "",
    )
    .await?;
    if file.about.as_deref() != Some(mine.as_str()) {
        xlarge_platform::files::set_about(ctx.handle(), &file.id, Some(&mine)).await?;
    }
    if let Some(old) = previous.filter(|old| old != &file.id) {
        xlarge_platform::files::set_about(ctx.handle(), &old, None).await?;
    }
    of_card(ctx, &card).await
}

/// The day a birthday next falls on, today included; 29 February on the
/// 28th in a year without one.
fn next_birthday(born: NaiveDate, today: NaiveDate) -> NaiveDate {
    let on = |year: i32| {
        NaiveDate::from_ymd_opt(year, born.month(), born.day())
            .or_else(|| NaiveDate::from_ymd_opt(year, 2, 28))
            .unwrap_or(today)
    };
    let this_year = on(today.year());
    if this_year >= today {
        this_year
    } else {
        on(today.year() + 1)
    }
}

/// The birthdays of the coming seven days, today's first: the name and the
/// day, never the year anybody was born. Only cards still here.
pub async fn birthdays(ctx: &Ctx) -> Result<Birthdays> {
    let handle = ctx.handle();
    let mut found = handle
        .conn()
        .query("SELECT record::id(id) AS id, birth_day FROM personnel_card WHERE birth_day != NONE")
        .await
        .map_err(AppError::from)?;
    let rows: Vec<serde_json::Value> = found.take(0).map_err(AppError::from)?;
    let today = ctx.today().date;
    let mut out = Vec::new();
    for row in rows {
        let (Some(id), Some(born)) = (row["id"].as_str(), row["birth_day"].as_str()) else {
            continue;
        };
        let Ok(born) = NaiveDate::parse_from_str(born, "%Y-%m-%d") else {
            continue;
        };
        let next = next_birthday(born, today);
        if next - today > Duration::days(6) {
            continue;
        }
        let Some(staff) = xlarge_module_employees::published::card(handle, id).await? else {
            continue;
        };
        if staff.archived {
            continue;
        }
        out.push(Birthday {
            id: id.to_string(),
            name: staff.name,
            on: next.format("%Y-%m-%d").to_string(),
        });
    }
    out.sort_by(|a, b| (&a.on, &a.name).cmp(&(&b.on, &b.name)));
    Ok(Birthdays {
        count: out.len(),
        birthdays: out,
    })
}

/// Every emergency contact of somebody who has left, cleared: the contact is
/// another person's data, kept to reach them while this one works here
/// (the decision of 2026-09-18 on the work phone, applied to it).
/// What the nightly job runs; answers how many were cleared.
pub async fn tidy(handle: &Handle) -> Result<usize> {
    let mut found = handle
        .conn()
        .query(
            "SELECT VALUE record::id(id) FROM personnel_card
                 WHERE emergency_name != NONE OR emergency_relation != NONE
                    OR emergency_phone != NONE",
        )
        .await
        .map_err(AppError::from)?;
    let ids: Vec<String> = found.take(0).map_err(AppError::from)?;
    let mut cleared = 0;
    for id in ids {
        let left = xlarge_module_employees::published::card(handle, &id)
            .await?
            .is_none_or(|staff| staff.archived);
        if !left {
            continue;
        }
        handle
            .guarded(
                "UPDATE type::record('personnel_card', $id)
                     SET emergency_name = NONE, emergency_relation = NONE,
                         emergency_phone = NONE, version = version + 1;",
            )
            .bind("id", &id)
            .run()
            .await?;
        cleared += 1;
    }
    Ok(cleared)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(text: &str) -> NaiveDate {
        NaiveDate::parse_from_str(text, "%Y-%m-%d").expect("a day")
    }

    #[test]
    fn a_birthday_falls_on_its_day_this_year_or_the_next() {
        assert_eq!(
            next_birthday(day("1990-10-14"), day("2026-10-14")),
            day("2026-10-14")
        );
        assert_eq!(
            next_birthday(day("1990-10-13"), day("2026-10-14")),
            day("2027-10-13")
        );
        assert_eq!(
            next_birthday(day("1992-02-29"), day("2026-02-01")),
            day("2026-02-28")
        );
        assert_eq!(
            next_birthday(day("1992-02-29"), day("2028-02-01")),
            day("2028-02-29")
        );
        assert_eq!(
            next_birthday(day("1990-01-02"), day("2026-12-30")),
            day("2027-01-02")
        );
    }
}
