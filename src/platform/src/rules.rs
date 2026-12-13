//! Tables of the owner's that answer a value from conditions (spec 134,
//! decision 3).
//!
//! A customer's group and an amount give a discount; an amount gives who
//! approves. A table names the inputs its conditions read; each row says, on
//! some of them, *equal*, *in* or *between*, and what it answers. The first
//! row whose conditions all hold answers, in the order the owner put them;
//! none does, and the table's default does, or nothing.
//!
//! Read by an approval tier, whose first step may be the table's answer
//! (`approval::policy_for`), and by a field of the workspace's own, whose
//! value may be (`fields`). Nothing here runs anything: a table answers a
//! word, and what reads it decides what the word means.
//!
//! **The conditions are written as a person says them**, one to a line or
//! separated by `;`: `group = gold`, `group in gold, silver`,
//! `amount between 0 and 999.99`. A form has no box that holds a list of
//! conditions, and a person reading the table back reads what they wrote.
//! The server makes them into conditions once, when they are saved, and
//! refuses a line it cannot read or an input the table does not have.

use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

use crate::context::Ctx;
use crate::db::Handle;
use crate::error::{AppError, Result};
use crate::page::{Cursor, Listing, Page, SortKey, Source};
use crate::registry::{ActionDef, ActionKind};
use crate::wire::tidy;

/// Who reads the tables: the owner and the managers, as the tiers.
pub const READ: &str = "rules.admin";

/// Who changes them: the owner alone (`permission::Verb::Unknown`).
pub const CONFIGURE: &str = "rules.configure";

/// The most rows one table holds. A table a person keeps by hand is a
/// handful; a thousand rows is a spreadsheet that belongs in a module.
pub const MOST_ROWS: usize = 200;

/// One condition on one input.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "lowercase")]
pub enum Condition {
    Equal {
        input: String,
        value: String,
    },
    In {
        input: String,
        values: Vec<String>,
    },
    Between {
        input: String,
        from: String,
        to: String,
    },
}

impl Condition {
    fn input(&self) -> &str {
        match self {
            Condition::Equal { input, .. }
            | Condition::In { input, .. }
            | Condition::Between { input, .. } => input,
        }
    }

    /// Whether it holds for these inputs. An input not given holds nothing.
    pub fn holds(&self, inputs: &serde_json::Map<String, serde_json::Value>) -> bool {
        let Some(given) = inputs.get(self.input()).and_then(said) else {
            return false;
        };
        match self {
            Condition::Equal { value, .. } => same(&given, value),
            Condition::In { values, .. } => values.iter().any(|value| same(&given, value)),
            Condition::Between { from, to, .. } => {
                match (number(&given), number(from), number(to)) {
                    (Some(given), Some(from), Some(to)) => from <= given && given <= to,
                    // Not numbers: compared as written, which is the order of
                    // a day written `2026-10-18`.
                    _ => from.as_str() <= given.as_str() && given.as_str() <= to.as_str(),
                }
            }
        }
    }
}

/// An input's value as text: a word, a number or a yes.
fn said(value: &serde_json::Value) -> Option<String> {
    match value {
        serde_json::Value::String(text) => Some(text.trim().to_string()),
        serde_json::Value::Number(number) => Some(number.to_string()),
        serde_json::Value::Bool(flag) => Some(flag.to_string()),
        _ => None,
    }
}

fn number(text: &str) -> Option<Decimal> {
    text.trim().parse::<Decimal>().ok()
}

/// Two values the same: as numbers where both are (`1000` is `1000.00`),
/// and otherwise as words, whatever their capitals.
fn same(given: &str, value: &str) -> bool {
    match (number(given), number(value)) {
        (Some(a), Some(b)) => a == b,
        _ => fold(given) == fold(value),
    }
}

fn fold(text: &str) -> String {
    text.trim()
        .chars()
        .flat_map(char::to_lowercase)
        // The Turkish capital dotted I lower-cases to an `i` and a combining
        // dot above it, and nobody types the dot.
        .filter(|c| *c != '\u{0307}')
        .collect()
}

/// A plain word: what a key and an input name are.
pub fn plain(word: &str) -> bool {
    let mut chars = word.chars();
    chars.next().is_some_and(|c| c.is_ascii_lowercase())
        && word.len() <= 40
        && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

/// The conditions a person wrote, made into conditions on `inputs`. Nothing
/// written is a row that always holds: a last row that catches the rest.
pub fn read_conditions(when: &str, inputs: &[String]) -> Result<Vec<Condition>> {
    let mut conditions = Vec::new();
    for clause in when
        .split(['\n', ';'])
        .map(str::trim)
        .filter(|c| !c.is_empty())
    {
        let unreadable = || {
            AppError::new("rules.condition_unreadable")
                .with("clause", clause)
                .on_field("when")
        };
        let lower = clause.to_lowercase();
        let condition = if let Some(at) = lower.find(" between ") {
            let input = clause[..at].trim().to_lowercase();
            let rest = &clause[at + " between ".len()..];
            let and = rest.to_lowercase().find(" and ").ok_or_else(unreadable)?;
            let (from, to) = (rest[..and].trim(), rest[and + " and ".len()..].trim());
            if from.is_empty() || to.is_empty() {
                return Err(unreadable());
            }
            // Numbers only: `holds` needs the low end first, and a reversed
            // pair is saved and then never matches. Words stay as written,
            // which is how a day (`2026-10-18`) is ordered.
            if let (Some(start), Some(end)) = (number(from), number(to))
                && start > end
            {
                return Err(unreadable());
            }
            Condition::Between {
                input,
                from: from.to_string(),
                to: to.to_string(),
            }
        } else if let Some(at) = lower.find(" in ") {
            let input = clause[..at].trim().to_lowercase();
            let values: Vec<String> = clause[at + " in ".len()..]
                .split(',')
                .map(str::trim)
                .filter(|v| !v.is_empty())
                .map(str::to_string)
                .collect();
            if values.is_empty() {
                return Err(unreadable());
            }
            Condition::In { input, values }
        } else if let Some((input, value)) = clause.split_once('=') {
            let value = value.trim();
            if value.is_empty() {
                return Err(unreadable());
            }
            Condition::Equal {
                input: input.trim().to_lowercase(),
                value: value.to_string(),
            }
        } else {
            return Err(unreadable());
        };
        if !inputs.iter().any(|name| name == condition.input()) {
            return Err(AppError::new("rules.no_such_input")
                .with("input", condition.input())
                .on_field("when"));
        }
        conditions.push(condition);
    }
    Ok(conditions)
}

/// The inputs a person named, one plain word each, separated by commas.
fn read_inputs(said: &str) -> Result<Vec<String>> {
    let mut inputs: Vec<String> = Vec::new();
    for name in said.split([',', '\n']).map(|n| n.trim().to_lowercase()) {
        if name.is_empty() {
            continue;
        }
        if !plain(&name) {
            return Err(AppError::new("rules.input_not_a_plain_word")
                .with("input", name)
                .on_field("inputs"));
        }
        if !inputs.contains(&name) {
            inputs.push(name);
        }
    }
    if inputs.is_empty() || inputs.len() > 8 {
        return Err(AppError::new("rules.inputs_one_to_eight").on_field("inputs"));
    }
    Ok(inputs)
}

/// One table, as its screens show it.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Table {
    pub id: String,
    pub key: String,
    pub name: String,
    /// As the person typed them, joined. Kept as a list.
    #[serde(serialize_with = "inputs_as_typed")]
    pub inputs: Vec<String>,
    pub default: Option<String>,
    pub version: i64,
}

/// One row of a table.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Row {
    pub id: String,
    pub position: i64,
    pub when: String,
    pub answer: String,
    pub version: i64,
    #[serde(default, skip_serializing)]
    pub conditions: Vec<Condition>,
}

fn inputs_as_typed<S: serde::Serializer>(
    inputs: &[String],
    serializer: S,
) -> std::result::Result<S::Ok, S::Error> {
    serializer.serialize_str(&inputs.join(", "))
}

const TABLE_FIELDS: &str = "record::id(id) AS id, key, name, inputs, default, version";
const ROW_FIELDS: &str = "record::id(id) AS id, position, when, answer, version, conditions";

fn from_rows<T: serde::de::DeserializeOwned>(rows: Vec<serde_json::Value>) -> Result<Vec<T>> {
    rows.into_iter()
        .map(|row| serde_json::from_value(row).map_err(|_| AppError::internal("rules.unreadable")))
        .collect()
}

fn one_table(found: Vec<serde_json::Value>) -> Result<Option<Table>> {
    Ok(from_rows(found)?.into_iter().next())
}

/// One table by id.
pub async fn get(handle: &Handle, id: &str) -> Result<Table> {
    let mut response = handle
        .conn()
        .query(format!(
            "SELECT {TABLE_FIELDS} FROM type::record('rule_table', $id)"
        ))
        .bind(("id", id.to_string()))
        .await
        .map_err(AppError::from)?;
    let found: Vec<serde_json::Value> = response.take(0).map_err(AppError::from)?;
    one_table(found)?.ok_or_else(|| AppError::not_found("rules.no_such_table").with("id", id))
}

/// One table by key, or none.
pub async fn by_key(handle: &Handle, key: &str) -> Result<Option<Table>> {
    let mut response = handle
        .conn()
        .query(format!(
            "SELECT {TABLE_FIELDS} FROM rule_table WHERE key = $key LIMIT 1"
        ))
        .bind(("key", key.to_string()))
        .await
        .map_err(AppError::from)?;
    let found: Vec<serde_json::Value> = response.take(0).map_err(AppError::from)?;
    one_table(found)
}

/// A table's rows, in the order they are asked.
pub async fn rows_of(handle: &Handle, table: &str) -> Result<Vec<Row>> {
    let mut response = handle
        .conn()
        .query(format!(
            "SELECT {ROW_FIELDS} FROM rule_row
             WHERE table = type::record('rule_table', $table)
             ORDER BY position ASC, id ASC"
        ))
        .bind(("table", table.to_string()))
        .await
        .map_err(AppError::from)?;
    let found: Vec<serde_json::Value> = response.take(0).map_err(AppError::from)?;
    from_rows(found)
}

/// What a table answers for these inputs: the first row whose conditions all
/// hold, or the default, or nothing. A table nobody has is refused by name,
/// because a tier or a field that names one counts on its answer.
pub async fn answer(
    handle: &Handle,
    key: &str,
    inputs: &serde_json::Map<String, serde_json::Value>,
) -> Result<Option<String>> {
    let table = by_key(handle, key)
        .await?
        .ok_or_else(|| AppError::not_found("rules.no_such_table").with("key", key))?;
    let rows = rows_of(handle, &table.id).await?;
    Ok(first_answer(&rows, inputs).or(table.default))
}

/// The answer of the first row whose conditions all hold.
pub fn first_answer(
    rows: &[Row],
    inputs: &serde_json::Map<String, serde_json::Value>,
) -> Option<String> {
    rows.iter()
        .find(|row| row.conditions.iter().all(|c| c.holds(inputs)))
        .map(|row| row.answer.clone())
}

/// A page of the tables, by key.
pub async fn list(handle: &Handle, page: &Page) -> Result<Listing<Table>> {
    let mut filter = Vec::new();
    if page.searched().is_some() {
        filter.push(
            "fn::fold_key(name) CONTAINS fn::fold_key($query) \
             OR fn::fold_key(key) CONTAINS fn::fold_key($query)",
        );
    }
    let listing: Listing<serde_json::Value> = crate::page::read(
        handle,
        Source {
            table: "rule_table",
            fields: TABLE_FIELDS,
            order_by: "key",
            sort_key: SortKey::Text,
            newest_first: false,
            filter: &filter,
        },
        page,
        page.query_binds(),
        |row: &serde_json::Value| {
            Cursor::at(
                row["key"].as_str().unwrap_or_default().to_string(),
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

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewTable {
    pub key: String,
    pub name: String,
    /// The inputs, separated by commas.
    pub inputs: String,
    #[serde(default)]
    pub default: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TableChange {
    pub id: String,
    pub version: i64,
    #[serde(default, deserialize_with = "crate::wire::mentioned")]
    pub name: Option<String>,
    #[serde(default, deserialize_with = "crate::wire::mentioned")]
    pub default: Option<Option<String>>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct At {
    pub id: String,
    pub version: i64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewRow {
    /// The table's id: the screen about the table sends it as `id`.
    #[serde(alias = "table")]
    pub id: String,
    #[serde(default)]
    pub when: Option<String>,
    pub answer: String,
    #[serde(default)]
    pub position: Option<i64>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RowChange {
    pub id: String,
    pub version: i64,
    #[serde(default, deserialize_with = "crate::wire::mentioned")]
    pub when: Option<Option<String>>,
    #[serde(default, deserialize_with = "crate::wire::mentioned")]
    pub answer: Option<String>,
    #[serde(default, deserialize_with = "crate::wire::mentioned")]
    pub position: Option<i64>,
}

/// A key taken, answered in words.
fn taken(err: AppError) -> AppError {
    if err.code == "db.duplicate" {
        AppError::new("rules.key_taken").on_field("key")
    } else {
        err
    }
}

fn stale(code: &str, id: &str) -> AppError {
    AppError::new(code).with("id", id).on_field("version")
}

pub async fn add_table(handle: &Handle, new: NewTable) -> Result<Table> {
    let key = new.key.trim().to_lowercase();
    if !plain(&key) {
        return Err(AppError::new("rules.key_not_a_plain_word").on_field("key"));
    }
    let name = tidy(Some(new.name))
        .ok_or_else(|| AppError::new("rules.name_required").on_field("name"))?;
    let inputs = read_inputs(&new.inputs)?;
    let id = crate::ids::new_id();
    handle
        .guarded(
            "CREATE type::record('rule_table', $id) SET
                 key = $key, name = $name, inputs = $inputs, default = $default ?? NONE",
        )
        .bind("id", &id)
        .bind("key", &key)
        .bind("name", &name)
        .bind("inputs", &inputs)
        .bind("default", tidy(new.default))
        .run()
        .await
        .map_err(taken)?;
    get(handle, &id).await
}

pub async fn change_table(handle: &Handle, change: TableChange) -> Result<Table> {
    let now = get(handle, &change.id).await?;
    let name = match change.name {
        Some(name) => {
            tidy(Some(name)).ok_or_else(|| AppError::new("rules.name_required").on_field("name"))?
        }
        None => now.name,
    };
    let default = match change.default {
        Some(given) => tidy(given),
        None => now.default,
    };
    let mut committed = handle
        .guarded(
            "UPDATE type::record('rule_table', $id) SET
                 name = $name, default = $default ?? NONE, version = version + 1
             WHERE version = $version
             RETURN VALUE record::id(id)",
        )
        .bind("id", &change.id)
        .bind("version", change.version)
        .bind("name", &name)
        .bind("default", default)
        .run()
        .await?;
    let wrote: Vec<String> = committed.answer()?;
    if wrote.is_empty() {
        return Err(stale("rules.stale", &change.id));
    }
    get(handle, &change.id).await
}

/// Remove a table and its rows, unless a tier or a field reads it: those
/// count on its answer, and would be refused for ever after.
pub async fn remove_table(handle: &Handle, at: At) -> Result<Table> {
    let was = get(handle, &at.id).await?;
    let mut committed = handle
        .guarded(
            "LET $table = type::record('rule_table', $id);
             LET $key = (SELECT VALUE key FROM ONLY $table);
             IF count(SELECT id FROM approval_policy WHERE first_step_from = $key) > 0
                OR count(SELECT id FROM custom_field WHERE rule = $key) > 0 {
                 THROW '{\"code\":\"rules.in_use\"}'
             };
             LET $gone = (DELETE $table WHERE version = $version RETURN BEFORE);
             IF array::len($gone) > 0 { DELETE rule_row WHERE table = $table };
             RETURN array::len($gone);",
        )
        .bind("id", &at.id)
        .bind("version", at.version)
        .run()
        .await?;
    let removed: Option<i64> = committed.answer()?;
    if removed.unwrap_or(0) == 0 {
        return Err(stale("rules.stale", &at.id));
    }
    Ok(was)
}

async fn get_row(handle: &Handle, id: &str) -> Result<(Row, String)> {
    let mut response = handle
        .conn()
        .query(format!(
            "SELECT {ROW_FIELDS}, record::id(table) AS table FROM type::record('rule_row', $id)"
        ))
        .bind(("id", id.to_string()))
        .await
        .map_err(AppError::from)?;
    let found: Vec<serde_json::Value> = response.take(0).map_err(AppError::from)?;
    let raw = found
        .into_iter()
        .next()
        .ok_or_else(|| AppError::not_found("rules.no_such_row").with("id", id))?;
    let table = raw["table"].as_str().unwrap_or_default().to_string();
    let row: Row =
        serde_json::from_value(raw).map_err(|_| AppError::internal("rules.unreadable"))?;
    Ok((row, table))
}

pub async fn add_row(handle: &Handle, new: NewRow) -> Result<Row> {
    let table = get(handle, &new.id).await?;
    let when = new.when.unwrap_or_default().trim().to_string();
    let conditions = read_conditions(&when, &table.inputs)?;
    let answer = tidy(Some(new.answer))
        .ok_or_else(|| AppError::new("rules.answer_required").on_field("answer"))?;
    let rows = rows_of(handle, &table.id).await?;
    // After the last, unless the owner said where. The cap is counted in
    // this same statement. The table row is written first so two owners
    // collide and one of them runs again against the row the other added;
    // a count alone does not, because the new rows are different records.
    let position = new
        .position
        .unwrap_or_else(|| rows.iter().map(|row| row.position).max().unwrap_or(0) + 10);
    let id = crate::ids::new_id();
    let refusal =
        format!("{{\"code\":\"rules.too_many_rows\",\"params\":{{\"most\":\"{MOST_ROWS}\"}}}}");
    handle
        .guarded(
            "UPDATE type::record('rule_table', $table) SET version = version + 1;
             LET $n = count(SELECT id FROM rule_row WHERE table = type::record('rule_table', $table));
             IF $n >= $most {
                 THROW $refusal
             };
             CREATE type::record('rule_row', $id) SET
                 table = type::record('rule_table', $table), position = $position,
                 when = $when, conditions = $conditions, answer = $answer;",
        )
        .bind("id", &id)
        .bind("table", &table.id)
        .bind("position", position)
        .bind("when", &when)
        .bind("conditions", &conditions)
        .bind("answer", &answer)
        .bind("most", i64::try_from(MOST_ROWS).unwrap_or(i64::MAX))
        .bind("refusal", refusal)
        .run()
        .await?;
    Ok(get_row(handle, &id).await?.0)
}

pub async fn change_row(handle: &Handle, change: RowChange) -> Result<Row> {
    let (now, table) = get_row(handle, &change.id).await?;
    let table = get(handle, &table).await?;
    let when = match change.when {
        Some(given) => given.unwrap_or_default().trim().to_string(),
        None => now.when,
    };
    let conditions = read_conditions(&when, &table.inputs)?;
    let answer = match change.answer {
        Some(given) => tidy(Some(given))
            .ok_or_else(|| AppError::new("rules.answer_required").on_field("answer"))?,
        None => now.answer,
    };
    let position = change.position.unwrap_or(now.position);
    let mut committed = handle
        .guarded(
            "UPDATE type::record('rule_row', $id) SET
                 when = $when, conditions = $conditions, answer = $answer,
                 position = $position, version = version + 1
             WHERE version = $version
             RETURN VALUE record::id(id)",
        )
        .bind("id", &change.id)
        .bind("version", change.version)
        .bind("when", &when)
        .bind("conditions", &conditions)
        .bind("answer", &answer)
        .bind("position", position)
        .run()
        .await?;
    let wrote: Vec<String> = committed.answer()?;
    if wrote.is_empty() {
        return Err(stale("rules.row_stale", &change.id));
    }
    Ok(get_row(handle, &change.id).await?.0)
}

pub async fn remove_row(handle: &Handle, at: At) -> Result<Row> {
    let (was, _) = get_row(handle, &at.id).await?;
    let mut committed = handle
        .guarded(
            "LET $gone = (DELETE type::record('rule_row', $id) WHERE version = $version
                 RETURN BEFORE);
             RETURN array::len($gone);",
        )
        .bind("id", &at.id)
        .bind("version", at.version)
        .run()
        .await?;
    let removed: Option<i64> = committed.answer()?;
    if removed.unwrap_or(0) == 0 {
        return Err(stale("rules.row_stale", &at.id));
    }
    Ok(was)
}

/// Inputs as a person writes them to try a table: `group = gold; amount = 500`.
fn read_tried(said: &str) -> Result<serde_json::Map<String, serde_json::Value>> {
    let mut inputs = serde_json::Map::new();
    for clause in said
        .split(['\n', ';'])
        .map(str::trim)
        .filter(|c| !c.is_empty())
    {
        let (name, value) = clause.split_once('=').ok_or_else(|| {
            AppError::new("rules.condition_unreadable")
                .with("clause", clause)
                .on_field("inputs")
        })?;
        inputs.insert(
            name.trim().to_lowercase(),
            serde_json::Value::String(value.trim().to_string()),
        );
    }
    Ok(inputs)
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ById {
    id: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Tried {
    id: String,
    #[serde(default)]
    inputs: Option<String>,
}

fn out<T: Serialize>(value: T) -> Result<serde_json::Value> {
    serde_json::to_value(value).map_err(|_| AppError::internal("action.bad_output"))
}

/// The rule tables' actions.
pub fn definitions() -> Vec<ActionDef> {
    vec![
        ActionDef {
            name: "rules.tables",
            permission: READ,
            kind: ActionKind::Read,
            confirm: false,
            script_safe: false,
            summary: "A page of the rule tables, by key",
            personal: &[],
            handler: |ctx: Ctx, input| {
                Box::pin(async move {
                    let page: Page = crate::wire::read(input)?;
                    out(list(ctx.handle(), &page).await?)
                })
            },
        },
        ActionDef {
            name: "rules.table",
            permission: READ,
            kind: ActionKind::Read,
            confirm: false,
            script_safe: false,
            summary: "One rule table by id",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let asked: ById = crate::wire::read(input)?;
                    out(get(ctx.handle(), &asked.id).await?)
                })
            },
        },
        ActionDef {
            name: "rules.rows",
            permission: READ,
            kind: ActionKind::Read,
            confirm: false,
            script_safe: false,
            summary: "A rule table's rows, in the order they are asked",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let asked: ById = crate::wire::read(input)?;
                    let rows = rows_of(ctx.handle(), &asked.id).await?;
                    out(serde_json::json!({ "rows": rows, "nextCursor": null }))
                })
            },
        },
        ActionDef {
            name: "rules.try",
            permission: READ,
            kind: ActionKind::Read,
            confirm: false,
            script_safe: false,
            summary: "What a rule table answers for some inputs",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let tried: Tried = crate::wire::read(input)?;
                    let table = get(ctx.handle(), &tried.id).await?;
                    let inputs = read_tried(tried.inputs.as_deref().unwrap_or_default())?;
                    let answer = answer(ctx.handle(), &table.key, &inputs).await?;
                    let said = match &answer {
                        Some(answer) => serde_json::json!({
                            "code": "rules.answered", "params": { "answer": answer }
                        }),
                        None => serde_json::json!({ "code": "rules.answered_nothing" }),
                    };
                    out(serde_json::json!({
                        "answer": answer,
                        "said": said,
                        "inputs": tried.inputs,
                    }))
                })
            },
        },
        ActionDef {
            name: "rules.add_table",
            permission: CONFIGURE,
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Add a rule table: its key, its name and the inputs it reads",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let new: NewTable = crate::wire::read(input)?;
                    out(add_table(ctx.handle(), new).await?)
                })
            },
        },
        ActionDef {
            name: "rules.change_table",
            permission: CONFIGURE,
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Change a rule table's name or default, at a version",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let change: TableChange = crate::wire::read(input)?;
                    ctx.remember(&get(ctx.handle(), &change.id).await?);
                    out(change_table(ctx.handle(), change).await?)
                })
            },
        },
        ActionDef {
            name: "rules.remove_table",
            permission: CONFIGURE,
            kind: ActionKind::Write,
            confirm: true,
            script_safe: false,
            summary: "Remove a rule table and its rows, when nothing reads it",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let at: At = crate::wire::read(input)?;
                    ctx.remember(&get(ctx.handle(), &at.id).await?);
                    out(remove_table(ctx.handle(), at).await?)
                })
            },
        },
        ActionDef {
            name: "rules.add_row",
            permission: CONFIGURE,
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Add a row to a rule table: its conditions and its answer",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let new: NewRow = crate::wire::read(input)?;
                    out(add_row(ctx.handle(), new).await?)
                })
            },
        },
        ActionDef {
            name: "rules.change_row",
            permission: CONFIGURE,
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Change a rule row's conditions, answer or place, at a version",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let change: RowChange = crate::wire::read(input)?;
                    ctx.remember(&get_row(ctx.handle(), &change.id).await?.0);
                    out(change_row(ctx.handle(), change).await?)
                })
            },
        },
        ActionDef {
            name: "rules.remove_row",
            permission: CONFIGURE,
            kind: ActionKind::Write,
            confirm: true,
            script_safe: false,
            summary: "Remove a row of a rule table, at a version",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let at: At = crate::wire::read(input)?;
                    ctx.remember(&get_row(ctx.handle(), &at.id).await?.0);
                    out(remove_row(ctx.handle(), at).await?)
                })
            },
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn inputs() -> Vec<String> {
        vec!["group".into(), "amount".into()]
    }

    fn given(pairs: &[(&str, serde_json::Value)]) -> serde_json::Map<String, serde_json::Value> {
        pairs
            .iter()
            .map(|(k, v)| ((*k).to_string(), v.clone()))
            .collect()
    }

    #[test]
    fn conditions_are_read_as_a_person_writes_them() {
        let read = read_conditions(
            "group in Gold, silver; amount between 0 and 999.99\ngroup = gold",
            &inputs(),
        )
        .expect("readable");
        assert_eq!(
            read,
            vec![
                Condition::In {
                    input: "group".into(),
                    values: vec!["Gold".into(), "silver".into()]
                },
                Condition::Between {
                    input: "amount".into(),
                    from: "0".into(),
                    to: "999.99".into()
                },
                Condition::Equal {
                    input: "group".into(),
                    value: "gold".into()
                },
            ]
        );
        assert!(read_conditions("", &inputs()).expect("none").is_empty());
        assert_eq!(
            read_conditions("colour = red", &inputs())
                .expect_err("no such input")
                .code,
            "rules.no_such_input"
        );
        assert_eq!(
            read_conditions("amount over 5", &inputs())
                .expect_err("unreadable")
                .code,
            "rules.condition_unreadable"
        );
    }

    /// `100 and 0` is stored today and never matches, because `holds` needs
    /// the low end first. The person who wrote it is told, instead.
    #[test]
    fn an_inverted_number_range_is_refused() {
        let err = read_conditions("amount between 100 and 0", &inputs()).expect_err("inverted");
        assert_eq!(err.code, "rules.condition_unreadable");
        assert_eq!(err.field.as_deref(), Some("when"));
        let negative =
            read_conditions("amount between -1 and -10", &inputs()).expect_err("inverted");
        assert_eq!(negative.code, "rules.condition_unreadable");
        assert!(read_conditions("amount between 0 and 100", &inputs()).is_ok());
        assert!(read_conditions("amount between 5 and 5", &inputs()).is_ok());
        assert!(read_conditions("amount between -10 and -1", &inputs()).is_ok());
        // Not numbers: left as written. A day range is this case.
        assert!(read_conditions("group between z and a", &inputs()).is_ok());
    }

    #[test]
    fn the_first_row_that_holds_answers() {
        let rows: Vec<Row> = [
            ("group = gold; amount between 0 and 999.99", "10"),
            ("group in gold, silver", "5"),
            ("", "0"),
        ]
        .iter()
        .enumerate()
        .map(|(at, (when, answer))| Row {
            id: at.to_string(),
            position: at as i64,
            when: (*when).into(),
            answer: (*answer).into(),
            version: 1,
            conditions: read_conditions(when, &inputs()).expect("readable"),
        })
        .collect();
        let ask = |pairs: &[(&str, serde_json::Value)]| first_answer(&rows, &given(pairs));
        assert_eq!(
            ask(&[("group", "GOLD".into()), ("amount", 500.into())]).as_deref(),
            Some("10")
        );
        assert_eq!(
            ask(&[("group", "gold".into()), ("amount", "1000.00".into())]).as_deref(),
            Some("5")
        );
        assert_eq!(ask(&[("group", "bronze".into())]).as_deref(), Some("0"));
        // A number is a number however it is written.
        assert!(same("1000", "1000.00"));
        // turkish-on-purpose: the dotted capital I is what this fold exists for.
        assert!(same("İstanbul", "istanbul"));
    }

    /// The cap is counted in the same statement as the insert. Two owners
    /// who both see one free row must not both write.
    #[tokio::test]
    async fn two_owners_cannot_both_cross_the_row_cap() {
        use crate::db::{Db, TenantId};
        use crate::identity;
        use crate::tenant::{self, NewTenant};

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
        .expect("a workspace");
        let handle = db
            .tenant(&TenantId::parse("acme").expect("a key"))
            .await
            .expect("a handle");
        identity::migrate(&handle).await.expect("the schema");
        let table = add_table(
            &handle,
            NewTable {
                key: "discount".into(),
                name: "Discount".into(),
                inputs: "amount".into(),
                default: None,
            },
        )
        .await
        .expect("a table");
        let positions: Vec<i64> = (1..MOST_ROWS)
            .map(|n| i64::try_from(n).expect("fits"))
            .collect();
        handle
            .conn()
            .query(
                "FOR $n IN $positions {
                     CREATE rule_row SET
                         table = type::record('rule_table', $table),
                         position = $n, when = '', conditions = [], answer = 'x';
                 };",
            )
            .bind(("positions", positions))
            .bind(("table", table.id.clone()))
            .await
            .expect("the fill")
            .check()
            .expect("filled");
        let before = rows_of(&handle, &table.id).await.expect("rows");
        assert_eq!(before.len(), MOST_ROWS - 1, "the cap is one row away");

        let mut joins = tokio::task::JoinSet::new();
        for n in 0..8 {
            let handle = handle.clone();
            let id = table.id.clone();
            joins.spawn(async move {
                add_row(
                    &handle,
                    NewRow {
                        id,
                        when: None,
                        answer: format!("r{n}"),
                        position: Some(10_000 + i64::from(n)),
                    },
                )
                .await
            });
        }
        let mut won = 0_i32;
        let mut refused = Vec::new();
        while let Some(joined) = joins.join_next().await {
            match joined.expect("a task") {
                Ok(_) => won += 1,
                Err(err) => refused.push(err.code),
            }
        }
        let after = rows_of(&handle, &table.id).await.expect("rows");
        assert_eq!(won, 1, "one writer takes the last row, refused {refused:?}");
        assert!(
            refused.iter().all(|code| code == "rules.too_many_rows"),
            "{refused:?}"
        );
        assert_eq!(after.len(), MOST_ROWS);
    }
}
