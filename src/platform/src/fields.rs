//! Fields of the workspace's own on a kind of record (spec 134, decisions 1,
//! 2 and 5).
//!
//! The owner adds a field to partners, products, samples: text, a number, a
//! day or a choice. It is shown on that record's screen and corrected there
//! by clicking it, and a list of that kind may find a record by it.
//!
//! **The platform's, not a module's.** A definition is a row of
//! `custom_field`, and a record's values are one row of `custom_value`, its
//! values by key: no workspace's schema changes for a field of its own, and
//! no module learns about them. A module's list opts into finding a record by
//! one (`found`), and its record screen gains the card that shows them without
//! knowing it (`xlarge_catalog::SurfaceDef::with_own_fields`).
//!
//! What a field may not do is change how a module computes anything: a
//! module never reads a value of one (the spec's "not doing").
//!
//! **Which kinds.** The record screens that show a record's history name its
//! kind, the way the chain names it (`partner`, `sample`); those are the kinds
//! a field may be added to, each with the module whose screen it is. A person
//! reads and corrects a record's own fields with that module's permission to
//! read and to change it, so a field is no wider a door than the record.
//!
//! **Personal** (decision 5): a field marked so is somebody's personal data.
//! Its values go when the record's person is erased (`erasure`), and a value
//! written is in the chain as that it was set, never what it was.

use std::sync::OnceLock;

use serde::{Deserialize, Serialize};

use crate::context::Ctx;
use crate::db::Handle;
use crate::error::{AppError, Result};
use crate::page::{Cursor, Listing, Page, SortKey, Source};
use crate::registry::{ActionDef, ActionKind};
use crate::wire::tidy;

/// Who reads the definitions: the owner and the managers.
pub const ADMIN: &str = "fields.admin";

/// Who defines them: the owner alone (`permission::Verb::Unknown`).
pub const CONFIGURE: &str = "fields.configure";

/// The coarse gate on a record's own values: anybody signed in reads, and
/// anybody who works writes. The real one is the record's module (`allowed`).
pub const READ: &str = "fields.read";
pub const WRITE: &str = "fields.write";

/// The types a field may be, and the box each is typed in.
pub const TYPES: [(&str, &str); 5] = [
    ("text", "text"),
    ("number", "decimal"),
    ("day", "date"),
    ("choice", "choice"),
    ("html", "html"),
];

/// The most fields one kind may have: a card of the workspace's own is a
/// handful of lines, not a second form.
pub const MOST_FIELDS: usize = 30;

/// A write whose record is not in the database. Thrown inside the transaction
/// that would have created the value, so nothing is left behind.
const NO_SUCH_RECORD: &str = "{\"code\":\"fields.no_such_record\",\"field\":\"id\"}";

/// A kind of record a field may be added to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Kind {
    /// As the chain names it: `partner`.
    pub kind: &'static str,
    /// The module whose screen it is, whose permissions guard its values.
    pub module: &'static str,
}

/// What the server hands this: the kinds of this build, which only it can
/// read, since only it knows its screens.
#[derive(Clone, Copy)]
pub struct Build {
    pub kinds: fn() -> &'static [Kind],
}

static BUILD: OnceLock<Build> = OnceLock::new();

/// The kinds of this build. A build that handed none (a test of the platform
/// alone) has none, and a field can be added to nothing.
pub fn kinds() -> &'static [Kind] {
    BUILD.get().map_or(&[], |build| (build.kinds)())
}

fn module_of_kind(kind: &str) -> Result<&'static str> {
    kinds()
        .iter()
        .find(|known| known.kind == kind)
        .map(|known| known.module)
        .ok_or_else(|| {
            AppError::new("fields.no_such_kind")
                .with("kind", kind)
                .on_field("kind")
        })
}

/// Whether this person may read, or change, a record of this kind: the
/// workspace has its module, and the person's role reaches its permission.
fn allowed(ctx: &Ctx, kind: &str, write: bool) -> Result<()> {
    let module = module_of_kind(kind)?;
    let permission = format!("{module}.{}", if write { "write" } else { "read" });
    if !ctx.may_use(&permission) {
        return Err(AppError::forbidden("entitlement.not_enabled").with("module", module));
    }
    if !crate::permission::allows_for(ctx.principal(), &permission) {
        return Err(AppError::forbidden("action.not_allowed").with("permission", permission));
    }
    Ok(())
}

/// One field, as its screens show it.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Field {
    pub id: String,
    pub kind: String,
    pub key: String,
    pub label: String,
    #[serde(rename = "type")]
    pub shape: String,
    /// As the person typed them, joined, so the box that edits them reads back
    /// what it was given. Kept as a list.
    #[serde(serialize_with = "choices_as_typed")]
    pub choices: Vec<String>,
    pub searched: bool,
    pub personal: bool,
    pub rule: Option<String>,
    pub position: i64,
    pub version: i64,
}

fn choices_as_typed<S: serde::Serializer>(
    choices: &[String],
    serializer: S,
) -> std::result::Result<S::Ok, S::Error> {
    serializer.serialize_str(&choices.join(", "))
}

const FIELDS: &str = "record::id(id) AS id, kind, key, label, type, choices, searched, \
     personal, rule, position, version";

fn from_rows<T: serde::de::DeserializeOwned>(rows: Vec<serde_json::Value>) -> Result<Vec<T>> {
    rows.into_iter()
        .map(|row| serde_json::from_value(row).map_err(|_| AppError::internal("fields.unreadable")))
        .collect()
}

/// One definition by id.
pub async fn get(handle: &Handle, id: &str) -> Result<Field> {
    let mut response = handle
        .conn()
        .query(format!(
            "SELECT {FIELDS} FROM type::record('custom_field', $id)"
        ))
        .bind(("id", id.to_string()))
        .await
        .map_err(AppError::from)?;
    let found: Vec<serde_json::Value> = response.take(0).map_err(AppError::from)?;
    from_rows(found)?
        .into_iter()
        .next()
        .ok_or_else(|| AppError::not_found("fields.no_such_field").with("id", id))
}

/// A kind's fields, in their order.
pub async fn of_kind(handle: &Handle, kind: &str) -> Result<Vec<Field>> {
    let mut response = handle
        .conn()
        .query(format!(
            "SELECT {FIELDS} FROM custom_field WHERE kind = $kind ORDER BY position ASC, id ASC"
        ))
        .bind(("kind", kind.to_string()))
        .await
        .map_err(AppError::from)?;
    let found: Vec<serde_json::Value> = response.take(0).map_err(AppError::from)?;
    from_rows(found)
}

/// A page of every definition, by kind.
pub async fn list(handle: &Handle, page: &Page) -> Result<Listing<Field>> {
    let mut filter = Vec::new();
    if page.searched().is_some() {
        filter.push(
            "fn::fold_key(label) CONTAINS fn::fold_key($query) \
             OR fn::fold_key(kind) CONTAINS fn::fold_key($query)",
        );
    }
    let listing: Listing<serde_json::Value> = crate::page::read(
        handle,
        Source {
            table: "custom_field",
            fields: FIELDS,
            order_by: "kind",
            sort_key: SortKey::Text,
            newest_first: false,
            filter: &filter,
        },
        page,
        page.query_binds(),
        |row: &serde_json::Value| {
            Cursor::at(
                row["kind"].as_str().unwrap_or_default().to_string(),
                row["id"].as_str().unwrap_or_default().to_string(),
            )
        },
    )
    .await?;
    Ok(Listing {
        rows: from_rows(listing.rows)?,
        next_cursor: listing.next_cursor,
    })
}

/// The ids of the records of `kind` whose searched fields hold the word a
/// list was searched for: what a module's list adds to its own search,
/// `OR record::id(id) IN $own_found`. Empty when the list was not searched
/// or the kind has no searched field, which costs one small read.
pub async fn found(handle: &Handle, kind: &str, page: &Page) -> Result<Vec<String>> {
    let Some(query) = page.searched() else {
        return Ok(Vec::new());
    };
    let mut response = handle
        .conn()
        .query(
            "LET $keys = (SELECT VALUE key FROM custom_field WHERE kind = $kind AND searched = true);
             -- One row comes back as the value itself, not an array of one.
             LET $keys = IF type::is_array($keys) { $keys } ELSE IF $keys = NONE { [] } ELSE { [$keys] };
             RETURN IF array::len($keys) = 0 { [] } ELSE {
                 (SELECT VALUE record FROM custom_value
                  WHERE kind = $kind
                        AND array::len(object::entries(values).filter(|$e|
                             $e[0] IN $keys
                             AND fn::fold_key(<string> ($e[1] ?? '')) CONTAINS fn::fold_key($query))) > 0)
             };",
        )
        .bind(("kind", kind.to_string()))
        .bind(("query", query.to_string()))
        .await
        .map_err(AppError::from)?;
    // One match comes back as the id itself; several, as an array.
    let ids: Option<serde_json::Value> = response.take(2).map_err(AppError::from)?;
    Ok(match ids.unwrap_or(serde_json::Value::Null) {
        serde_json::Value::Array(rows) => rows
            .into_iter()
            .filter_map(|row| row.as_str().map(str::to_string))
            .collect(),
        serde_json::Value::String(one) => vec![one],
        _ => Vec::new(),
    })
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewField {
    pub kind: String,
    pub key: String,
    pub label: String,
    #[serde(rename = "type")]
    pub shape: String,
    /// A choice's options, one to a line or separated by commas.
    #[serde(default)]
    pub choices: Option<String>,
    #[serde(default)]
    pub searched: bool,
    #[serde(default)]
    pub personal: bool,
    #[serde(default)]
    pub rule: Option<String>,
    #[serde(default)]
    pub position: Option<i64>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FieldChange {
    pub id: String,
    pub version: i64,
    #[serde(default, deserialize_with = "crate::wire::mentioned")]
    pub label: Option<String>,
    #[serde(default, deserialize_with = "crate::wire::mentioned")]
    pub choices: Option<Option<String>>,
    #[serde(default, deserialize_with = "crate::wire::mentioned")]
    pub searched: Option<bool>,
    #[serde(default, deserialize_with = "crate::wire::mentioned")]
    pub personal: Option<bool>,
    #[serde(default, deserialize_with = "crate::wire::mentioned")]
    pub rule: Option<Option<String>>,
    #[serde(default, deserialize_with = "crate::wire::mentioned")]
    pub position: Option<i64>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct At {
    pub id: String,
    pub version: i64,
}

fn read_choices(shape: &str, said: Option<&str>) -> Result<Vec<String>> {
    let mut choices: Vec<String> = Vec::new();
    for choice in said
        .unwrap_or_default()
        .split([',', '\n'])
        .map(str::trim)
        .filter(|c| !c.is_empty())
    {
        if choice.chars().count() > 80 {
            return Err(AppError::new("fields.choice_too_long").on_field("choices"));
        }
        if !choices.iter().any(|c| c == choice) {
            choices.push(choice.to_string());
        }
    }
    match (shape == "choice", choices.is_empty()) {
        (true, true) => Err(AppError::new("fields.a_choice_has_options").on_field("choices")),
        (false, false) => Err(AppError::new("fields.choices_are_for_a_choice").on_field("choices")),
        _ => Ok(choices),
    }
}

async fn rule_exists(handle: &Handle, rule: Option<&str>) -> Result<()> {
    if let Some(rule) = rule
        && crate::rules::by_key(handle, rule).await?.is_none()
    {
        return Err(AppError::new("rules.no_such_table")
            .with("key", rule)
            .on_field("rule"));
    }
    Ok(())
}

fn taken(err: AppError) -> AppError {
    if err.code == "db.duplicate" {
        AppError::new("fields.key_taken").on_field("key")
    } else {
        err
    }
}

pub async fn define(handle: &Handle, new: NewField) -> Result<Field> {
    let kind = new.kind.trim().to_string();
    module_of_kind(&kind)?;
    let key = new.key.trim().to_lowercase();
    if !crate::rules::plain(&key) {
        return Err(AppError::new("fields.key_not_a_plain_word").on_field("key"));
    }
    // What a record's own fields are corrected under (`shown`).
    if key == "id" || key == "version" {
        return Err(AppError::new("fields.key_taken").on_field("key"));
    }
    if !TYPES.iter().any(|(shape, _)| *shape == new.shape) {
        return Err(AppError::new("fields.no_such_type")
            .with("type", &new.shape)
            .on_field("type"));
    }
    let label = tidy(Some(new.label))
        .ok_or_else(|| AppError::new("fields.label_required").on_field("label"))?;
    let choices = read_choices(&new.shape, new.choices.as_deref())?;
    let rule = tidy(new.rule);
    rule_exists(handle, rule.as_deref()).await?;
    let now = of_kind(handle, &kind).await?;
    if now.len() >= MOST_FIELDS {
        return Err(AppError::new("fields.too_many").with("most", MOST_FIELDS));
    }
    let position = new
        .position
        .unwrap_or_else(|| now.iter().map(|f| f.position).max().unwrap_or(0) + 10);
    let id = crate::ids::new_id();
    handle
        .guarded(
            "CREATE type::record('custom_field', $id) SET
                 kind = $kind, key = $key, label = $label, type = $type, choices = $choices,
                 searched = $searched, personal = $personal, rule = $rule ?? NONE,
                 position = $position",
        )
        .bind("id", &id)
        .bind("kind", &kind)
        .bind("key", &key)
        .bind("label", &label)
        .bind("type", &new.shape)
        .bind("choices", &choices)
        .bind("searched", new.searched)
        .bind("personal", new.personal)
        .bind("rule", rule)
        .bind("position", position)
        .run()
        .await
        .map_err(taken)?;
    get(handle, &id).await
}

pub async fn change(handle: &Handle, change: FieldChange) -> Result<Field> {
    let now = get(handle, &change.id).await?;
    let label = match change.label {
        Some(label) => tidy(Some(label))
            .ok_or_else(|| AppError::new("fields.label_required").on_field("label"))?,
        None => now.label,
    };
    let choices = match change.choices {
        Some(said) => read_choices(&now.shape, said.as_deref())?,
        None => now.choices,
    };
    let rule = match change.rule {
        Some(given) => tidy(given),
        None => now.rule,
    };
    rule_exists(handle, rule.as_deref()).await?;
    let mut committed = handle
        .guarded(
            "UPDATE type::record('custom_field', $id) SET
                 label = $label, choices = $choices, searched = $searched,
                 personal = $personal, rule = $rule ?? NONE, position = $position,
                 version = version + 1
             WHERE version = $version
             RETURN VALUE record::id(id)",
        )
        .bind("id", &change.id)
        .bind("version", change.version)
        .bind("label", &label)
        .bind("choices", &choices)
        .bind("searched", change.searched.unwrap_or(now.searched))
        .bind("personal", change.personal.unwrap_or(now.personal))
        .bind("rule", rule)
        .bind("position", change.position.unwrap_or(now.position))
        .run()
        .await?;
    let wrote: Vec<String> = committed.answer()?;
    if wrote.is_empty() {
        return Err(AppError::new("fields.stale")
            .with("id", &change.id)
            .on_field("version"));
    }
    get(handle, &change.id).await
}

/// Remove a field and every value of it, at the version it was read at.
pub async fn remove(handle: &Handle, at: At) -> Result<Field> {
    let was = get(handle, &at.id).await?;
    let mut committed = handle
        .guarded(
            "LET $gone = (DELETE type::record('custom_field', $id) WHERE version = $version
                 RETURN BEFORE);
             IF array::len($gone) > 0 {
                 UPDATE custom_value
                     SET values = object::from_entries(
                             object::entries(values).filter(|$e| $e[0] != $key)),
                         version = version + 1
                     WHERE kind = $kind AND values[$key] != NONE
             };
             RETURN array::len($gone);",
        )
        .bind("id", &at.id)
        .bind("version", at.version)
        .bind("kind", &was.kind)
        .bind("key", &was.key)
        .run()
        .await?;
    let removed: Option<i64> = committed.answer()?;
    if removed.unwrap_or(0) == 0 {
        return Err(AppError::new("fields.stale")
            .with("id", &at.id)
            .on_field("version"));
    }
    Ok(was)
}

/// A record's values, and the version they were read at: zero for a record
/// nothing was written for yet.
async fn values_of(
    handle: &Handle,
    kind: &str,
    record: &str,
) -> Result<(serde_json::Map<String, serde_json::Value>, i64)> {
    let mut response = handle
        .conn()
        .query(
            "SELECT values, version FROM custom_value WHERE kind = $kind AND record = $record LIMIT 1",
        )
        .bind(("kind", kind.to_string()))
        .bind(("record", record.to_string()))
        .await
        .map_err(AppError::from)?;
    let found: Vec<serde_json::Value> = response.take(0).map_err(AppError::from)?;
    Ok(found
        .into_iter()
        .next()
        .map(|row| {
            (
                row["values"].as_object().cloned().unwrap_or_default(),
                row["version"].as_i64().unwrap_or(1),
            )
        })
        .unwrap_or_default())
}

/// The id a record's own fields are corrected under, which says what it is:
/// `partner:<id>`.
fn joined(kind: &str, record: &str) -> String {
    format!("{kind}:{record}")
}

fn split(id: &str) -> Result<(&str, &str)> {
    id.split_once(':')
        .filter(|(kind, record)| crate::rules::plain(kind) && !record.is_empty())
        .ok_or_else(|| AppError::new("fields.no_such_record").on_field("id"))
}

/// A record's own fields as its screen shows them: the values, at their
/// version, under an id that names the kind (`record`), and a row for each
/// field, with the box it is corrected in (`rows`). A field answered by a
/// rule is read, never typed.
pub async fn shown(ctx: &Ctx, kind: &str, record: &str) -> Result<serde_json::Value> {
    allowed(ctx, kind, false)?;
    let handle = ctx.handle();
    let defined = of_kind(handle, kind).await?;
    let (values, version) = values_of(handle, kind, record).await?;
    let mut shown = serde_json::Map::new();
    shown.insert("id".into(), joined(kind, record).into());
    shown.insert("version".into(), version.into());
    let mut rows = Vec::new();
    for field in &defined {
        let value = match &field.rule {
            Some(rule) => crate::rules::answer(handle, rule, &values)
                .await
                .ok()
                .flatten()
                .map(serde_json::Value::String),
            None => values.get(&field.key).cloned(),
        };
        let value = cleaned_for_draw(field, value);
        shown.insert(field.key.clone(), value.unwrap_or(serde_json::Value::Null));
        let mut row = serde_json::json!({ "field": field.key, "label": field.label });
        if field.shape == "day" {
            row["format"] = "date".into();
        }
        if field.shape == "html" {
            row["format"] = "html".into();
        }
        if field.rule.is_none() {
            let input = TYPES
                .iter()
                .find(|(shape, _)| *shape == field.shape)
                .map_or("text", |(_, input)| *input);
            let mut edit = serde_json::json!({ "input": input });
            if field.shape == "choice" {
                edit["options"] = serde_json::json!(field.choices);
                edit["optionPrefix"] = "".into();
            }
            row["edit"] = edit;
        }
        rows.push(row);
    }
    Ok(serde_json::json!({
        "record": shown,
        "rows": rows,
        "any": !defined.is_empty(),
    }))
}

/// A value checked against its field's type, as it is kept: text as it was
/// typed, a number as a decimal written plainly, a day as `YYYY-MM-DD`, a
/// choice one of its options. Nothing, and an empty box, clear it.
fn checked(field: &Field, value: &serde_json::Value) -> Result<Option<String>> {
    let text = match value {
        serde_json::Value::Null => return Ok(None),
        serde_json::Value::String(text) => text.trim().to_string(),
        serde_json::Value::Number(number) => number.to_string(),
        _ => {
            return Err(AppError::new("fields.not_a_value").on_field(&field.key));
        }
    };
    if text.is_empty() {
        return Ok(None);
    }
    let refused = |code: &str| AppError::new(code).on_field(&field.key);
    match field.shape.as_str() {
        "text" if text.chars().count() > 500 => Err(refused("fields.too_long")),
        "number" => text
            .parse::<rust_decimal::Decimal>()
            .map(|n| Some(n.normalize().to_string()))
            .map_err(|_| refused("fields.not_a_number")),
        "day" => chrono::NaiveDate::parse_from_str(&text, "%Y-%m-%d")
            .map(|day| Some(day.to_string()))
            .map_err(|_| refused("fields.not_a_day")),
        "choice" if !field.choices.contains(&text) => Err(refused("fields.not_one_of_its_choices")),
        "html" => {
            let clean = clean_html(&text);
            if clean.trim().is_empty() {
                Ok(None)
            } else if clean.chars().count() > 8_000 {
                Err(refused("fields.too_long"))
            } else {
                Ok(Some(clean))
            }
        }
        _ => Ok(Some(text)),
    }
}

/// What is safe to draw. Ammonia's defaults drop a script, an `on*` attribute
/// and a `javascript:` link (spec 179). Called before a value is stored and
/// again before a screen is handed the value.
pub fn clean_html(src: &str) -> String {
    ammonia::clean(src)
}

fn cleaned_for_draw(field: &Field, value: Option<serde_json::Value>) -> Option<serde_json::Value> {
    if field.shape != "html" {
        return value;
    }
    match value {
        Some(serde_json::Value::String(text)) => {
            let clean = clean_html(&text);
            if clean.trim().is_empty() {
                None
            } else {
                Some(serde_json::Value::String(clean))
            }
        }
        other => other,
    }
}

/// Correct a record's own fields, at the version they were read at: what was
/// named, and nothing else. A record with nothing written yet is at version
/// zero, and its first value writes its row.
pub async fn set(ctx: &Ctx, input: serde_json::Value) -> Result<serde_json::Value> {
    let serde_json::Value::Object(mut given) = input else {
        return Err(AppError::new("fields.no_such_record").on_field("id"));
    };
    let id = given
        .remove("id")
        .and_then(|id| id.as_str().map(str::to_string))
        .ok_or_else(|| AppError::new("fields.no_such_record").on_field("id"))?;
    let version = given
        .remove("version")
        .and_then(|v| v.as_i64())
        .ok_or_else(|| AppError::new("fields.values_stale").on_field("version"))?;
    let (kind, record) = split(&id)?;
    allowed(ctx, kind, true)?;
    let handle = ctx.handle();
    let defined = of_kind(handle, kind).await?;
    let (mut values, now) = values_of(handle, kind, record).await?;
    ctx.remember(&serde_json::Value::Object(values.clone()));
    if now != version {
        return Err(AppError::new("fields.values_stale")
            .with("id", &id)
            .on_field("version"));
    }
    for (key, value) in &given {
        let field = defined
            .iter()
            .find(|field| &field.key == key)
            .ok_or_else(|| AppError::new("fields.no_such_field").on_field(key))?;
        if field.rule.is_some() {
            return Err(AppError::new("fields.answered_by_a_rule").on_field(key));
        }
        if field.personal {
            // Somebody's: in the chain as set, changed or cleared, never as
            // what it was set to (decision 5).
            ctx.personal_too(key);
        }
        match checked(field, value)? {
            Some(kept) => values.insert(key.clone(), kept.into()),
            None => values.remove(key),
        };
    }
    // The unique index over the kind and the record refuses a second first
    // write, which is somebody else's: stale, as an update would be.
    // A value whose record is not there is an orphan: the same transaction
    // refuses it, so the row is never written.
    let mut committed = if now == 0 {
        handle.guarded(format!(
            "IF record::exists(type::record($kind, $record)) = false {{ THROW '{NO_SUCH_RECORD}' }};
             CREATE custom_value SET kind = $kind, record = $record, values = $values
             RETURN VALUE version"
        ))
    } else {
        handle.guarded(format!(
            "IF record::exists(type::record($kind, $record)) = false {{ THROW '{NO_SUCH_RECORD}' }};
             UPDATE custom_value SET values = $values, version = version + 1
             WHERE kind = $kind AND record = $record AND version = $version
             RETURN VALUE version"
        ))
    }
    .bind("kind", kind)
    .bind("record", record)
    .bind("values", serde_json::Value::Object(values.clone()))
    .bind("version", version)
    .run()
    .await
    .map_err(|err| {
        if err.code == "db.duplicate" {
            AppError::new("fields.values_stale").on_field("version")
        } else {
            err
        }
    })?;
    let wrote: Vec<i64> = committed.answer()?;
    let Some(version) = wrote.first().copied() else {
        return Err(AppError::new("fields.values_stale")
            .with("id", &id)
            .on_field("version"));
    };
    let mut answer = values;
    answer.insert("id".into(), id.into());
    answer.insert("version".into(), version.into());
    Ok(serde_json::Value::Object(answer))
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ById {
    id: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct OfRecord {
    kind: String,
    /// The record's id, as the screen about it was opened with.
    id: String,
}

fn out<T: Serialize>(value: T) -> Result<serde_json::Value> {
    serde_json::to_value(value).map_err(|_| AppError::internal("action.bad_output"))
}

/// The actions of the fields of the workspace's own.
pub fn definitions(build: Build) -> Vec<ActionDef> {
    let _ = BUILD.set(build);
    vec![
        ActionDef {
            name: "fields.defined",
            permission: ADMIN,
            kind: ActionKind::Read,
            confirm: false,
            script_safe: false,
            summary: "A page of the fields of the workspace's own, by kind of record",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let page: Page = crate::wire::read(input)?;
                    out(list(ctx.handle(), &page).await?)
                })
            },
        },
        ActionDef {
            name: "fields.field",
            permission: ADMIN,
            kind: ActionKind::Read,
            confirm: false,
            script_safe: false,
            summary: "One field of the workspace's own by id",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let asked: ById = crate::wire::read(input)?;
                    out(get(ctx.handle(), &asked.id).await?)
                })
            },
        },
        ActionDef {
            name: "fields.kinds",
            permission: ADMIN,
            kind: ActionKind::Read,
            confirm: false,
            script_safe: false,
            summary: "The kinds of record this workspace may add a field to",
            personal: &[],
            handler: |ctx, _| {
                Box::pin(async move {
                    let rows: Vec<serde_json::Value> = kinds()
                        .iter()
                        .filter(|known| ctx.may_use(&format!("{}.read", known.module)))
                        .map(|known| serde_json::json!({ "kind": known.kind }))
                        .collect();
                    out(serde_json::json!({ "rows": rows, "nextCursor": null }))
                })
            },
        },
        ActionDef {
            name: "fields.of",
            permission: READ,
            kind: ActionKind::Read,
            confirm: false,
            script_safe: false,
            summary: "A record's fields of the workspace's own, and the boxes they are corrected in",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let asked: OfRecord = crate::wire::read(input)?;
                    shown(&ctx, &asked.kind, &asked.id).await
                })
            },
        },
        ActionDef {
            name: "fields.set",
            permission: WRITE,
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Correct a record's fields of the workspace's own, at the version read",
            personal: &[],
            handler: |ctx, input| Box::pin(async move { set(&ctx, input).await }),
        },
        ActionDef {
            name: "fields.define",
            permission: CONFIGURE,
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Add a field of the workspace's own to a kind of record",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let new: NewField = crate::wire::read(input)?;
                    out(define(ctx.handle(), new).await?)
                })
            },
        },
        ActionDef {
            name: "fields.change",
            permission: CONFIGURE,
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Change a field's label, choices, search, personal mark, rule or place",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let asked: FieldChange = crate::wire::read(input)?;
                    ctx.remember(&get(ctx.handle(), &asked.id).await?);
                    out(change(ctx.handle(), asked).await?)
                })
            },
        },
        ActionDef {
            name: "fields.remove",
            permission: CONFIGURE,
            kind: ActionKind::Write,
            confirm: true,
            script_safe: false,
            summary: "Remove a field of the workspace's own and every value of it",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let at: At = crate::wire::read(input)?;
                    ctx.remember(&get(ctx.handle(), &at.id).await?);
                    out(remove(ctx.handle(), at).await?)
                })
            },
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn field(shape: &str, choices: &[&str]) -> Field {
        Field {
            id: "f".into(),
            kind: "partner".into(),
            key: "k".into(),
            label: "K".into(),
            shape: shape.into(),
            choices: choices.iter().map(|c| (*c).to_string()).collect(),
            searched: false,
            personal: false,
            rule: None,
            position: 0,
            version: 1,
        }
    }

    #[test]
    fn a_value_is_kept_as_its_type_says() {
        let number = field("number", &[]);
        assert_eq!(
            checked(&number, &"1500.50".into()).expect("a number"),
            Some("1500.5".into())
        );
        assert_eq!(
            checked(&number, &"many".into()).expect_err("words").code,
            "fields.not_a_number"
        );
        let day = field("day", &[]);
        assert_eq!(
            checked(&day, &"2026-10-18".into()).expect("a day"),
            Some("2026-10-18".into())
        );
        assert!(checked(&day, &"18.10.2026".into()).is_err());
        let choice = field("choice", &["food", "textile"]);
        assert_eq!(
            checked(&choice, &"food".into()).expect("one of them"),
            Some("food".into())
        );
        assert_eq!(
            checked(&choice, &"steel".into())
                .expect_err("not one of them")
                .code,
            "fields.not_one_of_its_choices"
        );
        assert_eq!(checked(&choice, &"".into()).expect("cleared"), None);
        assert_eq!(
            checked(&choice, &serde_json::Value::Null).expect("cleared"),
            None
        );
    }

    #[test]
    fn html_is_stored_without_a_script_an_event_or_a_javascript_link() {
        let html = field("html", &[]);
        let dirty = concat!(
            r#"<p onclick="alert(1)">Hello</p>"#,
            "<script>alert(1)</script>",
            r#"<a href="javascript:alert(1)">go</a>"#,
        );
        let kept = checked(&html, &dirty.into())
            .expect("stored")
            .expect("text");
        let lower = kept.to_lowercase();
        assert!(!lower.contains("<script"), "{kept}");
        assert!(!lower.contains("onclick"), "{kept}");
        assert!(!lower.contains("javascript:"), "{kept}");
        assert!(kept.contains("Hello"), "{kept}");
        let drawn =
            cleaned_for_draw(&html, Some(serde_json::Value::String(dirty.into()))).expect("drawn");
        let drawn = drawn.as_str().expect("string");
        assert_eq!(drawn, kept);
        assert_eq!(
            checked(&html, &"<script>alert(1)</script>".into()).expect("only a script"),
            None
        );
    }

    #[test]
    fn a_choice_has_options_and_nothing_else_does() {
        assert_eq!(
            read_choices("choice", Some("food, textile\nfood")).expect("two"),
            vec!["food".to_string(), "textile".into()]
        );
        assert!(read_choices("choice", None).is_err());
        assert!(read_choices("text", Some("a")).is_err());
        assert!(read_choices("text", Some("")).expect("none").is_empty());
    }
}
