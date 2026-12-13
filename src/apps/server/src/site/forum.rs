//! The forum: boards, questions and threads.

use super::*;

pub(super) async fn forum_index(
    State(api): State<Api>,
    headers: HeaderMap,
    tenant: Option<Extension<TenantId>>,
) -> Response {
    let Some((handle, theme, language)) = opened(&api, tenant.as_ref(), &headers).await else {
        return missing_page(&headers);
    };
    let Ok(forums) = xlarge_module_website::forum::boards(&handle).await else {
        return missing_page(&headers);
    };
    document(
        StatusCode::OK,
        HTML,
        xlarge_module_website::draw::forum_list(&theme, language, &forums),
    )
}

/// Which tag the board is narrowed to, when the address names one.
#[derive(serde::Deserialize)]
pub(super) struct ForumFilter {
    #[serde(default)]
    tag: String,
}

pub(super) async fn forum_board(
    State(api): State<Api>,
    Path(slug): Path<String>,
    Query(filter): Query<ForumFilter>,
    headers: HeaderMap,
    tenant: Option<Extension<TenantId>>,
) -> Response {
    let tag = tag_of(&filter);
    let Some(page) = forum_board_html(&api, tenant.as_ref(), &headers, &slug, None, tag).await
    else {
        return missing_page(&headers);
    };
    document(StatusCode::OK, HTML, page)
}

pub(super) async fn forum_ask(
    State(api): State<Api>,
    Path(slug): Path<String>,
    Query(filter): Query<ForumFilter>,
    headers: HeaderMap,
    tenant: Option<Extension<TenantId>>,
    Form(fields): Form<HashMap<String, String>>,
) -> Response {
    let tag = tag_of(&filter);
    let Some(page) =
        forum_board_html(&api, tenant.as_ref(), &headers, &slug, Some(&fields), tag).await
    else {
        return missing_page(&headers);
    };
    document(StatusCode::OK, HTML, page)
}

/// A blank tag is the whole board; anything else narrows it.
fn tag_of(filter: &ForumFilter) -> Option<&str> {
    let tag = filter.tag.trim();
    (!tag.is_empty()).then_some(tag)
}

pub(super) async fn forum_thread(
    State(api): State<Api>,
    Path((forum, question)): Path<(String, String)>,
    headers: HeaderMap,
    tenant: Option<Extension<TenantId>>,
) -> Response {
    let Some(page) =
        forum_thread_html(&api, tenant.as_ref(), &headers, &forum, &question, None).await
    else {
        return missing_page(&headers);
    };
    document(StatusCode::OK, HTML, page)
}

pub(super) async fn forum_talk(
    State(api): State<Api>,
    Path((forum, question)): Path<(String, String)>,
    headers: HeaderMap,
    tenant: Option<Extension<TenantId>>,
    Form(fields): Form<HashMap<String, String>>,
) -> Response {
    let Some(page) = forum_thread_html(
        &api,
        tenant.as_ref(),
        &headers,
        &forum,
        &question,
        Some(&fields),
    )
    .await
    else {
        return missing_page(&headers);
    };
    document(StatusCode::OK, HTML, page)
}

/// The board, after an optional question. A post without a portal token is a 404.
async fn forum_board_html(
    api: &Api,
    tenant: Option<&Extension<TenantId>>,
    headers: &HeaderMap,
    slug: &str,
    fields: Option<&HashMap<String, String>>,
    tag: Option<&str>,
) -> Option<String> {
    let (handle, theme, language) = opened(api, tenant, headers).await?;
    let token = presented_token(headers, fields);
    let subject = match &token {
        Some(token) => portal_subject(&handle, token).await,
        None => None,
    };
    if fields.is_some() && subject.is_none() {
        return None;
    }
    if let Some(fields) = fields {
        let subject = subject.as_deref()?;
        if fields.get("intent").map(String::as_str) != Some("ask") {
            return None;
        }
        let title = fields.get("title").map(String::as_str).unwrap_or("");
        let body = fields.get("body").map(String::as_str).unwrap_or("");
        let tags: Vec<String> = fields
            .get("tags")
            .map(|text| {
                text.split(',')
                    .map(str::trim)
                    .filter(|tag| !tag.is_empty())
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default();
        let board = xlarge_module_website::forum::board(&handle, slug)
            .await
            .ok()??;
        xlarge_module_website::forum::ask(
            &handle,
            subject,
            &board.forum.id,
            title,
            body,
            None,
            &tags,
        )
        .await
        .ok()?;
    }
    let board = xlarge_module_website::forum::board_with_tag(&handle, slug, tag)
        .await
        .ok()??;
    let session = subject.as_ref().and(token.as_deref());
    Some(xlarge_module_website::draw::forum_board(
        &theme, language, &board, session,
    ))
}

/// The question, after an optional reply, vote or acceptance.
async fn forum_thread_html(
    api: &Api,
    tenant: Option<&Extension<TenantId>>,
    headers: &HeaderMap,
    forum_slug: &str,
    question_slug: &str,
    fields: Option<&HashMap<String, String>>,
) -> Option<String> {
    let (handle, theme, language) = opened(api, tenant, headers).await?;
    let token = presented_token(headers, fields);
    let subject = match &token {
        Some(token) => portal_subject(&handle, token).await,
        None => None,
    };
    if fields.is_some() && subject.is_none() {
        return None;
    }
    if let Some(fields) = fields {
        let subject = subject.as_deref()?;
        let intent = fields.get("intent").map(String::as_str).unwrap_or("");
        let open =
            xlarge_module_website::forum::thread(&handle, forum_slug, question_slug, Some(subject))
                .await
                .ok()??;
        let wrote = match intent {
            "reply" => {
                let body = fields.get("body").map(String::as_str).unwrap_or("");
                xlarge_module_website::forum::reply(&handle, subject, &open.question_id, body)
                    .await
                    .map(|_| ())
            }
            "up" | "down" => {
                let kind = fields.get("kind").map(String::as_str).unwrap_or("");
                let target = fields.get("target").map(String::as_str).unwrap_or("");
                let direction = if intent == "up" { 1 } else { -1 };
                xlarge_module_website::forum::vote(&handle, subject, kind, target, direction)
                    .await
                    .map(|_| ())
            }
            "accept" => {
                let answer = fields.get("answer").map(String::as_str).unwrap_or("");
                let version = fields.get("version")?.parse().ok()?;
                xlarge_module_website::forum::accept(
                    &handle,
                    subject,
                    &open.question_id,
                    answer,
                    version,
                )
                .await
                .map(|_| ())
            }
            _ => return None,
        };
        wrote.ok()?;
    }
    let thread = xlarge_module_website::forum::thread(
        &handle,
        forum_slug,
        question_slug,
        subject.as_deref(),
    )
    .await
    .ok()??;
    let session = subject.as_ref().and(token.as_deref());
    Some(xlarge_module_website::draw::forum_thread(
        &theme, language, &thread, session,
    ))
}
