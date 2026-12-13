//! The cafeteria (spec 129): a menu a day and a meal, and who will eat,
//! marked by each person for themself until the day's cut-off, at the
//! server's instant; the kitchen's count worked out when read.

use chrono::NaiveDate;
use surrealdb::types::SurrealValue;
use xlarge_platform::company;
use xlarge_platform::context::Ctx;
use xlarge_platform::db::Handle;
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::wire::tidy;

use crate::model::{
    Eater, MEALS, Menu, MenuChange, MenuFilter, MenuRow, NewMenu, Settings, SettingsChange,
};

const FIELDS: &str = "record::id(id) AS id, day, meal, soup, main_course, side, dessert, note, \
     { LET $menu = $this.id; \
         count((SELECT VALUE id FROM meal_mark WHERE menu = $menu AND eats = true)) } AS eaters, version";

const STALE: &str = "{\"code\":\"workplace.stale\",\"field\":\"version\"}";

/// The most days one list of menus covers.
const MOST_DAYS: i64 = 62;

fn may_change_menus(ctx: &Ctx) -> bool {
    xlarge_platform::permission::allows_for(ctx.principal(), "workplace.write")
}

pub fn a_day(text: &str, field: &str) -> Result<NaiveDate> {
    NaiveDate::parse_from_str(text.trim(), "%Y-%m-%d")
        .map_err(|_| AppError::new("workplace.bad_day").on_field(field))
}

fn day_text(day: NaiveDate) -> String {
    day.format("%Y-%m-%d").to_string()
}

pub async fn settings(handle: &Handle) -> Result<Settings> {
    let company = company::write_company(handle, None)?;
    let mut found = handle
        .company_read()
        .conn()
        .query(
            "SELECT record::id(id) AS id, cutoff_hour, version
             FROM type::record('workplace_settings', $id)",
        )
        .bind(("id", company.clone()))
        .await
        .map_err(AppError::from)?;
    let row: Option<Settings> = found.take(0).map_err(AppError::from)?;
    Ok(row.unwrap_or(Settings {
        id: company,
        cutoff_hour: 10,
        version: 0,
    }))
}

/// The hour a day's marks close, 0 to 23: a manager's.
pub async fn set_settings(ctx: &Ctx, change: SettingsChange) -> Result<Settings> {
    if !(0..=23).contains(&change.cutoff_hour) {
        return Err(AppError::new("workplace.bad_hour").on_field("cutoffHour"));
    }
    let id = company::write_company(ctx.handle(), None)?;
    let guarded = if change.version == 0 {
        ctx.handle().guarded(format!(
            "IF record::exists(type::record('workplace_settings', $id)) {{ THROW '{STALE}' }};
             CREATE type::record('workplace_settings', $id) SET
                 company = type::record('company', $id), cutoff_hour = $hour;"
        ))
    } else {
        ctx.handle().guarded(format!(
            "LET $done = (UPDATE type::record('workplace_settings', $id)
                 SET cutoff_hour = $hour, version = version + 1
                 WHERE version = $version RETURN VALUE id);
             IF array::len($done) = 0 {{ THROW '{STALE}' }};"
        ))
    };
    guarded
        .bind("id", id)
        .bind("hour", change.cutoff_hour)
        .bind("version", change.version)
        .run()
        .await?;
    settings(ctx.handle()).await
}

/// When a day's marks close: the cut-off hour of that day where the
/// workspace is.
fn closes_at(day: NaiveDate, hour: i64, timezone: &str) -> Option<chrono::DateTime<chrono::Utc>> {
    let local = day.and_hms_opt(u32::try_from(hour).ok()?, 0, 0)?;
    xlarge_platform::clock::instant(&local.format("%Y-%m-%dT%H:%M").to_string(), timezone)
}

fn dishes(row: &MenuRow) -> String {
    [&row.soup, &row.main_course, &row.side, &row.dessert]
        .into_iter()
        .flatten()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .join(" \u{b7} ")
}

async fn marked_by(handle: &Handle, me: &str) -> Result<Vec<String>> {
    let (open, companies) = company::bound(handle);
    let mut found = handle
        .company_read()
        .conn()
        .query(
            "SELECT VALUE record::id(menu) FROM meal_mark
                 WHERE person = type::record('app_user', $me) AND eats = true
                     AND ($xl_open = true OR record::id(menu.company ?? type::record('company', 'the')) IN $xl_companies)",
        )
        .bind(("me", me.to_string()))
        .bind(("xl_open", open))
        .bind(("xl_companies", companies))
        .await
        .map_err(AppError::from)?;
    found.take(0).map_err(AppError::from)
}

async fn eaters(handle: &Handle, menu: &str) -> Result<Vec<Eater>> {
    let (open, companies) = company::bound(handle);
    let mut found = handle
        .conn()
        .query(
            "SELECT person.name AS name FROM meal_mark
                 WHERE menu = type::record('menu_day', $menu) AND eats = true
                     AND ($xl_open = true OR record::id(menu.company ?? type::record('company', 'the')) IN $xl_companies)
                 ORDER BY name",
        )
        .bind(("menu", menu.to_string()))
        .bind(("xl_open", open))
        .bind(("xl_companies", companies))
        .await
        .map_err(AppError::from)?;
    #[derive(serde::Deserialize, SurrealValue)]
    struct Found {
        name: Option<String>,
    }
    let rows: Vec<Found> = found.take(0).map_err(AppError::from)?;
    Ok(rows
        .into_iter()
        .map(|one| Eater {
            name: one.name.unwrap_or_default(),
        })
        .collect())
}

async fn shown(ctx: &Ctx, row: MenuRow, mine: bool, hour: i64, with_who: bool) -> Result<Menu> {
    let day = a_day(&row.day, "day")?;
    let closes = closes_at(day, hour, ctx.timezone());
    let who = if with_who && may_change_menus(ctx) {
        Some(eaters(ctx.handle(), &row.id).await?)
    } else {
        None
    };
    Ok(Menu {
        dishes: dishes(&row),
        mine,
        may_mark: closes.is_some_and(|closes| ctx.now() < closes),
        marks_close: format!("{} {hour:02}:00", row.day),
        who,
        row,
    })
}

async fn row(handle: &Handle, id: &str) -> Result<MenuRow> {
    let (open, companies) = company::bound(handle);
    let mut found = handle
        .company_read()
        .conn()
        .query(format!(
            "SELECT {FIELDS} FROM type::record('menu_day', $id) WHERE {}",
            company::READ_IN
        ))
        .bind(("id", id.trim().to_string()))
        .bind(("xl_open", open))
        .bind(("xl_companies", companies))
        .await
        .map_err(AppError::from)?;
    let one: Option<MenuRow> = found.take(0).map_err(AppError::from)?;
    one.ok_or_else(|| AppError::not_found("workplace.no_such_menu").with("id", id))
}

/// The menus from a day, fourteen days unless said, each with how many will
/// eat and whether this person will.
pub async fn menus(ctx: &Ctx, filter: MenuFilter) -> Result<Vec<Menu>> {
    let from = match tidy(filter.from) {
        Some(day) => a_day(&day, "from")?,
        None => ctx.today().date,
    };
    let days = filter.days.unwrap_or(14).clamp(1, MOST_DAYS);
    let until = from + chrono::Duration::days(days - 1);
    let handle = ctx.handle();
    let (open, companies) = company::bound(handle);
    let mut found = handle
        .company_read()
        .conn()
        .query(format!(
            "SELECT {FIELDS} FROM menu_day WHERE day >= $from AND day <= $until {}
                 ORDER BY day, meal",
            company::READ_AND
        ))
        .bind(("from", day_text(from)))
        .bind(("until", day_text(until)))
        .bind(("xl_open", open))
        .bind(("xl_companies", companies))
        .await
        .map_err(AppError::from)?;
    let mut rows: Vec<MenuRow> = found.take(0).map_err(AppError::from)?;
    // Breakfast, lunch, dinner, in the day's order rather than the alphabet's.
    rows.sort_by_key(|row| {
        (
            row.day.clone(),
            MEALS.iter().position(|meal| *meal == row.meal),
        )
    });
    let mine = marked_by(handle, ctx.actor()).await?;
    let hour = settings(handle).await?.cutoff_hour;
    let mut out = Vec::with_capacity(rows.len());
    for row in rows {
        let is_mine = mine.contains(&row.id);
        out.push(shown(ctx, row, is_mine, hour, false).await?);
    }
    Ok(out)
}

/// One menu, with who will eat for whoever may change menus.
pub async fn menu(ctx: &Ctx, id: &str) -> Result<Menu> {
    let handle = ctx.handle();
    let row = row(handle, id).await?;
    let mine = marked_by(handle, ctx.actor()).await?.contains(&row.id);
    let hour = settings(handle).await?.cutoff_hour;
    shown(ctx, row, mine, hour, true).await
}

fn dish(text: Option<String>, field: &str) -> Result<Option<String>> {
    match tidy(text) {
        Some(text) if text.chars().count() > 200 => {
            Err(AppError::new("workplace.too_long").on_field(field))
        }
        other => Ok(other),
    }
}

/// A menu note stops at 1000 characters. Past that the schema would answer
/// `db.invalid_value`; the person is told `workplace.too_long` instead.
fn a_note(text: Option<String>) -> Result<Option<String>> {
    match tidy(text) {
        Some(text) if text.chars().count() > 1000 => {
            Err(AppError::new("workplace.too_long").on_field("note"))
        }
        other => Ok(other),
    }
}

/// A menu for a day and a meal, lunch unless said; a second for the same
/// day and meal is refused rather than replacing the first.
pub async fn create(ctx: &Ctx, input: NewMenu) -> Result<Menu> {
    let day = day_text(a_day(&input.day, "day")?);
    let meal = tidy(input.meal).unwrap_or_else(|| "lunch".into());
    if !MEALS.contains(&meal.as_str()) {
        return Err(AppError::new("workplace.no_such_meal").on_field("meal"));
    }
    let company = company::write_company(ctx.handle(), None)?;
    let id = if company == xlarge_platform::identity::DEFAULT_COMPANY {
        format!("{day}_{meal}")
    } else {
        format!("{company}_{day}_{meal}")
    };
    let made = ctx
        .handle()
        .guarded(
            "IF record::exists(type::record('menu_day', $id)) {
                 THROW '{\"code\":\"workplace.menu_there\",\"field\":\"day\"}'
             };
             CREATE type::record('menu_day', $id) SET
                 company = type::record('company', $company), day = $day, meal = $meal, soup = $soup ?? NONE,
                 main_course = $main ?? NONE, side = $side ?? NONE, dessert = $dessert ?? NONE,
                 note = $note ?? NONE;",
        )
        .bind("id", &id)
        .bind("company", company)
        .bind("day", &day)
        .bind("meal", &meal)
        .bind("soup", dish(input.soup, "soup")?)
        .bind("main", dish(input.main_course, "mainCourse")?)
        .bind("side", dish(input.side, "side")?)
        .bind("dessert", dish(input.dessert, "dessert")?)
        .bind("note", a_note(input.note)?)
        .run()
        .await;
    match made {
        Err(err) if err.code == "db.duplicate" => {
            return Err(AppError::new("workplace.menu_there").on_field("day"));
        }
        other => {
            other?;
        }
    }
    menu(ctx, &id).await
}

/// A menu's dishes and note, at the version read; its day and meal stay.
pub async fn update(ctx: &Ctx, change: MenuChange) -> Result<Menu> {
    let was = row(ctx.handle(), &change.id).await?;
    ctx.handle()
        .guarded(format!(
            "LET $changed = (UPDATE type::record('menu_day', $id) SET
                 soup = IF $set_soup THEN $soup ?? NONE ELSE soup END,
                 main_course = IF $set_main THEN $main ?? NONE ELSE main_course END,
                 side = IF $set_side THEN $side ?? NONE ELSE side END,
                 dessert = IF $set_dessert THEN $dessert ?? NONE ELSE dessert END,
                 note = IF $set_note THEN $note ?? NONE ELSE note END,
                 version = version + 1
             WHERE version = $version RETURN VALUE id);
             IF array::len($changed) = 0 {{ THROW '{STALE}' }};"
        ))
        .bind("id", &was.id)
        .bind("version", change.version)
        .bind("set_soup", change.soup.is_some())
        .bind("soup", dish(change.soup, "soup")?)
        .bind("set_main", change.main_course.is_some())
        .bind("main", dish(change.main_course, "mainCourse")?)
        .bind("set_side", change.side.is_some())
        .bind("side", dish(change.side, "side")?)
        .bind("set_dessert", change.dessert.is_some())
        .bind("dessert", dish(change.dessert, "dessert")?)
        .bind("set_note", change.note.is_some())
        .bind("note", a_note(change.note)?)
        .run()
        .await?;
    menu(ctx, &was.id).await
}

/// This person will eat, or will not: their own mark, one a menu, changed
/// until the day's cut-off at the server's instant.
pub async fn mark(ctx: &Ctx, id: &str, eats: bool) -> Result<Menu> {
    let handle = ctx.handle();
    let row = row(handle, id).await?;
    let hour = settings(handle).await?.cutoff_hour;
    let day = a_day(&row.day, "day")?;
    let open = closes_at(day, hour, ctx.timezone()).is_some_and(|closes| ctx.now() < closes);
    if !open {
        return Err(AppError::new("workplace.marks_closed")
            .on_field("id")
            .with("closes", format!("{} {hour:02}:00", row.day)));
    }
    // One row a menu and a person, its id both: two marks at once meet on it.
    handle
        .guarded(
            "UPSERT type::record('meal_mark', [$menu, $me]) SET
                 menu = type::record('menu_day', $menu), person = type::record('app_user', $me),
                 eats = $eats;",
        )
        .bind("menu", &row.id)
        .bind("me", ctx.actor())
        .bind("eats", eats)
        .run()
        .await?;
    menu(ctx, &row.id).await
}
