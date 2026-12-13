//! Opening a recall freezes what a lot touched, then tells each customer once.
//!
//! Results, the samples they were drawn from and certificates come from the
//! wired `evidence` (spec 207 step 3.3): the results the lot was used on, and
//! the certificates of the lots those samples were drawn from and of the
//! source lot itself. Customers are the samples' customers. With no evidence
//! wired, a recall freezes nothing and tells nobody. Mail goes through
//! `outgoing::queue`, so the same customer of the same recall is told once.

use std::collections::{BTreeMap, BTreeSet};

use xlarge_platform::context::Ctx;
use xlarge_platform::db::Handle;
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::outgoing::{self, Outgoing};
use xlarge_platform::page::{Cursor, Listing, Page};
use xlarge_platform::{ids, series};

use crate::evidence::Evidence;
use crate::model::{Filter, Finding, Notice, Opening, Recall, RecallRow};

const SERIES: &str = "recall";

const FIELDS: &str = "record::id(id) AS id, code, source, source_code, source_kind, state";

const FINDING: &str = "record::id(id) AS id, kind, subject, sample_code, method_code, \
     parameter, value_text, result_state, used_on, number, revision, lot_code, day";

const NOTICE: &str = "record::id(id) AS id, partner, partner_name, address, queued, mail";

struct Frozen {
    kind: &'static str,
    subject: String,
    sample_code: Option<String>,
    method_code: Option<String>,
    parameter: Option<String>,
    value_text: Option<String>,
    result_state: Option<String>,
    used_on: Option<String>,
    number: Option<String>,
    revision: Option<i64>,
    lot_code: Option<String>,
    day: Option<String>,
}

struct Customer {
    partner: String,
    name: String,
    address: Option<String>,
}

fn say(code: &str, params: &[(&str, &str)]) -> String {
    xlarge_platform::i18n::say_from(crate::dictionary, "en", code, params)
}

fn kind_of(asked: Option<&str>) -> Result<&'static str> {
    match asked.map(str::trim).filter(|kind| !kind.is_empty()) {
        None | Some("lot") => Ok("lot"),
        Some("standard") => Ok("standard"),
        Some(_) => Err(AppError::new("recall.bad_kind").on_field("kind")),
    }
}

fn same_code(left: &str, right: &str) -> bool {
    left.trim().eq_ignore_ascii_case(right.trim())
}

async fn certificates_for(
    ctx: &Ctx,
    evidence: &dyn Evidence,
    codes: &BTreeSet<String>,
) -> Result<Vec<Frozen>> {
    let mut found = Vec::new();
    let mut seen = BTreeSet::new();
    for code in codes {
        for row in evidence.certificates(ctx, code).await? {
            if same_code(&row.lot_code, code) && seen.insert(row.id.clone()) {
                found.push(Frozen {
                    kind: "certificate",
                    subject: row.id,
                    sample_code: None,
                    method_code: None,
                    parameter: None,
                    value_text: None,
                    result_state: None,
                    used_on: None,
                    number: Some(row.number),
                    revision: Some(row.revision),
                    lot_code: Some(row.lot_code),
                    day: Some(row.day),
                });
            }
        }
    }
    found.sort_by(|left, right| left.subject.cmp(&right.subject));
    Ok(found)
}

/// The results a lot was used on, the certificates of those samples' lots
/// (and of the lot itself), and one customer per partner. Nothing when no
/// vertical answers `evidence`.
async fn gather(ctx: &Ctx, lot: &str) -> Result<(Vec<Frozen>, Vec<Customer>)> {
    let Some(evidence) = crate::evidence::source() else {
        return Ok((Vec::new(), Vec::new()));
    };
    let touched = evidence.touched(ctx, lot).await?;
    let mut findings = Vec::new();
    let mut codes = BTreeSet::new();
    let mut customers: BTreeMap<String, Customer> = BTreeMap::new();
    if let Some(named) = xlarge_module_stock::published::lot_named(ctx.handle(), lot).await? {
        codes.insert(named.code);
    }
    for line in touched {
        if let Some(code) = line
            .sample_lot
            .as_deref()
            .map(str::trim)
            .filter(|code| !code.is_empty())
        {
            codes.insert(code.to_string());
        }
        if let Some(partner) = line.customer.clone().filter(|partner| !partner.is_empty()) {
            customers.entry(partner.clone()).or_insert(Customer {
                partner,
                name: line.customer_name.clone().unwrap_or_default(),
                address: None,
            });
        }
        findings.push(Frozen {
            kind: "result",
            subject: line.test,
            sample_code: Some(line.sample_code),
            method_code: Some(line.method_code),
            parameter: Some(line.parameter),
            value_text: line.value_text,
            result_state: line.result_state,
            used_on: Some(line.used_on),
            number: None,
            revision: None,
            lot_code: None,
            day: None,
        });
    }
    findings.extend(certificates_for(ctx, evidence, &codes).await?);
    let mut people = Vec::new();
    for (partner, mut customer) in customers {
        customer.address =
            xlarge_module_partners::published::email_of(ctx.handle(), &partner).await?;
        people.push(customer);
    }
    Ok((findings, people))
}

pub async fn row(handle: &Handle, id: &str) -> Result<RecallRow> {
    let mut found = handle
        .conn()
        .query(format!("SELECT {FIELDS} FROM type::record('recall', $id)"))
        .bind(("id", id.trim().to_string()))
        .await
        .map_err(AppError::from)?;
    let one: Option<RecallRow> = found.take(0).map_err(AppError::from)?;
    one.ok_or_else(|| AppError::not_found("recall.no_such_recall").with("id", id))
}

async fn findings(handle: &Handle, id: &str) -> Result<Vec<Finding>> {
    let mut found = handle
        .conn()
        .query(format!(
            "SELECT {FINDING} FROM recall_finding \
             WHERE recall = type::record('recall', $id) ORDER BY kind, subject"
        ))
        .bind(("id", id.to_string()))
        .await
        .map_err(AppError::from)?;
    found.take(0).map_err(AppError::from)
}

async fn notices(handle: &Handle, id: &str) -> Result<Vec<Notice>> {
    let mut found = handle
        .conn()
        .query(format!(
            "SELECT {NOTICE} FROM recall_notice \
             WHERE recall = type::record('recall', $id) ORDER BY partner"
        ))
        .bind(("id", id.to_string()))
        .await
        .map_err(AppError::from)?;
    found.take(0).map_err(AppError::from)
}

pub async fn get(ctx: &Ctx, id: &str) -> Result<Recall> {
    let row = row(ctx.handle(), id).await?;
    Ok(Recall {
        findings: findings(ctx.handle(), &row.id).await?,
        notices: notices(ctx.handle(), &row.id).await?,
        row,
    })
}

pub async fn list(ctx: &Ctx, filter: Filter) -> Result<Listing<RecallRow>> {
    let page = Page {
        cursor: filter.cursor,
        limit: filter.limit.and_then(|limit| u32::try_from(limit).ok()),
        query: filter.query,
    };
    let mut conditions: Vec<&str> = Vec::new();
    let binds = page.query_binds();
    if page.searched().is_some() {
        conditions.push(
            "(fn::fold_key(code) CONTAINS fn::fold_key($query) \
              OR fn::fold_key(source_code) CONTAINS fn::fold_key($query))",
        );
    }
    xlarge_platform::page::read(
        ctx.handle(),
        xlarge_platform::page::Source {
            table: "recall",
            fields: FIELDS,
            order_by: "id",
            sort_key: xlarge_platform::page::SortKey::Id,
            newest_first: true,
            filter: &conditions,
        },
        &page,
        binds,
        |row: &RecallRow| Cursor::by_id(row.id.clone()),
    )
    .await
}

fn bind_frozen<'a>(
    mut write: xlarge_platform::db::Guarded<'a>,
    rows: &'a [Frozen],
) -> xlarge_platform::db::Guarded<'a> {
    for (index, row) in rows.iter().enumerate() {
        write = write
            .bind(format!("kind{index}"), row.kind)
            .bind(format!("subject{index}"), row.subject.clone())
            .bind(format!("sample{index}"), row.sample_code.clone())
            .bind(format!("method{index}"), row.method_code.clone())
            .bind(format!("parameter{index}"), row.parameter.clone())
            .bind(format!("value{index}"), row.value_text.clone())
            .bind(format!("state{index}"), row.result_state.clone())
            .bind(format!("used{index}"), row.used_on.clone())
            .bind(format!("number{index}"), row.number.clone())
            .bind(format!("revision{index}"), row.revision)
            .bind(format!("lot{index}"), row.lot_code.clone())
            .bind(format!("day{index}"), row.day.clone());
    }
    write
}

fn bind_customers<'a>(
    mut write: xlarge_platform::db::Guarded<'a>,
    rows: &'a [Customer],
) -> xlarge_platform::db::Guarded<'a> {
    for (index, row) in rows.iter().enumerate() {
        write = write
            .bind(format!("partner{index}"), row.partner.clone())
            .bind(format!("name{index}"), row.name.clone())
            .bind(format!("address{index}"), row.address.clone());
    }
    write
}

pub async fn open(ctx: &Ctx, input: Opening) -> Result<Recall> {
    let lot = input.lot.trim();
    if lot.is_empty() {
        return Err(AppError::new("field.required").on_field("lot"));
    }
    let kind = kind_of(input.kind.as_deref())?;
    let named = xlarge_module_stock::published::lot_named(ctx.handle(), lot)
        .await?
        .ok_or_else(|| AppError::not_found("recall.no_such_lot").on_field("lot"))?;
    let (frozen, customers) = gather(ctx, lot).await?;
    let id = ids::new_id();
    let period = series::period_now(ctx.handle(), SERIES, ctx.timezone()).await?;
    let take = series::taking(SERIES, &period, "code")?;
    let mut body = format!(
        "{take}
         CREATE type::record('recall', $id) SET
             code = $code, source = $source, source_code = $source_code,
             source_kind = $source_kind, state = 'open',
             opened_by = type::record('app_user', $me);"
    );
    for index in 0..frozen.len() {
        body.push_str(&format!(
            "CREATE recall_finding SET
                 recall = type::record('recall', $id), kind = $kind{index},
                 subject = $subject{index}, sample_code = $sample{index} ?? NONE,
                 method_code = $method{index} ?? NONE, parameter = $parameter{index} ?? NONE,
                 value_text = $value{index} ?? NONE, result_state = $state{index} ?? NONE,
                 used_on = $used{index} ?? NONE, number = $number{index} ?? NONE,
                 revision = $revision{index} ?? NONE, lot_code = $lot{index} ?? NONE,
                 day = $day{index} ?? NONE;"
        ));
    }
    for index in 0..customers.len() {
        body.push_str(&format!(
            "CREATE recall_notice SET
                 recall = type::record('recall', $id), partner = $partner{index},
                 partner_name = $name{index}, address = $address{index} ?? NONE,
                 queued = false, mail = NONE;"
        ));
    }
    let write = ctx
        .handle()
        .guarded(body)
        .bind("id", &id)
        .bind("source", lot.to_string())
        .bind("source_code", named.code)
        .bind("source_kind", kind)
        .bind("me", ctx.actor());
    bind_customers(bind_frozen(write, &frozen), &customers)
        .run()
        .await?;
    tell(ctx, &id).await
}

/// Queue a notice for every customer of this recall who has not been told.
/// A second call finds the mail already queued and writes nothing more.
pub async fn tell(ctx: &Ctx, id: &str) -> Result<Recall> {
    let current = get(ctx, id).await?;
    let results = current
        .findings
        .iter()
        .filter(|finding| finding.kind == "result")
        .count()
        .to_string();
    let certificates = current
        .findings
        .iter()
        .filter(|finding| finding.kind == "certificate")
        .count()
        .to_string();
    let subject = say(
        "recall.mail.subject",
        &[("code", current.row.code.as_str())],
    );
    let body = xlarge_platform::i18n::in_every_language_from(
        crate::dictionary,
        "recall.mail.body",
        &[
            ("lot", current.row.source_code.as_str()),
            ("results", results.as_str()),
            ("certificates", certificates.as_str()),
        ],
    );
    for notice in &current.notices {
        if notice.queued {
            continue;
        }
        let Some(address) = notice
            .address
            .as_deref()
            .map(str::trim)
            .filter(|address| !address.is_empty())
        else {
            continue;
        };
        let queued = outgoing::queue(
            ctx,
            Outgoing {
                kind: "recall.notice".into(),
                about: current.row.id.clone(),
                address: address.to_string(),
                subject: subject.clone(),
                body: body.clone(),
                files: Vec::new(),
                draft: false,
                for_whom: Some(format!("partner:{}", notice.partner)),
            },
        )
        .await?;
        ctx.handle()
            .guarded(
                "UPDATE recall_notice SET queued = true, mail = $mail ?? NONE
                 WHERE recall = type::record('recall', $id) AND partner = $partner
                   AND queued = false",
            )
            .bind("id", &current.row.id)
            .bind("partner", &notice.partner)
            .bind("mail", queued.map(|mail| mail.id))
            .run()
            .await?;
    }
    get(ctx, &current.row.id).await
}
