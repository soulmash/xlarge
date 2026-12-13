//! Event types (spec 190): a template of default tickets, seats, questions
//! and mails, copied onto an event made from it.

use xlarge_platform::context::Ctx;
use xlarge_platform::db::Handle;
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::ids;
use xlarge_platform::page::{Cursor, Listing, Page, SortKey, Source};
use xlarge_platform::wire::tidy;

use crate::model::{
    EventType, NewType, NewTypeMail, NewTypeQuestion, NewTypeTicket, TypeMail, TypeQuestion,
    TypeTicket,
};

const TYPE_FIELDS: &str = "record::id(id) AS id, name, seat_limit, created_at";

const TICKET_FIELDS: &str = "record::id(id) AS id, record::id(event_type) AS event_type, name, \
     price_kurus, seat_limit, created_at";

const QUESTION_FIELDS: &str = "record::id(id) AS id, record::id(event_type) AS event_type, prompt, \
     kind, scope, choices, created_at";

const MAIL_FIELDS: &str = "record::id(id) AS id, record::id(event_type) AS event_type, moment, \
     offset_n, offset_unit, template, created_at";

/// One event type, by its id.
pub async fn one(handle: &Handle, id: &str) -> Result<EventType> {
    let mut found = handle
        .conn()
        .query(format!(
            "SELECT {TYPE_FIELDS} FROM type::record('event_type', $id)"
        ))
        .bind(("id", id.to_string()))
        .await
        .map_err(AppError::from)?;
    let row: Option<EventType> = found.take(0).map_err(AppError::from)?;
    row.ok_or_else(|| AppError::not_found("company_events.no_such_type").with("id", id))
}

/// Every event type, the one made first first.
pub async fn list(handle: &Handle) -> Result<Vec<EventType>> {
    let mut found = handle
        .conn()
        .query(format!(
            "SELECT {TYPE_FIELDS} FROM event_type ORDER BY created_at, id"
        ))
        .await
        .map_err(AppError::from)?;
    found.take(0).map_err(AppError::from)
}

/// A page of event types, searched by name.
pub async fn list_page(handle: &Handle, page: &Page) -> Result<Listing<EventType>> {
    let mut conditions: Vec<&'static str> = Vec::new();
    let binds = page.query_binds();
    if page.searched().is_some() {
        conditions.push("fn::fold_key(name) CONTAINS fn::fold_key($query)");
    }
    xlarge_platform::page::read(
        handle,
        Source {
            table: "event_type",
            fields: TYPE_FIELDS,
            order_by: "id",
            sort_key: SortKey::Id,
            newest_first: true,
            filter: &conditions,
        },
        page,
        binds,
        |row: &EventType| Cursor::by_id(row.id.clone()),
    )
    .await
}

/// The types, for someone who may write events.
pub async fn list_for(ctx: &Ctx, page: Page) -> Result<Listing<EventType>> {
    list_page(ctx.handle(), &page).await
}

/// The default tickets on a type, the one added first first.
pub async fn tickets(handle: &Handle, event_type: &str) -> Result<Vec<TypeTicket>> {
    let mut found = handle
        .conn()
        .query(format!(
            "SELECT {TICKET_FIELDS} FROM event_type_ticket
             WHERE event_type = type::record('event_type', $type) ORDER BY created_at, id"
        ))
        .bind(("type", event_type.to_string()))
        .await
        .map_err(AppError::from)?;
    found.take(0).map_err(AppError::from)
}

/// The default questions on a type.
pub async fn questions(handle: &Handle, event_type: &str) -> Result<Vec<TypeQuestion>> {
    let mut found = handle
        .conn()
        .query(format!(
            "SELECT {QUESTION_FIELDS} FROM event_type_question
             WHERE event_type = type::record('event_type', $type) ORDER BY created_at, id"
        ))
        .bind(("type", event_type.to_string()))
        .await
        .map_err(AppError::from)?;
    found.take(0).map_err(AppError::from)
}

/// The default mails on a type.
pub async fn mails(handle: &Handle, event_type: &str) -> Result<Vec<TypeMail>> {
    let mut found = handle
        .conn()
        .query(format!(
            "SELECT {MAIL_FIELDS} FROM event_type_mail
             WHERE event_type = type::record('event_type', $type) ORDER BY created_at, id"
        ))
        .bind(("type", event_type.to_string()))
        .await
        .map_err(AppError::from)?;
    found.take(0).map_err(AppError::from)
}

/// A new event type: its name and how many seats a default ticket takes.
pub async fn create(ctx: &Ctx, input: NewType) -> Result<EventType> {
    let name = tidy(Some(input.name))
        .ok_or_else(|| AppError::new("company_events.type_name_needed").on_field("name"))?;
    if name.chars().count() > 120 {
        return Err(AppError::new("company_events.type_name_long").on_field("name"));
    }
    if input.seat_limit < 1 {
        return Err(AppError::new("company_events.bad_seat_limit").on_field("seatLimit"));
    }
    let id = ids::new_id();
    ctx.handle()
        .guarded("CREATE type::record('event_type', $id) SET name = $name, seat_limit = $seats;")
        .bind("id", &id)
        .bind("name", name)
        .bind("seats", input.seat_limit)
        .run()
        .await?;
    one(ctx.handle(), &id).await
}

/// A default ticket on a type. The organiser, or a manager: anyone who may
/// write events.
pub async fn add_ticket(ctx: &Ctx, input: NewTypeTicket) -> Result<TypeTicket> {
    one(ctx.handle(), &input.event_type).await?;
    let name = tidy(Some(input.name))
        .ok_or_else(|| AppError::new("company_events.ticket_name_needed").on_field("name"))?;
    if name.chars().count() > 120 {
        return Err(AppError::new("company_events.ticket_name_needed").on_field("name"));
    }
    if input.price_kurus < 0 {
        return Err(AppError::new("company_events.bad_price").on_field("priceKurus"));
    }
    if input.seat_limit < 1 {
        return Err(AppError::new("company_events.bad_seat_limit").on_field("seatLimit"));
    }
    let id = ids::new_id();
    ctx.handle()
        .guarded(
            "CREATE type::record('event_type_ticket', $id) SET
                 event_type = type::record('event_type', $type), name = $name,
                 price_kurus = $price, seat_limit = $seats;",
        )
        .bind("id", &id)
        .bind("type", input.event_type)
        .bind("name", name)
        .bind("price", input.price_kurus)
        .bind("seats", input.seat_limit)
        .run()
        .await?;
    one_ticket(ctx.handle(), &id).await
}

/// A default question on a type.
pub async fn add_question(ctx: &Ctx, input: NewTypeQuestion) -> Result<TypeQuestion> {
    one(ctx.handle(), &input.event_type).await?;
    let prompt = tidy(Some(input.prompt))
        .ok_or_else(|| AppError::new("company_events.question_prompt_needed").on_field("prompt"))?;
    if prompt.chars().count() > 200 {
        return Err(AppError::new("company_events.question_prompt_long").on_field("prompt"));
    }
    let kind = kind_of(&input.kind)?;
    let scope = scope_of(&input.scope)?;
    let choices = choices_of(input.choices, &kind)?;
    let id = ids::new_id();
    ctx.handle()
        .guarded(
            "CREATE type::record('event_type_question', $id) SET
                 event_type = type::record('event_type', $type), prompt = $prompt,
                 kind = $kind, scope = $scope, choices = $choices;",
        )
        .bind("id", &id)
        .bind("type", input.event_type)
        .bind("prompt", prompt)
        .bind("kind", kind)
        .bind("scope", scope)
        .bind("choices", choices)
        .run()
        .await?;
    one_question(ctx.handle(), &id).await
}

/// A default mail on a type.
pub async fn add_mail(ctx: &Ctx, input: NewTypeMail) -> Result<TypeMail> {
    one(ctx.handle(), &input.event_type).await?;
    let moment = moment_of(&input.moment)?;
    if input.offset_n < 0 {
        return Err(AppError::new("company_events.bad_mail_offset").on_field("offsetN"));
    }
    let unit = unit_of(&input.offset_unit)?;
    let template = tidy(Some(input.template))
        .ok_or_else(|| AppError::new("company_events.mail_template_needed").on_field("template"))?;
    if template.chars().count() > 64 {
        return Err(AppError::new("company_events.mail_template_long").on_field("template"));
    }
    let id = ids::new_id();
    ctx.handle()
        .guarded(
            "CREATE type::record('event_type_mail', $id) SET
                 event_type = type::record('event_type', $type), moment = $moment,
                 offset_n = $n, offset_unit = $unit, template = $template;",
        )
        .bind("id", &id)
        .bind("type", input.event_type)
        .bind("moment", moment)
        .bind("n", input.offset_n)
        .bind("unit", unit)
        .bind("template", template)
        .run()
        .await?;
    one_mail(ctx.handle(), &id).await
}

/// Copy this type's default tickets onto a new event. No tickets on the type
/// means one free ticket named after the type, with the type's seat limit.
pub async fn copy_tickets(handle: &Handle, event: &str, event_type: &str) -> Result<()> {
    let kind = one(handle, event_type).await?;
    let defaults = tickets(handle, event_type).await?;
    if defaults.is_empty() {
        write_ticket(handle, event, &kind.name, 0, kind.seat_limit).await?;
        return Ok(());
    }
    for ticket in defaults {
        write_ticket(
            handle,
            event,
            &ticket.name,
            ticket.price_kurus,
            ticket.seat_limit,
        )
        .await?;
    }
    Ok(())
}

async fn write_ticket(
    handle: &Handle,
    event: &str,
    name: &str,
    price_kurus: i64,
    seat_limit: i64,
) -> Result<()> {
    let id = ids::new_id();
    handle
        .guarded(
            "CREATE type::record('event_ticket_type', $id) SET
                 event = type::record('event', $event), name = $name,
                 price_kurus = $price, seat_limit = $seats;",
        )
        .bind("id", &id)
        .bind("event", event.to_string())
        .bind("name", name.to_string())
        .bind("price", price_kurus)
        .bind("seats", seat_limit)
        .run()
        .await?;
    Ok(())
}

pub(crate) fn kind_of(kind: &str) -> Result<String> {
    match kind.trim() {
        "text" | "one" | "several" => Ok(kind.trim().into()),
        _ => Err(AppError::new("company_events.bad_question_kind").on_field("kind")),
    }
}

pub(crate) fn scope_of(scope: &str) -> Result<String> {
    match scope.trim() {
        "registration" | "attendee" => Ok(scope.trim().into()),
        _ => Err(AppError::new("company_events.bad_question_scope").on_field("scope")),
    }
}

pub(crate) fn choices_of(text: Option<String>, kind: &str) -> Result<Vec<String>> {
    let pieces = tidy(text)
        .map(|text| {
            text.split([',', '\n'])
                .map(str::trim)
                .filter(|piece| !piece.is_empty())
                .map(str::to_string)
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    for piece in &pieces {
        if piece.chars().count() > 120 {
            return Err(AppError::new("company_events.bad_choice").on_field("choices"));
        }
    }
    match kind {
        "text" => Ok(Vec::new()),
        "one" | "several" if pieces.len() < 2 => {
            Err(AppError::new("company_events.choices_needed").on_field("choices"))
        }
        _ => Ok(pieces),
    }
}

pub(crate) fn moment_of(moment: &str) -> Result<String> {
    match moment.trim() {
        "after_registration" | "before_event" | "after_event" => Ok(moment.trim().into()),
        _ => Err(AppError::new("company_events.bad_mail_moment").on_field("moment")),
    }
}

pub(crate) fn unit_of(unit: &str) -> Result<String> {
    match unit.trim() {
        "hours" | "days" => Ok(unit.trim().into()),
        _ => Err(AppError::new("company_events.bad_mail_unit").on_field("offsetUnit")),
    }
}

async fn one_ticket(handle: &Handle, id: &str) -> Result<TypeTicket> {
    let mut found = handle
        .conn()
        .query(format!(
            "SELECT {TICKET_FIELDS} FROM type::record('event_type_ticket', $id)"
        ))
        .bind(("id", id.to_string()))
        .await
        .map_err(AppError::from)?;
    let row: Option<TypeTicket> = found.take(0).map_err(AppError::from)?;
    row.ok_or_else(|| AppError::not_found("company_events.no_such_ticket").with("id", id))
}

async fn one_question(handle: &Handle, id: &str) -> Result<TypeQuestion> {
    let mut found = handle
        .conn()
        .query(format!(
            "SELECT {QUESTION_FIELDS} FROM type::record('event_type_question', $id)"
        ))
        .bind(("id", id.to_string()))
        .await
        .map_err(AppError::from)?;
    let row: Option<TypeQuestion> = found.take(0).map_err(AppError::from)?;
    row.ok_or_else(|| AppError::not_found("company_events.no_such_question").with("id", id))
}

async fn one_mail(handle: &Handle, id: &str) -> Result<TypeMail> {
    let mut found = handle
        .conn()
        .query(format!(
            "SELECT {MAIL_FIELDS} FROM type::record('event_type_mail', $id)"
        ))
        .bind(("id", id.to_string()))
        .await
        .map_err(AppError::from)?;
    let row: Option<TypeMail> = found.take(0).map_err(AppError::from)?;
    row.ok_or_else(|| AppError::not_found("company_events.no_such_mail").with("id", id))
}
