//! Erasure (spec 030): one way to erase a person's data, for every module that
//! holds any, decided by two people and logged so that a restore re-applies it.
//!
//! A module says which of its tables hold a person and which of their fields
//! are that person's (`[[personal]]` in its `module.toml`). This reads those
//! declarations against the schema the build carries, once, into a [`Catalog`]:
//! what each field becomes, whether the row keeps a version, what links it to
//! another table's person, and what a retention period counts from. Everything
//! erasure does is built from the catalog, so a field nobody declared is a
//! field nothing here touches, and a declaration the schema does not bear out
//! stops the build rather than an erasure half way.

use std::collections::{BTreeMap, BTreeSet};

use crate::manifest::ModuleManifest;
use surrealdb::types::SurrealValue;

use crate::scan::{Token, surql_tokens};

/// What a personal field becomes when it is erased.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Becomes {
    /// A field that must hold text: `Erased #n`, the number of the erasure, so
    /// a list still has something to show and two erased rows are told apart.
    Label,
    /// An optional field: nothing.
    Nothing,
}

/// A field a retention period counts from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Day {
    pub field: String,
    /// A `datetime` rather than a calendar day written as text.
    pub instant: bool,
}

/// A field of one table that links each row to a row of another.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Link {
    pub field: String,
    /// The table it links to.
    pub table: String,
}

/// One table that holds a person, read against the schema.
#[derive(Debug, Clone)]
pub struct Personal {
    /// The module that declared it.
    pub module: String,
    pub table: String,
    /// Each personal field, and what it becomes.
    pub fields: Vec<(String, Becomes)>,
    /// Whether the row carries an optimistic `version`, which an erasure moves
    /// by one like every other write.
    pub versioned: bool,
    /// The person these fields go with, when they are not a person of their
    /// own: a sample request's contact goes when its customer is erased.
    pub of: Option<Link>,
    pub kept_from: Option<Day>,
    /// The action that erases this table instead (an account, spec 014).
    pub erased_by: Option<String>,
    /// The years the law keeps these rows: erasing their person leaves them,
    /// and a request naming one waits for its years (`PersonalDecl`).
    pub legal_years: Option<i64>,
}

/// Rows that keep another table's person for as long as they are kept.
#[derive(Debug, Clone)]
pub struct Keeps {
    pub module: String,
    pub table: String,
    pub link: Link,
    pub day: Day,
}

/// Every personal declaration in a build, read against its schema.
#[derive(Debug, Clone, Default)]
pub struct Catalog {
    pub personal: Vec<Personal>,
    pub keeps: Vec<Keeps>,
}

/// One module as the catalog reads it: its manifest, and every schema text it
/// applies — its own tables and what it adds to other modules'.
pub struct Source<'a> {
    pub manifest: &'a ModuleManifest,
    pub schema: Vec<&'a str>,
}

impl Catalog {
    /// Read every declaration of a build against its schema.
    ///
    /// Answers every way a declaration is wrong at once, so the build check
    /// that calls this says all of them in one run rather than one per run.
    pub fn read(sources: &[Source<'_>]) -> std::result::Result<Self, Vec<String>> {
        let mut owner: BTreeMap<String, String> = BTreeMap::new();
        let mut types: BTreeMap<(String, String), String> = BTreeMap::new();
        for source in sources {
            for text in &source.schema {
                let (tables, fields) = defined(text);
                for table in tables {
                    owner
                        .entry(table)
                        .or_insert_with(|| source.manifest.key.clone());
                }
                for (table, field, ty) in fields {
                    types.insert((table, field), ty);
                }
            }
        }
        let type_of = |table: &str, field: &str| types.get(&(table.to_string(), field.to_string()));

        let mut wrong = Vec::new();
        let mut catalog = Catalog::default();
        let mut seen: BTreeSet<String> = BTreeSet::new();
        // Every name a declaration gives is written into a query body, so each
        // is a plain word before anything else is asked of it: small letters,
        // digits and underscores, as every table and field in this product is.
        // The schema is read with the same tokenizer that unquotes a name in
        // backticks, and a name that needed them would carry anything.
        for source in sources {
            let module = &source.manifest.key;
            let named = source
                .manifest
                .personal
                .iter()
                .flat_map(|decl| {
                    [Some(&decl.table), decl.of.as_ref(), decl.kept_from.as_ref()]
                        .into_iter()
                        .flatten()
                        .chain(decl.fields.iter())
                })
                .chain(
                    source
                        .manifest
                        .keeps
                        .iter()
                        .flat_map(|decl| [&decl.table, &decl.link, &decl.day]),
                );
            for name in named {
                if !plain(name) {
                    wrong.push(format!(
                        "{module}: `{name}` is not a plain name: small letters, digits and \
                         underscores"
                    ));
                }
            }
        }
        if !wrong.is_empty() {
            return Err(wrong);
        }
        for source in sources {
            let module = &source.manifest.key;
            for decl in &source.manifest.personal {
                let at = format!("{module}: [[personal]] {}", decl.table);
                if !seen.insert(decl.table.clone()) {
                    wrong.push(format!(
                        "{at} is declared twice; one table, one declaration"
                    ));
                    continue;
                }
                if owner.get(&decl.table) != Some(module) {
                    wrong.push(format!(
                        "{at} names a table {module} does not define; a module declares only \
                         its own tables"
                    ));
                    continue;
                }
                if decl.fields.is_empty() {
                    wrong.push(format!("{at} names no field"));
                }
                let mut fields = Vec::new();
                for field in &decl.fields {
                    match type_of(&decl.table, field).map(String::as_str) {
                        None => wrong.push(format!(
                            "{at} names `{field}`, which the schema does not define on it"
                        )),
                        Some("string") => fields.push((field.clone(), Becomes::Label)),
                        Some(ty) if ty.starts_with("option<") => {
                            fields.push((field.clone(), Becomes::Nothing))
                        }
                        Some(ty) if decl.erased_by.is_some() => {
                            // Erased by its own action, which knows what to
                            // put there; nothing here writes it.
                            let _ = ty;
                            fields.push((field.clone(), Becomes::Nothing))
                        }
                        Some(ty) => wrong.push(format!(
                            "{at} names `{field}` of type {ty}; a personal field is text or \
                             optional, so that erasing it leaves a row the schema accepts"
                        )),
                    }
                }
                let of = decl.of.as_ref().and_then(|field| {
                    match type_of(&decl.table, field).and_then(|ty| linked_table(ty)) {
                        Some(table) => Some(Link {
                            field: field.clone(),
                            table,
                        }),
                        None => {
                            wrong.push(format!(
                                "{at} says its fields go with `{field}`, which is not a link \
                                 to another table"
                            ));
                            None
                        }
                    }
                });
                let kept_from = decl.kept_from.as_ref().and_then(|field| {
                    let day = type_of(&decl.table, field).and_then(|ty| day(field, ty));
                    if day.is_none() {
                        wrong.push(format!(
                            "{at} counts its years from `{field}`, which is not a day or an \
                             instant on it"
                        ));
                    }
                    day
                });
                catalog.personal.push(Personal {
                    module: module.clone(),
                    table: decl.table.clone(),
                    fields,
                    versioned: type_of(&decl.table, "version").is_some(),
                    of,
                    kept_from,
                    erased_by: decl.erased_by.clone(),
                    legal_years: decl.legal_years,
                });
                if decl
                    .legal_years
                    .is_some_and(|years| !(1..=50).contains(&years))
                {
                    wrong.push(format!(
                        "{at} is kept by law for {:?} years; one to fifty",
                        decl.legal_years
                    ));
                }
            }
            for decl in &source.manifest.keeps {
                let at = format!("{module}: [[keeps]] {}", decl.table);
                if owner.get(&decl.table) != Some(module) {
                    wrong.push(format!(
                        "{at} names a table {module} does not define; a module declares only \
                         its own tables"
                    ));
                    continue;
                }
                let link = type_of(&decl.table, &decl.link)
                    .and_then(|ty| linked_table(ty))
                    .map(|table| Link {
                        field: decl.link.clone(),
                        table,
                    });
                let day = type_of(&decl.table, &decl.day).and_then(|ty| day(&decl.day, ty));
                match (link, day) {
                    (Some(link), Some(day)) => catalog.keeps.push(Keeps {
                        module: module.clone(),
                        table: decl.table.clone(),
                        link,
                        day,
                    }),
                    (None, _) => wrong.push(format!(
                        "{at} keeps whoever `{}` names, which is not a link to another table",
                        decl.link
                    )),
                    (_, None) => wrong.push(format!(
                        "{at} counts from `{}`, which is not a day or an instant on it",
                        decl.day
                    )),
                }
            }
        }

        // What a link points at has to be a person erasure knows, or the
        // fields that go with it would never go.
        for personal in &catalog.personal {
            if let Some(of) = &personal.of
                && !catalog.erasable().any(|other| other.table == of.table)
            {
                wrong.push(format!(
                    "{}: [[personal]] {} goes with `{}`, which links to {}, and no module \
                     declares {} a person erasure can erase",
                    personal.module, personal.table, of.field, of.table, of.table
                ));
            }
        }
        for keeps in &catalog.keeps {
            if !catalog
                .erasable()
                .any(|other| other.table == keeps.link.table && other.kept_from.is_some())
            {
                wrong.push(format!(
                    "{}: [[keeps]] {} keeps {}, which no module declares with a day its years \
                     count from",
                    keeps.module, keeps.table, keeps.link.table
                ));
            }
        }

        if wrong.is_empty() {
            Ok(catalog)
        } else {
            Err(wrong)
        }
    }

    /// The tables a request may name: declared, and not erased another way.
    pub fn erasable(&self) -> impl Iterator<Item = &Personal> {
        self.personal.iter().filter(|p| p.erased_by.is_none())
    }

    /// One table's declaration.
    pub fn table(&self, table: &str) -> Option<&Personal> {
        self.personal.iter().find(|p| p.table == table)
    }

    /// The tables whose fields go with a row of this one.
    pub fn going_with<'a>(&'a self, table: &'a str) -> impl Iterator<Item = &'a Personal> {
        self.personal
            .iter()
            .filter(move |p| p.of.as_ref().is_some_and(|of| of.table == table))
    }
}

/// The tables and the fields one schema text defines: `(table, field, type)`,
/// the type as written with no spaces and in small letters.
pub(crate) fn defined(text: &str) -> (Vec<String>, Vec<(String, String, String)>) {
    let tokens = surql_tokens(text);
    let word = |at: usize| match tokens.get(at) {
        Some(Token::Ident(found)) => Some(found.to_ascii_uppercase()),
        _ => None,
    };
    let ident = |at: usize| match tokens.get(at) {
        Some(Token::Ident(found)) => Some(found.clone()),
        _ => None,
    };
    let mut tables = Vec::new();
    let mut fields = Vec::new();
    let mut i = 0;
    while i < tokens.len() {
        if word(i).as_deref() != Some("DEFINE") {
            i += 1;
            continue;
        }
        let what = word(i + 1);
        let mut at = i + 2;
        // OVERWRITE, or IF NOT EXISTS.
        while matches!(
            word(at).as_deref(),
            Some("OVERWRITE" | "IF" | "NOT" | "EXISTS")
        ) {
            at += 1;
        }
        match what.as_deref() {
            Some("TABLE") => {
                if let Some(name) = ident(at) {
                    tables.push(name);
                }
            }
            Some("FIELD") => {
                // A field's name up to `ON`: `lines[*].qty` is several tokens,
                // and only a top-level name is ever declared personal.
                let mut name = String::new();
                while at < tokens.len() && word(at).as_deref() != Some("ON") {
                    match &tokens[at] {
                        Token::Ident(part) | Token::Punct(part) => name.push_str(part),
                        _ => {}
                    }
                    at += 1;
                }
                at += 1;
                if word(at).as_deref() == Some("TABLE") {
                    at += 1;
                }
                let Some(table) = ident(at) else {
                    i = at;
                    continue;
                };
                at += 1;
                let mut ty = String::new();
                if word(at).as_deref() == Some("TYPE") {
                    at += 1;
                    while at < tokens.len() {
                        match &tokens[at] {
                            Token::Punct(mark) if mark == ";" => break,
                            Token::Ident(found)
                                if matches!(
                                    found.to_ascii_uppercase().as_str(),
                                    "ASSERT"
                                        | "VALUE"
                                        | "DEFAULT"
                                        | "READONLY"
                                        | "PERMISSIONS"
                                        | "COMMENT"
                                        | "FLEXIBLE"
                                        | "REFERENCE"
                                        | "COMPUTED"
                                ) =>
                            {
                                break;
                            }
                            Token::Ident(part) | Token::Punct(part) | Token::Number(part) => {
                                ty.push_str(&part.to_ascii_lowercase())
                            }
                            _ => {}
                        }
                        at += 1;
                    }
                }
                fields.push((table, name, ty));
            }
            _ => {}
        }
        i = at.max(i + 1);
    }
    (tables, fields)
}

/// A table's or a field's name as this product writes them, and nothing a
/// query could read as more than a name.
pub(crate) fn plain(name: &str) -> bool {
    !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
        && !name.starts_with(|c: char| c.is_ascii_digit())
}

/// The table a link's type points at: `record<partner>`, optional or not.
fn linked_table(ty: &str) -> Option<String> {
    let inner = ty
        .strip_prefix("option<")
        .and_then(|rest| rest.strip_suffix('>'))
        .unwrap_or(ty);
    inner
        .strip_prefix("record<")
        .and_then(|rest| rest.strip_suffix('>'))
        .filter(|table| !table.is_empty() && !table.contains(['|', '<']))
        .map(str::to_string)
}

/// A field a retention period can count from: a day written as text, or an
/// instant.
fn day(field: &str, ty: &str) -> Option<Day> {
    let inner = ty
        .strip_prefix("option<")
        .and_then(|rest| rest.strip_suffix('>'))
        .unwrap_or(ty);
    match inner {
        "string" => Some(Day {
            field: field.to_string(),
            instant: false,
        }),
        "datetime" => Some(Day {
            field: field.to_string(),
            instant: true,
        }),
        _ => None,
    }
}

// ─────────────────────────────── the work ───────────────────────────────

/// What a request is raised under: the subject that chooses who decides.
pub const SUBJECT: &str = "erasure.request";
/// The work an approved request runs, inside the decision's own transaction.
pub const RUN: &str = "erasure.run";
/// What the run says it did, for the sweep that follows it.
pub const DONE: &str = "erasure.done";
/// How many records one request may carry. The monthly job's first run on a
/// workspace with ten years behind it could find thousands; it asks for this
/// many, and the next run asks for the rest once these are decided.
pub const MOST_PER_REQUEST: usize = 200;
/// A retention period when the workspace has not set one: the commercial
/// code's ten years of keeping (spec 030, question 2).
pub const DEFAULT_YEARS: i64 = 10;

/// Why a record is erased.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Reason {
    /// The person asked.
    Asked,
    /// The time the workspace keeps it for has gone by.
    Retention,
}

/// One record a request erases, as the request carries it: the table, the id,
/// and the fields that go, named for the log.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, SurrealValue)]
pub struct Target {
    pub table: String,
    pub id: String,
    pub fields: Vec<String>,
}

impl Catalog {
    /// The fields an erasure of one table clears, for the log: its own, and
    /// `<table>.<field>` for each table whose fields go with it.
    pub fn fields_erased(&self, personal: &Personal) -> Vec<String> {
        let mut fields: Vec<String> = personal.fields.iter().map(|(f, _)| f.clone()).collect();
        for with in self.going_with(&personal.table) {
            fields.extend(
                with.fields
                    .iter()
                    .map(|(f, _)| format!("{}.{f}", with.table)),
            );
        }
        fields
    }

    /// The SurrealQL that erases one record, `$t` (`{ table, id }`), writing
    /// `$label` where text has to stay, and marks its ordinary files for the
    /// sweep. Built from the declarations alone: every name in it was checked
    /// against the schema when the catalog was read, and nothing a caller sent
    /// is spliced in.
    pub fn erase_one(&self) -> String {
        let sets = |personal: &Personal| {
            let mut sets: Vec<String> = personal
                .fields
                .iter()
                .map(|(field, becomes)| match becomes {
                    Becomes::Label => format!("{field} = $label"),
                    Becomes::Nothing => format!("{field} = NONE"),
                })
                .collect();
            if personal.versioned {
                sets.push("version += 1".into());
            }
            sets.join(", ")
        };
        let mut out = String::new();
        for personal in self.erasable() {
            let table = &personal.table;
            out.push_str(&format!(
                "IF $t.table = '{table}' {{\n    UPDATE type::record('{table}', $t.id) SET {};\n",
                sets(personal)
            ));
            // A row the law keeps stays as it is when its person goes.
            for with in self
                .going_with(table)
                .filter(|with| with.legal_years.is_none())
            {
                let link = &with.of.as_ref().expect("going with a link").field;
                out.push_str(&format!(
                    "    FOR $with IN (SELECT VALUE id FROM {} WHERE {link} = \
                     type::record('{table}', $t.id)) {{\n        UPDATE $with SET {};\n    }};\n",
                    with.table,
                    sets(with)
                ));
            }
            out.push_str("};\n");
        }
        // A file kept by law stays (a laboratory report, ADR 0007); every
        // other file of the record is marked here, in the same transaction,
        // and its bytes go in the sweep that follows.
        out.push_str(
            "UPDATE attachment SET removed_at = time::now()\n    \
             WHERE about = $t.table + ':' + $t.id AND retention != 'regulated' \
             AND removed_at = NONE;\n",
        );
        // A mail for the person keeps no address or words of theirs (spec 030,
        // spec 076): the row stays, for the counts, with an empty body.
        out.push_str(&crate::outgoing::forget_person_sql(
            "$t.table + ':' + $t.id",
        ));
        // And every link handed out for them opens nothing from now on.
        out.push_str("DELETE shared_link WHERE for_whom = $t.table + ':' + $t.id;\n");
        out
    }

    /// The body an approved request runs: each record erased, numbered, logged
    /// with no value, and announced to the sweep — all in the decision's own
    /// transaction, so a server that stops leaves neither the yes nor the work.
    fn run_body(&self) -> String {
        format!(
            "FOR $t IN $input.targets {{
    UPSERT erasure_counter:only SET last += 1;
    LET $n = (SELECT VALUE last FROM ONLY erasure_counter:only);
    LET $label = 'Erased #' + <string> $n;
{erase}    -- The record's fields of the workspace's own marked personal (spec 134,
    -- decision 5) go with it; the others stay.
    LET $own = (SELECT VALUE key FROM custom_field
                WHERE kind = $t.table AND personal = true);
    IF array::len($own) > 0 {{
        UPDATE custom_value
            SET values = object::from_entries(
                    object::entries(values).filter(|$e| $e[0] NOT IN $own)),
                version = version + 1
            WHERE kind = $t.table AND record = $t.id
    }};
    LET $entry = rand::ulid();
    CREATE type::record('erasure_log', $entry) SET
        number = $n, kind = $t.table, record = $t.id, fields = $t.fields,
        reason = $input.reason, request = $request_id,
        requested_by = $asker, decided_by = $decider, controller = $input.controller;
    CREATE type::record('_outbox', rand::ulid()) SET
        name = '{DONE}', payload = {{ entry: $entry }}, at = time::now(),
        attempts = 0, delivered = [], delivered_at = NONE, last_error = NONE,
        script_depth = $script_depth;
}};
",
            erase = self.erase_one()
        )
    }
}

/// The work an approved request runs, built once from this build's catalog.
///
/// The body is leaked into a `&'static str` because an effect's body is one
/// (`approval::EffectDef`), and it is built at most once per process: the
/// server holds what this returns for its life.
pub fn effect(catalog: &Catalog) -> crate::approval::EffectDef {
    crate::approval::EffectDef {
        action: RUN,
        subject: SUBJECT,
        summary: "Erase a person's fields, mark their files and log it, with no value",
        body: Box::leak(catalog.run_body().into_boxed_str()),
    }
}

/// What the server hands the erasure actions: its catalog, which only it can
/// read, since only it knows which modules are in the build.
#[derive(Clone, Copy)]
pub struct Build {
    pub catalog: fn() -> crate::error::Result<&'static Catalog>,
}

static BUILD: std::sync::OnceLock<Build> = std::sync::OnceLock::new();

fn catalog() -> crate::error::Result<&'static Catalog> {
    let build = BUILD
        .get()
        .ok_or_else(|| crate::error::AppError::internal("erasure.not_built"))?;
    (build.catalog)()
}

/// Which table an id is a row of, among those a request may name.
///
/// A screen opened about one record sends its id and nothing else, and every
/// id in this product is the server's own sortable one (ADR 0007), so an id
/// is a row of one table at most — except a row kept under its person's own
/// id (a personnel card, a health card: spec 118), which goes with that
/// person (`of`) and is never a person of its own. Among several, the one
/// that is a person is meant. A caller that knows may say which.
async fn which<'c>(
    handle: &crate::db::Handle,
    catalog: &'c Catalog,
    id: &str,
    kind: Option<&str>,
) -> crate::error::Result<&'c Personal> {
    use crate::error::AppError;
    if let Some(kind) = kind
        && let Some(personal) = catalog.table(kind)
        && let Some(action) = &personal.erased_by
    {
        return Err(AppError::forbidden("erasure.erased_another_way")
            .with("kind", kind)
            .with("action", action));
    }
    let mut found = Vec::new();
    for personal in catalog.erasable() {
        if kind.is_some_and(|kind| kind != personal.table) {
            continue;
        }
        let exists = if crate::company::TAGGED.contains(&personal.table.as_str()) {
            use crate::company::READ_AND;

            let (open, companies) = crate::company::bound(handle);
            let mut response = handle
                .conn()
                .query(format!(
                    "SELECT VALUE record::id(id) FROM type::table($table)
                     WHERE id = type::record($table, $id) {READ_AND}"
                ))
                .bind(("table", personal.table.clone()))
                .bind(("id", id.to_string()))
                .bind(("xl_open", open))
                .bind(("xl_companies", companies))
                .await
                .map_err(AppError::from)?;
            let visible: Vec<String> = response.take(0).map_err(AppError::from)?;
            !visible.is_empty()
        } else {
            let mut response = handle
                .conn()
                .query("RETURN record::exists(type::record($table, $id))")
                .bind(("table", personal.table.clone()))
                .bind(("id", id.to_string()))
                .await
                .map_err(AppError::from)?;
            let exists: Option<bool> = response.take(0).map_err(AppError::from)?;
            exists == Some(true)
        };
        if exists {
            found.push(personal);
        }
    }
    let people: Vec<&Personal> = found
        .iter()
        .copied()
        .filter(|one| one.of.is_none())
        .collect();
    if found.len() > 1
        && let [person] = people.as_slice()
    {
        return Ok(person);
    }
    match found.as_slice() {
        [one] => Ok(one),
        [] => Err(AppError::not_found("erasure.no_such_record").on_field("id")),
        _ => Err(AppError::new("erasure.say_which").on_field("kind")),
    }
}

/// The records erased already, and those a request still waiting names, each
/// as `table:id`.
async fn taken(
    handle: &crate::db::Handle,
) -> crate::error::Result<(BTreeSet<String>, BTreeSet<String>)> {
    use crate::error::AppError;
    let mut response = handle
        .conn()
        .query(
            "SELECT VALUE kind + ':' + record FROM erasure_log;
             SELECT VALUE input.targets FROM approval_request
                 WHERE subject = $subject AND state = 'pending';",
        )
        .bind(("subject", SUBJECT))
        .await
        .map_err(AppError::from)?;
    let erased: Vec<String> = response.take(0).map_err(AppError::from)?;
    let waiting: Vec<Option<Vec<Target>>> = response.take(1).map_err(AppError::from)?;
    let asked = waiting
        .into_iter()
        .flatten()
        .flatten()
        .map(|target| format!("{}:{}", target.table, target.id))
        .collect();
    Ok((erased.into_iter().collect(), asked))
}

/// Refuses a record the law keeps (`legal_years`) whose years from its
/// `kept_from` have not passed, and one with no `kept_from` at all: it is
/// kept as a legal record, and the monthly job asks for it once it may go.
async fn kept_by_law(ctx: &crate::context::Ctx, table: &str, id: &str) -> crate::error::Result<()> {
    use crate::error::AppError;
    // A build with no catalog (a test of the primitive alone) keeps nothing.
    let Some(personal) = catalog().ok().and_then(|catalog| catalog.table(table)) else {
        return Ok(());
    };
    if personal.legal_years.is_none() {
        return Ok(());
    }
    let refused = || {
        AppError::conflict("erasure.kept_by_law")
            .with("kind", table)
            .on_field("id")
    };
    let Some(day) = &personal.kept_from else {
        return Err(refused());
    };
    let years = years_for(ctx.handle(), table).await?;
    let today = ctx.today().date;
    let cutoff = today
        .checked_sub_months(chrono::Months::new(months_kept(years)?))
        .unwrap_or(today)
        .format("%Y-%m-%d")
        .to_string();
    // The table and its day were checked against the schema when the catalog
    // was read, and are plain words; the id and the cutoff travel as values.
    let (table, field) = (&personal.table, day_of(day));
    let mut response = ctx
        .handle()
        .conn()
        .query(format!(
            "SELECT VALUE {field} FROM type::record('{table}', $id)"
        ))
        .bind(("id", id.to_string()))
        .await
        .map_err(AppError::from)?;
    let from: Option<Option<String>> = response.take(0).map_err(AppError::from)?;
    match from.flatten() {
        Some(from) if from < cutoff => Ok(()),
        _ => Err(refused()),
    }
}

/// Ask for these records to be erased. A second person decides, through the
/// approval primitive; the one who asked never does (`approval::decide`).
///
/// Refuses a record that is erased already or that a waiting request names,
/// so the inbox never holds the same person twice.
pub async fn ask(
    ctx: &crate::context::Ctx,
    targets: Vec<Target>,
    reason: Reason,
) -> crate::error::Result<String> {
    use crate::error::AppError;
    if targets.is_empty() {
        return Err(AppError::internal("erasure.nothing_to_ask"));
    }
    let (erased, asked) = taken(ctx.handle()).await?;
    for target in &targets {
        let key = format!("{}:{}", target.table, target.id);
        if erased.contains(&key) {
            return Err(AppError::conflict("erasure.already_erased")
                .with("kind", &target.table)
                .on_field("id"));
        }
        if asked.contains(&key) {
            return Err(AppError::conflict("erasure.already_asked")
                .with("kind", &target.table)
                .on_field("id"));
        }
        kept_by_law(ctx, &target.table, &target.id).await?;
    }
    // The company decides the erasure; XL is the tool it decides with (the
    // hosted service's processing agreement). The log says whose decision it
    // was by the workspace's name as it is today.
    let controller = crate::tenant::get_by_handle(ctx).await?.name;
    let about = match targets.as_slice() {
        [one] => Some(format!("{}:{}", one.table, one.id)),
        _ => None,
    };
    crate::approval::ask(
        ctx,
        crate::approval::Asking {
            subject: SUBJECT,
            transition: None,
            about: about.as_deref(),
            amount: None,
            action: RUN,
            input: serde_json::json!({
                "targets": targets,
                "reason": reason,
                "controller": controller,
            }),
        },
    )
    .await
}

/// Copy every log entry this workspace has to the server's own namespace,
/// where a restore of this workspace reads it, and remove the bytes of every
/// file an erasure marked.
///
/// Run after each erasure by the subscriber, and again by the monthly job,
/// so an entry whose first copy failed is copied at the latest a month on.
/// Both halves are safe to run twice.
pub async fn sweep(ctx: &crate::context::Ctx) -> crate::error::Result<Swept> {
    use crate::error::AppError;
    let handle = ctx.handle();
    let mut response = handle
        .conn()
        .query(
            "SELECT record::id(id) AS entry, number, at, kind, record, fields, reason,
                    request, record::id(requested_by) AS requested_by,
                    record::id(decided_by) AS decided_by, controller
                 FROM erasure_log ORDER BY number",
        )
        .await
        .map_err(AppError::from)?;
    let entries: Vec<serde_json::Value> = response.take(0).map_err(AppError::from)?;
    let platform = ctx.platform().await?;
    let mut copied = 0;
    for entry in &entries {
        let mut committed = platform
            .guarded(
                "LET $id = type::record('erasure_copy', [$tenant, $entry.entry]);
                 RETURN IF record::exists($id) { false } ELSE {
                     CREATE $id SET tenant = $tenant, entry = $entry.entry,
                         number = $entry.number, at = <datetime> $entry.at,
                         kind = $entry.kind, record = $entry.record,
                         fields = $entry.fields, reason = $entry.reason,
                         request = $entry.request ?? NONE,
                         requested_by = $entry.requested_by,
                         decided_by = $entry.decided_by, controller = $entry.controller;
                     true
                 };",
            )
            .bind("tenant", ctx.tenant().as_str())
            .bind("entry", entry)
            .run()
            .await?;
        let made: Option<bool> = committed.answer()?;
        if made == Some(true) {
            copied += 1;
        }
    }
    let files = remove_marked(handle, ctx.files()).await?;
    Ok(Swept { copied, files })
}

/// What a sweep did.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
pub struct Swept {
    pub copied: usize,
    pub files: usize,
}

/// The bytes of every file an erasure marked, and then their rows.
pub async fn remove_marked(
    handle: &crate::db::Handle,
    store: &crate::files::Store,
) -> crate::error::Result<usize> {
    use crate::error::AppError;
    let mut response = handle
        .conn()
        .query("SELECT record::id(id) AS id, key FROM attachment WHERE removed_at != NONE")
        .await
        .map_err(AppError::from)?;
    let marked: Vec<serde_json::Value> = response.take(0).map_err(AppError::from)?;
    for file in &marked {
        let (Some(id), Some(key)) = (file["id"].as_str(), file["key"].as_str()) else {
            continue;
        };
        store.delete(key).await?;
        handle
            .conn()
            .query("DELETE type::record('attachment', $id)")
            .bind(("id", id.to_string()))
            .await
            .and_then(|response| response.check())
            .map_err(AppError::from)?;
    }
    Ok(marked.len())
}

/// Before a workspace is used: who decides an erasure, unless the workspace
/// has said, and the monthly job. Safe at every boot.
pub async fn prepare(handle: &crate::db::Handle) -> crate::error::Result<()> {
    crate::approval::ensure_default_policy(handle, SUBJECT, &["manager"]).await?;
    crate::jobs::ensure(
        handle,
        crate::jobs::NewJob {
            key: "erasure.due".into(),
            action: "erasure.due".into(),
            input: None,
            schedule: crate::jobs::Schedule::Every,
            // Thirty days: a run within every six months is the destruction
            // regulation's floor, and this is six runs inside it.
            every_seconds: Some(30 * 24 * 60 * 60),
            at_hour: None,
            at_minute: None,
        },
        "UTC",
    )
    .await?;
    Ok(())
}

/// The months a retention of `years` is, refusing a value the law cannot ask
/// for rather than letting it wrap into a different cutoff.
fn months_kept(years: i64) -> crate::error::Result<u32> {
    use crate::error::AppError;
    let years = u32::try_from(years)
        .ok()
        .filter(|years| (1..=50).contains(years))
        .ok_or_else(|| AppError::new("erasure.bad_years").on_field("years"))?;
    years
        .checked_mul(12)
        .ok_or_else(|| AppError::new("erasure.bad_years").on_field("years"))
}

/// How many years this workspace keeps a table's people, or the default.
async fn years_for(handle: &crate::db::Handle, table: &str) -> crate::error::Result<i64> {
    let default = catalog()
        .ok()
        .and_then(|catalog| catalog.table(table))
        .and_then(|personal| personal.legal_years)
        .unwrap_or(DEFAULT_YEARS);
    use crate::error::AppError;
    let mut response = handle
        .conn()
        .query("SELECT VALUE years FROM ONLY type::record('erasure_retention', $table)")
        .bind(("table", table.to_string()))
        .await
        .map_err(AppError::from)?;
    let years: Option<i64> = response.take(0).map_err(AppError::from)?;
    Ok(years.unwrap_or(default))
}

/// One table whose people are kept for a time, and how long.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Retention {
    /// The table, which the screen names with the dictionary's word for it.
    pub kind: String,
    pub years: i64,
    /// What the years count from, for the screen to say.
    pub from: String,
}

/// Every table this build keeps people in for a time, with this workspace's
/// years.
pub async fn retention(
    handle: &crate::db::Handle,
    catalog: &Catalog,
) -> crate::error::Result<Vec<Retention>> {
    let mut out = Vec::new();
    for personal in catalog.erasable() {
        if let Some(day) = &personal.kept_from {
            out.push(Retention {
                kind: personal.table.clone(),
                years: years_for(handle, &personal.table).await?,
                from: day.field.clone(),
            });
        }
    }
    Ok(out)
}

/// How long the law could ask a record to be kept is a lawyer's question
/// (questions 26 to 28); a workspace may say anything from one year to fifty.
pub async fn set_retention(
    handle: &crate::db::Handle,
    catalog: &Catalog,
    kind: &str,
    years: i64,
) -> crate::error::Result<Retention> {
    use crate::error::AppError;
    if !(1..=50).contains(&years) {
        return Err(AppError::new("erasure.bad_years").on_field("years"));
    }
    let Some(day) = catalog
        .erasable()
        .find(|personal| personal.table == kind)
        .and_then(|personal| personal.kept_from.as_ref())
    else {
        return Err(AppError::new("erasure.not_kept_for_a_time").on_field("kind"));
    };
    handle
        .conn()
        .query("UPSERT type::record('erasure_retention', $kind) SET years = $years")
        .bind(("kind", kind.to_string()))
        .bind(("years", years))
        .await
        .and_then(|response| response.check())
        .map_err(|err| AppError::from(err).on_field("years"))?;
    Ok(Retention {
        kind: kind.to_string(),
        years,
        from: day.field.clone(),
    })
}

/// What the monthly job found.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Due {
    /// The request it opened, if anything was past its time.
    pub request: Option<String>,
    pub records: usize,
    pub swept: Swept,
}

/// The day a retention period counts from, as a calendar day a query can
/// compare as text.
fn day_of(day: &Day) -> String {
    if day.instant {
        format!("time::format({}, '%Y-%m-%d')", day.field)
    } else {
        day.field.clone()
    }
}

/// The monthly job: one request for every record past its time, and nothing
/// when nothing is. It never erases; a person decides what it asks.
///
/// A record is past its time when the day its table counts from, and the day
/// of every row another module keeps it for (`[[keeps]]`), are all older than
/// the workspace's years. Erased records and those a waiting request names are
/// left out, so a month with nothing new asks nothing.
pub async fn due(ctx: &crate::context::Ctx, catalog: &Catalog) -> crate::error::Result<Due> {
    use crate::error::AppError;
    let handle = ctx.handle();
    let swept = sweep(ctx).await?;
    let (erased, asked) = taken(handle).await?;
    let today = ctx.today().date;
    let mut targets = Vec::new();
    for personal in catalog.erasable() {
        let Some(day) = &personal.kept_from else {
            continue;
        };
        let years = years_for(handle, &personal.table).await?;
        let cutoff = today
            .checked_sub_months(chrono::Months::new(months_kept(years)?))
            .unwrap_or(today)
            .format("%Y-%m-%d")
            .to_string();
        // Every name below was checked against the schema when the catalog
        // was read, and is a plain word; the day itself travels as a value.
        let (table, field) = (&personal.table, &day.field);
        let day = day_of(day);
        let mut response = handle
            .conn()
            .query(format!(
                "SELECT VALUE record::id(id) FROM {table}
                     WHERE {field} != NONE AND {day} < $cutoff"
            ))
            .bind(("cutoff", cutoff.clone()))
            .await
            .map_err(AppError::from)?;
        let mut candidates: BTreeSet<String> = response
            .take::<Vec<String>>(0)
            .map_err(AppError::from)?
            .into_iter()
            .collect();
        for keeps in catalog
            .keeps
            .iter()
            .filter(|keeps| keeps.link.table == personal.table)
        {
            let (link, table, field) = (&keeps.link.field, &keeps.table, &keeps.day.field);
            let day = day_of(&keeps.day);
            let mut response = handle
                .conn()
                .query(format!(
                    "SELECT VALUE record::id({link}) FROM {table}
                         WHERE {link} != NONE AND {field} != NONE AND {day} >= $cutoff"
                ))
                .bind(("cutoff", cutoff.clone()))
                .await
                .map_err(AppError::from)?;
            for held in response.take::<Vec<String>>(0).map_err(AppError::from)? {
                candidates.remove(&held);
            }
        }
        for id in candidates {
            let key = format!("{}:{id}", personal.table);
            if erased.contains(&key) || asked.contains(&key) {
                continue;
            }
            targets.push(Target {
                table: personal.table.clone(),
                id,
                fields: catalog.fields_erased(personal),
            });
        }
    }
    targets.truncate(MOST_PER_REQUEST);
    let records = targets.len();
    let request = if targets.is_empty() {
        None
    } else {
        Some(ask(ctx, targets, Reason::Retention).await?)
    };
    Ok(Due {
        request,
        records,
        swept,
    })
}

/// Put back every erasure a restored workspace missed: those made in the
/// workspace it was taken from after the takeout was taken, read from the
/// copies in the server's own namespace (spec 030).
///
/// Called by the restore while the workspace is still suspended, after this
/// build's schema is on it and before anybody can sign in. Each one erases
/// the same fields, under the same number, and writes the same log entry; the
/// files it marks are removed before this returns. Answers how many it
/// re-applied.
pub async fn reapply(
    db: &crate::db::Db,
    handle: &crate::db::Handle,
    store: &crate::files::Store,
    catalog: &Catalog,
    from: &str,
    taken_at: chrono::DateTime<chrono::Utc>,
) -> crate::error::Result<usize> {
    use crate::error::AppError;
    let platform = db.platform().await?;
    let mut response = platform
        .conn()
        .query(
            "SELECT entry, number, at, kind, record, fields, reason, request,
                    requested_by, decided_by, controller
                 FROM erasure_copy WHERE tenant = $tenant AND at_ns > time::nano(<datetime> $taken_at)
                 ORDER BY number",
        )
        .bind(("tenant", from.to_string()))
        .bind(("taken_at", taken_at.to_rfc3339()))
        .await
        .map_err(AppError::from)?;
    let copies: Vec<serde_json::Value> = response.take(0).map_err(AppError::from)?;
    let body = format!(
        "LET $t = {{ table: $copy.kind, id: $copy.record }};
LET $label = 'Erased #' + <string> $copy.number;
{erase}IF !record::exists(type::record('erasure_log', $copy.entry)) {{
    CREATE type::record('erasure_log', $copy.entry) SET
        number = $copy.number, at = <datetime> $copy.at, kind = $copy.kind,
        record = $copy.record, fields = $copy.fields, reason = $copy.reason,
        request = $copy.request ?? NONE,
        requested_by = type::record('app_user', $copy.requested_by),
        decided_by = type::record('app_user', $copy.decided_by),
        controller = $copy.controller;
}};
UPSERT erasure_counter:only SET last = math::max([last ?? 0, $copy.number]);
",
        erase = catalog.erase_one()
    );
    for copy in &copies {
        handle
            .guarded(body.clone())
            .bind("copy", copy)
            .run()
            .await?;
    }
    remove_marked(handle, store).await?;
    if !copies.is_empty() {
        tracing::info!(
            from,
            reapplied = copies.len(),
            "erasures re-applied to a restore"
        );
    }
    Ok(copies.len())
}

// ────────────────────────────── the actions ──────────────────────────────

#[derive(Debug, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct AskInput {
    id: String,
    #[serde(default)]
    kind: Option<String>,
    reason: Reason,
}

#[derive(Debug, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct RetentionInput {
    kind: String,
    // A screen's number box sends what was typed, as text.
    #[serde(deserialize_with = "crate::wire::whole")]
    years: i64,
}

fn out<T: serde::Serialize>(value: &T) -> crate::error::Result<serde_json::Value> {
    serde_json::to_value(value).map_err(|_| crate::error::AppError::internal("action.bad_output"))
}

/// One request, as the erasure screen lists it.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct Asked {
    pub id: String,
    pub about: Option<String>,
    pub state: String,
    pub reason: Option<String>,
    pub records: i64,
    pub requested_by: Option<String>,
    pub created_at: chrono::DateTime<chrono::Utc>,
}

/// One entry of the log, as the erasure screen lists it: never a value.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub id: String,
    pub number: i64,
    pub at: chrono::DateTime<chrono::Utc>,
    pub kind: String,
    pub record: String,
    pub fields: Vec<String>,
    pub reason: String,
    pub requested_by: Option<String>,
    pub decided_by: Option<String>,
    pub controller: String,
}

/// Read one erasure subject for a module reacting to `erasure.done`. The
/// platform owns the log table; subscribers use this contract, never its SQL.
pub async fn entry(handle: &crate::db::Handle, id: &str) -> crate::error::Result<Option<Entry>> {
    let mut response = handle
        .conn()
        .query(
            "SELECT record::id(id) AS id, number, at, kind, record, fields, reason,
                    record::id(requested_by) AS requested_by,
                    record::id(decided_by) AS decided_by, controller
             FROM ONLY type::record('erasure_log', $id)",
        )
        .bind(("id", id.to_string()))
        .await
        .map_err(crate::error::AppError::from)?;
    response.take(0).map_err(crate::error::AppError::from)
}

/// The erasure actions: asking, the two lists, the retention years and the
/// monthly job. The work an approved request runs is not one of them; it is
/// an effect (`effect`), and only a decision runs it.
pub fn definitions(build: Build) -> Vec<crate::registry::ActionDef> {
    use crate::registry::{ActionDef, ActionKind};
    let _ = BUILD.set(build);
    vec![
        ActionDef {
            name: "erasure.ask",
            // The owner's: the company decides an erasure (the data controller),
            // and a second person says yes to it.
            permission: "platform.admin",
            kind: ActionKind::Write,
            confirm: true,
            script_safe: false,
            summary: "Ask for one record's personal fields to be erased; a second person decides",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let asked: AskInput = crate::wire::read(input)?;
                    let catalog = catalog()?;
                    let personal =
                        which(ctx.handle(), catalog, &asked.id, asked.kind.as_deref()).await?;
                    let target = Target {
                        table: personal.table.clone(),
                        id: asked.id.clone(),
                        fields: catalog.fields_erased(personal),
                    };
                    let request = ask(&ctx, vec![target], asked.reason).await?;
                    Ok(serde_json::json!({
                        "request": request,
                        "kind": personal.table,
                        "id": asked.id,
                        "reason": asked.reason,
                    }))
                })
            },
        },
        ActionDef {
            name: "erasure.requests",
            // The owner's and the managers': who asked for whom to be
            // forgotten is not everybody's business (`admin` is those two).
            permission: "erasure.admin",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: false,
            summary: "Erasure requests, newest first: waiting, approved and refused",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let page: crate::page::Page = crate::wire::read(input)?;
                    let listing = crate::page::read(
                        ctx.handle(),
                        crate::page::Source {
                            table: "approval_request",
                            fields: "record::id(id) AS id, about, state, input.reason AS reason,
                                     array::len(input.targets ?? []) AS records,
                                     requested_by.email AS requested_by, created_at",
                            order_by: "created_at",
                            sort_key: crate::page::SortKey::Time,
                            newest_first: true,
                            filter: &["subject = 'erasure.request'"],
                        },
                        &page,
                        Vec::new(),
                        |row: &Asked| {
                            crate::page::Cursor::at(row.created_at.to_rfc3339(), row.id.clone())
                        },
                    )
                    .await?;
                    out(&listing)
                })
            },
        },
        ActionDef {
            name: "erasure.log",
            permission: "erasure.admin",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: false,
            summary: "What was erased, newest first: when, which record, which fields, who asked and who decided",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let page: crate::page::Page = crate::wire::read(input)?;
                    let listing = crate::page::read(
                        ctx.handle(),
                        crate::page::Source {
                            table: "erasure_log",
                            fields: "record::id(id) AS id, number, at, kind, record, fields,
                                     reason, requested_by.email AS requested_by,
                                     decided_by.email AS decided_by, controller",
                            order_by: "id",
                            sort_key: crate::page::SortKey::Id,
                            newest_first: true,
                            filter: &[],
                        },
                        &page,
                        Vec::new(),
                        |row: &Entry| crate::page::Cursor::by_id(row.id.clone()),
                    )
                    .await?;
                    out(&listing)
                })
            },
        },
        ActionDef {
            name: "erasure.retention",
            permission: "erasure.admin",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: false,
            summary: "How many years this workspace keeps each kind of person",
            personal: &[],
            handler: |ctx, _input| {
                Box::pin(async move { out(&retention(ctx.handle(), catalog()?).await?) })
            },
        },
        ActionDef {
            name: "erasure.set_retention",
            permission: "platform.admin",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Change how many years this workspace keeps one kind of person",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let given: RetentionInput = crate::wire::read(input)?;
                    out(&set_retention(ctx.handle(), catalog()?, &given.kind, given.years).await?)
                })
            },
        },
        ActionDef {
            name: "erasure.due",
            permission: "platform.admin",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Open one erasure request for every record past its time; a person decides it",
            personal: &[],
            handler: |ctx, _input| {
                Box::pin(async move {
                    let found = due(&ctx, catalog()?).await?;
                    let answer = out(&found)?;
                    // A month with nothing past its time and nothing to copy
                    // wrote nothing, and says so to the chain.
                    if found.request.is_none() && found.swept.copied == 0 && found.swept.files == 0
                    {
                        return Ok(crate::registry::unchanged(answer));
                    }
                    Ok(answer)
                })
            },
        },
    ]
}

/// After every erasure: its log entry copied out of the workspace, and its
/// files removed. Nobody waits for it, and it is asked again if it fails.
pub fn subscribers() -> Vec<crate::event::SubscriberDef> {
    vec![crate::event::SubscriberDef {
        name: "erasure.sweep",
        event: DONE,
        summary: "Copy an erasure's log entry out of the workspace and remove its files",
        handler: |ctx, _event| Box::pin(async move { sweep(&ctx).await.map(|_| ()) }),
    }]
}
