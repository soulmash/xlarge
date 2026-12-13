//! Material requests (spec 019): somebody asking for something they need.
//!
//! Raised with a product and how much (more than nought, docs/invariants.md
//! 553); approved or rejected by a manager, never the person who asked; then
//! prepared, ready and delivered by the store, in that order (522), each step
//! stamped with its time and the decision with who made it (475). An approved
//! request becomes a draft purchase order once, its line priced at what the
//! product was last bought for, or at nought for a person to fill in.

use rust_decimal::Decimal;
use xlarge_platform::context::Ctx;
use xlarge_platform::db::Handle;
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::identity::Role;
use xlarge_platform::page::{Cursor, Listing, Page};
use xlarge_platform::{ids, series};

use crate::model::{At, NewLine, NewRequest, Ordering, Request, RequestFilter, RequestView};
use crate::orders::tidy;

/// The request series: TAL-2026-0001, counted again each year.
pub const SERIES: &str = "purchase.request";

const FIELDS: &str = "record::id(id) AS id, code, requester.email AS requester, \
     product.sku AS product, product.name AS product_name, qty, unit, note, needed_by, state, \
     IF decided_by = NONE THEN NONE ELSE decided_by.email END AS decided_by, decided_at, \
     preparing_at, ready_at, delivered_at, \
     IF purchase_order = NONE THEN NONE ELSE record::id(purchase_order) END AS purchase_order, \
     IF purchase_order = NONE THEN NONE ELSE purchase_order.code END AS purchase_order_code, \
     version";

async fn the_series(handle: &Handle) -> Result<()> {
    series::ensure(
        handle,
        series::NewSeries {
            key: SERIES.into(),
            prefix: "TAL-".into(),
            padding: 4,
            reset: series::Reset::Yearly,
            show_period: true,
        },
    )
    .await
    .map(|_| ())
}

fn view(request: Request) -> RequestView {
    RequestView {
        pending: request.state == "pending",
        advanceable: matches!(request.state.as_str(), "approved" | "preparing" | "ready"),
        orderable: request.state != "pending"
            && request.state != "rejected"
            && request.purchase_order.is_none(),
        request,
    }
}

/// One request.
pub async fn get(handle: &Handle, id: &str) -> Result<RequestView> {
    let mut response = handle
        .conn()
        .query(format!(
            "SELECT {FIELDS} FROM type::record('material_request', $id)"
        ))
        .bind(("id", id.trim().to_string()))
        .await
        .map_err(AppError::from)?;
    let found: Option<Request> = response.take(0).map_err(AppError::from)?;
    found
        .map(view)
        .ok_or_else(|| AppError::not_found("purchase.no_such_request").on_field("id"))
}

/// A page of requests, newest first, by state and by who asked.
pub async fn list(handle: &Handle, page: Page, filter: RequestFilter) -> Result<Listing<Request>> {
    let mut conditions: Vec<&'static str> = Vec::new();
    let mut binds = page.query_binds();
    if let Some(state) = tidy(filter.state).filter(|state| state != "all") {
        conditions.push("state = $state");
        binds.push(("state", serde_json::json!(state)));
    }
    if let Some(requester) = tidy(filter.requester) {
        conditions.push("fn::fold_key(requester.email) CONTAINS fn::fold_key($requester)");
        binds.push(("requester", serde_json::json!(requester)));
    }
    if page.searched().is_some() {
        conditions.push(
            "(fn::fold_key(code) CONTAINS fn::fold_key($query) \
              OR fn::fold_key(product.name) CONTAINS fn::fold_key($query))",
        );
    }
    xlarge_platform::page::read(
        handle,
        xlarge_platform::page::Source {
            table: "material_request",
            fields: FIELDS,
            order_by: "id",
            sort_key: xlarge_platform::page::SortKey::Id,
            newest_first: true,
            filter: &conditions,
        },
        &page,
        binds,
        |row: &Request| Cursor::by_id(row.id.clone()),
    )
    .await
}

/// Ask for something.
pub async fn raise(ctx: &Ctx, input: NewRequest) -> Result<RequestView> {
    let handle = ctx.handle();
    if input.qty <= Decimal::ZERO {
        return Err(AppError::new("purchase.quantity_must_be_positive").on_field("qty"));
    }
    let product = xlarge_module_products::published::by_sku(handle, &input.product)
        .await?
        .ok_or_else(|| AppError::not_found("purchase.no_such_product").on_field("product"))?;
    let needed_by = match tidy(input.needed_by) {
        Some(day) => Some(
            chrono::NaiveDate::parse_from_str(&day, "%Y-%m-%d")
                .map(|_| day)
                .map_err(|_| AppError::new("purchase.bad_day").on_field("neededBy"))?,
        ),
        None => None,
    };
    let unit = match tidy(input.unit) {
        Some(unit) => Some(unit),
        None => xlarge_module_products::published::unit_code(handle, &product.id).await?,
    };
    the_series(handle).await?;
    let period = series::period_now(handle, SERIES, ctx.timezone()).await?;
    let take = series::taking(SERIES, &period, "code")?;
    let _one_at_a_time = series::hold(handle).await;
    let id = ids::new_id();
    handle
        .guarded(format!(
            "{take}
             CREATE type::record('material_request', $id) SET
                 code = $code, requester = type::record('app_user', $by),
                 product = type::record('product', $product), qty = type::decimal($qty),
                 unit = $unit ?? NONE, note = $note ?? NONE, needed_by = $needed_by ?? NONE,
                 state = 'pending';"
        ))
        .bind("id", id.clone())
        .bind("by", ctx.principal().user.clone())
        .bind("product", product.id)
        .bind("qty", input.qty.to_string())
        .bind("unit", unit)
        .bind("note", tidy(input.note))
        .bind("needed_by", needed_by)
        .run()
        .await?;
    get(handle, &id).await
}

/// A material request past the day it was needed by and not delivered or
/// refused tells its asker, once (spec 117). Declared, not sown.
pub async fn overdue_rule(handle: &Handle) -> Result<()> {
    use xlarge_platform::identity::Role;
    use xlarge_platform::notify::{Level, NewRule, ensure_rule};
    ensure_rule(
        handle,
        NewRule {
            key: "purchase.request_overdue".into(),
            name: "Material request overdue".into(),
            query: "SELECT record::id(id) AS id, code, needed_by AS due, \
                    record::id(requester) AS to FROM material_request \
                    WHERE needed_by != NONE AND needed_by < $today \
                    AND state IN ['pending', 'approved', 'preparing', 'ready']"
                .into(),
            code: "purchase.alert.request_overdue".into(),
            level: Some(Level::Warning),
            role: Some(Role::Manager),
            link: Some("screen:purchase.requests".into()),
        },
    )
    .await
    .map(|_| ())
}

/// A manager's yes or no. Never the person who asked: the schema refuses it
/// whoever writes.
async fn decide(ctx: &Ctx, at: At, state: &str) -> Result<RequestView> {
    let handle = ctx.handle();
    if ctx.principal().role.rank() < Role::Manager.rank() {
        return Err(AppError::forbidden("purchase.managers_decide"));
    }
    step(handle, at, state, &ctx.principal().user).await
}

pub async fn approve(ctx: &Ctx, at: At) -> Result<RequestView> {
    decide(ctx, at, "approved").await
}

pub async fn reject(ctx: &Ctx, at: At) -> Result<RequestView> {
    decide(ctx, at, "rejected").await
}

/// The store's next step: preparing, ready, delivered.
pub async fn advance(ctx: &Ctx, at: At) -> Result<RequestView> {
    let handle = ctx.handle();
    let found = get(handle, &at.id).await?;
    let next = match found.request.state.as_str() {
        "approved" => "preparing",
        "preparing" => "ready",
        "ready" => "delivered",
        _ => return Err(AppError::new("purchase.request_cannot_move").on_field("state")),
    };
    step(handle, at, next, &ctx.principal().user).await
}

async fn step(handle: &Handle, at: At, state: &str, by: &str) -> Result<RequestView> {
    let found = get(handle, &at.id).await?;
    if found.request.version != at.version {
        return Err(AppError::conflict("purchase.stale").on_field("version"));
    }
    handle
        .guarded(
            "LET $changed = (UPDATE type::record('material_request', $id) SET state = $state,
                 decided_by = IF $state IN ['approved', 'rejected']
                              THEN type::record('app_user', $by) ELSE decided_by END,
                 decided_at = IF $state IN ['approved', 'rejected'] THEN time::now()
                              ELSE decided_at END,
                 preparing_at = IF $state = 'preparing' THEN time::now() ELSE preparing_at END,
                 ready_at = IF $state = 'ready' THEN time::now() ELSE ready_at END,
                 delivered_at = IF $state = 'delivered' THEN time::now() ELSE delivered_at END,
                 version = version + 1
             WHERE version = $version RETURN VALUE id);
             IF array::len($changed) = 0 { THROW '{\"code\":\"purchase.stale\",\"field\":\"version\"}' };",
        )
        .bind("id", found.request.id.clone())
        .bind("state", state.to_string())
        .bind("by", by.to_string())
        .bind("version", at.version)
        .run()
        .await?;
    get(handle, &found.request.id).await
}

/// An approved request as a draft purchase order with a supplier, once. Its
/// line is priced at what the product was last bought for, or at nought.
pub async fn order(ctx: &Ctx, input: Ordering) -> Result<crate::model::Order> {
    let handle = ctx.handle();
    let found = get(handle, &input.id).await?;
    if !found.orderable {
        return Err(AppError::new("purchase.request_not_orderable").on_field("state"));
    }
    let created = crate::orders::create(
        ctx,
        crate::model::NewOrder {
            partner: input.partner,
            currency: None,
            note: Some(format!(
                "{} ({})",
                found.request.code, found.request.requester
            )),
        },
    )
    .await?;
    let product = xlarge_module_products::published::by_sku(handle, &found.request.product)
        .await?
        .ok_or_else(|| AppError::not_found("purchase.no_such_product").on_field("product"))?;
    let price = crate::orders::last_price(handle, &product.id)
        .await?
        .unwrap_or(Decimal::ZERO);
    let added = crate::orders::add_line(
        ctx,
        NewLine {
            id: created.row.id.clone(),
            product: found.request.product.clone(),
            variant: None,
            qty: found.request.qty,
            unit: found.request.unit.clone(),
            unit_price: price,
            discount: None,
            expected_on: None,
            vat_code: "KDV20A".into(),
            description: None,
        },
    )
    .await;
    // A workspace without the usual buying rate: the order is there without
    // its line, for a person to finish.
    if let Err(err) = added
        && err.code != "purchase.no_such_vat"
        && err.code != "purchase.vat_not_for_buying"
    {
        return Err(err);
    }
    handle
        .guarded(
            "UPDATE type::record('material_request', $id) SET
                 purchase_order = type::record('purchase_order', $order), version = version + 1;",
        )
        .bind("id", found.request.id.clone())
        .bind("order", created.row.id.clone())
        .run()
        .await?;
    crate::orders::get(handle, &created.row.id).await
}
