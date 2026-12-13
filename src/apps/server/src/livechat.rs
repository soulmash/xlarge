//! The site's live chat (spec 178, B42). A site host answers `/chat`; the
//! staff side is the conversation's team channel in the talk screen.

use std::collections::HashMap;

use axum::Router;
use axum::extract::{Extension, Form, Query, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use xlarge_platform::context::Ctx;
use xlarge_platform::db::TenantId;

use crate::http::Api;

pub fn router(api: Api) -> Router {
    Router::new()
        .route("/chat", get(page))
        .route("/chat/widget.js", get(widget))
        .route("/chat/open", post(open))
        .route("/chat/conversation", get(one))
        .route("/chat/say", post(say))
        .route("/chat/bot", post(bot))
        .route("/chat/rate", post(rate))
        .route("/chat/transcript", post(transcript))
        .route("/chat/transcript/confirm", get(confirm_page).post(confirm))
        .with_state(api)
}

const TOKEN_HEADER: &str = "x-livechat-token";
const FORM_SCRIPT: &str = r#"(function () {
  if (window.__xlargeChatForms || !document.body.hasAttribute('data-livechat')) { return; }
  window.__xlargeChatForms = true;
  document.addEventListener('submit', async function (event) {
    var form = event.target;
    if (!form.hasAttribute('data-livechat')) { return; }
    event.preventDefault();
    var data = new FormData(form);
    if (event.submitter && event.submitter.name) {
      data.append(event.submitter.name, event.submitter.value);
    }
    var token = sessionStorage.getItem('xlarge-livechat-token');
    var headers = token ? {'X-Livechat-Token': token} : {};
    var response = await fetch(form.action, {
      method: 'POST', body: new URLSearchParams(data), headers: headers
    });
    var renewed = response.headers.get('X-Livechat-Token');
    if (renewed) { sessionStorage.setItem('xlarge-livechat-token', renewed); }
    var next = new DOMParser().parseFromString(await response.text(), 'text/html');
    document.documentElement.innerHTML = next.documentElement.innerHTML;
    if (renewed && form.action.endsWith('/chat/open')) {
      history.replaceState(null, '', '/chat/conversation');
    }
  });
})();
"#;

fn widget_script(language: &str) -> String {
    let mut script = xlarge_module_livechat::chat::widget_script(language);
    script.push_str(FORM_SCRIPT);
    script
}

fn visitor_token(headers: &HeaderMap) -> Option<&str> {
    headers.get(TOKEN_HEADER)?.to_str().ok()
}

fn with_token(mut response: Response, token: &str) -> Response {
    let Ok(value) = HeaderValue::from_str(token) else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    response.headers_mut().insert(TOKEN_HEADER, value);
    response
}

async fn here(api: &Api, tenant: &TenantId) -> Option<Ctx> {
    let live = xlarge_platform::entitlement::live(&api.db, tenant.as_str())
        .await
        .ok()?;
    if !live.iter().any(|module| module == "livechat") {
        return None;
    }
    Ctx::system(&api.db, &api.files, tenant.as_str()).await.ok()
}

/// The language the browser asks for, of the registry's (spec 210): the
/// platform's `negotiate` over `Accept-Language` alone, as a page a browser
/// opens carries no client header.
fn language_of(headers: &HeaderMap) -> &'static str {
    xlarge_platform::i18n::negotiate_browser(headers)
        .tag
        .as_str()
}

fn escaped(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

fn word(language: &str, code: &str) -> String {
    escaped(&xlarge_module_livechat::chat::word(language, code))
}

fn html(status: StatusCode, body: String) -> Response {
    (
        status,
        [
            (header::CONTENT_TYPE, "text/html; charset=utf-8"),
            (header::CACHE_CONTROL, "no-store"),
        ],
        body,
    )
        .into_response()
}

fn page_shell(language: &str, title: &str, inside: &str) -> String {
    format!(
        "<!doctype html><html lang=\"{language}\"><head><meta charset=\"utf-8\">\
         <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\
         <meta name=\"robots\" content=\"noindex\"><title>{title}</title><style>\
         body{{font-family:system-ui,sans-serif;margin:0;padding:16px;color:#1f2937;background:#fff}}\
         main{{max-width:36rem}}label{{display:block;margin:12px 0 4px}}\
         input,textarea{{width:100%;box-sizing:border-box;font:inherit;padding:8px}}\
         .you{{background:#eff6ff;padding:8px;border-radius:6px;margin:8px 0}}\
         .them{{background:#f3f4f6;padding:8px;border-radius:6px;margin:8px 0}}\
         button{{font:inherit;padding:10px 16px;border:0;border-radius:6px;background:#1d4ed8;color:#fff}}\
         </style><script src=\"/chat/widget.js\" defer></script></head>\
         <body data-livechat><main>{inside}</main></body></html>",
        language = escaped(language),
        title = title,
        inside = inside,
    )
}

/// `GET /chat`: the open form. The words say whether somebody is on.
async fn page(
    State(api): State<Api>,
    headers: HeaderMap,
    tenant: Option<Extension<TenantId>>,
) -> Response {
    let Some(tenant) = tenant.as_ref() else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let Some(ctx) = here(&api, &tenant.0).await else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let Ok(settings) = xlarge_module_livechat::chat::settings(ctx.handle()).await else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let language = language_of(&headers);
    let said = if settings.online {
        word(language, "livechat.page.online")
    } else {
        word(language, "livechat.page.offline")
    };
    let inside = format!(
        "<h1>{title}</h1><p>{said}</p>\
         <form method=\"post\" action=\"/chat/open\" data-livechat>\
         <label>{name}<input name=\"name\" autocomplete=\"name\"></label>\
         <label>{email}<input name=\"email\" type=\"email\" autocomplete=\"email\"></label>\
         <label>{first}<textarea name=\"text\" rows=\"4\"></textarea></label>\
         <p><button type=\"submit\">{start}</button></p></form>",
        title = word(language, "livechat.page.title"),
        name = word(language, "livechat.page.name"),
        email = word(language, "livechat.page.email"),
        first = word(language, "livechat.page.first"),
        start = word(language, "livechat.page.start"),
    );
    html(
        StatusCode::OK,
        page_shell(language, &word(language, "livechat.page.title"), &inside),
    )
}

async fn widget(
    State(api): State<Api>,
    headers: HeaderMap,
    tenant: Option<Extension<TenantId>>,
) -> Response {
    let Some(tenant) = tenant.as_ref() else {
        return StatusCode::NOT_FOUND.into_response();
    };
    if here(&api, &tenant.0).await.is_none() {
        return StatusCode::NOT_FOUND.into_response();
    }
    let script = widget_script(language_of(&headers));
    (
        StatusCode::OK,
        [
            (
                header::CONTENT_TYPE,
                "application/javascript; charset=utf-8",
            ),
            (header::CACHE_CONTROL, "public, max-age=300"),
        ],
        script,
    )
        .into_response()
}

fn visitor_status(code: &str) -> (StatusCode, &'static str) {
    match code {
        "livechat.too_fast" => (StatusCode::TOO_MANY_REQUESTS, "livechat.too_fast"),
        "livechat.no_such_chat" | "livechat.not_found" => {
            (StatusCode::NOT_FOUND, "livechat.page.not_found")
        }
        "livechat.closed" => (StatusCode::BAD_REQUEST, "livechat.closed"),
        "livechat.say_something" => (StatusCode::BAD_REQUEST, "livechat.say_something"),
        "livechat.too_long" => (StatusCode::BAD_REQUEST, "livechat.too_long"),
        "livechat.bad_rating" => (StatusCode::BAD_REQUEST, "livechat.bad_rating"),
        "livechat.not_closed" => (StatusCode::BAD_REQUEST, "livechat.not_closed"),
        "livechat.bot_choice" => (StatusCode::BAD_REQUEST, "livechat.bot_choice"),
        "livechat.bot_none" => (StatusCode::BAD_REQUEST, "livechat.bot_none"),
        _ => (StatusCode::BAD_REQUEST, "livechat.not_created"),
    }
}

fn opening(fields: &HashMap<String, String>) -> xlarge_module_livechat::model::Opening {
    xlarge_module_livechat::model::Opening {
        name: fields.get("name").cloned(),
        email: fields.get("email").cloned(),
        text: fields.get("text").cloned(),
    }
}

/// `POST /chat/open`: a conversation starts, and the visitor is sent to it.
async fn open(
    State(api): State<Api>,
    headers: HeaderMap,
    tenant: Option<Extension<TenantId>>,
    Form(fields): Form<HashMap<String, String>>,
) -> Response {
    let Some(tenant) = tenant.as_ref() else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let Some(ctx) = here(&api, &tenant.0).await else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let language = language_of(&headers);
    match xlarge_module_livechat::chat::open_for(
        ctx.handle(),
        opening(&fields),
        fields.get("expertise").map(String::as_str),
        ctx.now(),
    )
    .await
    {
        Ok(opened) => {
            match xlarge_module_livechat::chat::chat_for_token(ctx.handle(), &opened.token).await {
                Ok(chat) => with_token(conversation_page(language, &chat, None), &opened.token),
                Err(_) => StatusCode::NOT_FOUND.into_response(),
            }
        }
        Err(err) => {
            tracing::warn!(code = %err.code, "a site chat was not opened");
            let (status, code) = visitor_status(&err.code);
            html(
                status,
                page_shell(
                    language,
                    &word(language, "livechat.page.title"),
                    &format!("<p>{}</p>", word(language, code)),
                ),
            )
        }
    }
}

/// The conversation page: the words, an answer form, and the transcript ask.
async fn one(
    State(api): State<Api>,
    headers: HeaderMap,
    tenant: Option<Extension<TenantId>>,
) -> Response {
    let Some(tenant) = tenant.as_ref() else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let Some(token) = visitor_token(&headers) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let Some(ctx) = here(&api, &tenant.0).await else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let language = language_of(&headers);
    match xlarge_module_livechat::chat::chat_for_token(ctx.handle(), token).await {
        Ok(chat) => conversation_page(language, &chat, None),
        Err(_) => html(
            StatusCode::NOT_FOUND,
            page_shell(
                language,
                &word(language, "livechat.page.title"),
                &format!("<p>{}</p>", word(language, "livechat.page.not_found")),
            ),
        ),
    }
}

/// The conversation, with `notice`, a word of the dictionary, said above it.
fn conversation_page(
    language: &str,
    chat: &xlarge_module_livechat::model::Chat,
    notice: Option<&str>,
) -> Response {
    let mut words = String::new();
    for message in &chat.items {
        let (class, who) = if message.from == "visitor" {
            ("you", word(language, "livechat.page.you"))
        } else {
            ("them", word(language, "livechat.page.operator"))
        };
        words.push_str(&format!(
            "<div class=\"{class}\"><strong>{who}</strong><br>{}</div>",
            escaped(&message.text)
        ));
    }
    let closed = chat.conversation.state == "closed";
    let bot = match &chat.bot {
        Some(prompt) => bot_html(language, prompt),
        None => String::new(),
    };
    let said = if let Some(notice) = notice {
        format!("<p role=\"status\">{}</p>", word(language, notice))
    } else if closed {
        format!("<p>{}</p>", word(language, "livechat.page.closed"))
    } else {
        String::new()
    };
    let form = if chat.bot.is_some() {
        String::new()
    } else {
        format!(
            "<form method=\"post\" action=\"/chat/say\" data-livechat>\
             <label>{first}<textarea name=\"text\" rows=\"3\"></textarea></label>\
             <p><button type=\"submit\">{send}</button></p></form>",
            first = word(language, "livechat.page.first"),
            send = word(language, "livechat.action.reply"),
        )
    };
    let rating = if closed {
        rating_html(language, chat)
    } else {
        String::new()
    };
    let transcript = if chat.conversation.email.is_some() && !closed {
        format!(
            "<form method=\"post\" action=\"/chat/transcript\" data-livechat>\
             <p><button type=\"submit\">{ask}</button></p></form>",
            ask = word(language, "livechat.page.ask_transcript"),
        )
    } else {
        String::new()
    };
    let inside = format!(
        "<h1>{title}</h1>{said}{bot}{words}{form}{rating}{transcript}",
        title = word(language, "livechat.page.title"),
    );
    html(
        StatusCode::OK,
        page_shell(language, &word(language, "livechat.page.title"), &inside),
    )
}

/// The bot's step. A message has one button, a choice has one per choice, and
/// an e-mail asks for the address the transcript goes to.
fn bot_html(language: &str, prompt: &xlarge_module_livechat::model::BotPrompt) -> String {
    let text = escaped(&prompt.text);
    match prompt.kind.as_str() {
        "choice" => {
            let mut buttons = String::new();
            for (index, choice) in prompt.choices.iter().enumerate() {
                buttons.push_str(&format!(
                    "<button type=\"submit\" name=\"choice\" value=\"{index}\">{}</button> ",
                    escaped(choice)
                ));
            }
            format!(
                "<form method=\"post\" action=\"/chat/bot\" data-livechat><p>{text}</p>{buttons}</form>"
            )
        }
        "email" => format!(
            "<form method=\"post\" action=\"/chat/bot\" data-livechat>\
             <label>{text} <input name=\"text\" type=\"email\" autocomplete=\"email\"></label>\
             <p><button type=\"submit\">{send}</button></p></form>",
            send = word(language, "livechat.page.bot_send"),
        ),
        _ => format!(
            "<form method=\"post\" action=\"/chat/bot\" data-livechat><p>{text}</p>\
             <input type=\"hidden\" name=\"next\" value=\"1\">\
             <p><button type=\"submit\">{next}</button></p></form>",
            next = word(language, "livechat.page.bot_continue"),
        ),
    }
}

fn rating_html(language: &str, chat: &xlarge_module_livechat::model::Chat) -> String {
    if let Some(rating) = &chat.conversation.rating {
        let mut said = format!(
            "<p>{}</p><p>{}</p>",
            word(language, "livechat.page.rated"),
            word(language, &format!("livechat.rating.{rating}")),
        );
        if let Some(note) = &chat.conversation.rating_note {
            said.push_str(&format!("<p>{}</p>", escaped(note)));
        }
        return said;
    }
    format!(
        "<form method=\"post\" action=\"/chat/rate\" data-livechat>\
         <p>{ask}</p>\
         <label><input type=\"radio\" name=\"rating\" value=\"good\" required> {good}</label> \
         <label><input type=\"radio\" name=\"rating\" value=\"fine\"> {fine}</label> \
         <label><input type=\"radio\" name=\"rating\" value=\"bad\"> {bad}</label>\
         <label>{note} <input name=\"note\"></label>\
         <p><button type=\"submit\">{send}</button></p></form>",
        ask = word(language, "livechat.page.rate"),
        good = word(language, "livechat.rating.good"),
        fine = word(language, "livechat.rating.fine"),
        bad = word(language, "livechat.rating.bad"),
        note = word(language, "livechat.page.rate_note"),
        send = word(language, "livechat.page.rate_send"),
    )
}

/// `POST /chat/say`: a visitor's message, refused by the module's rate limit
/// when there are too many in a minute.
async fn say(
    State(api): State<Api>,
    headers: HeaderMap,
    tenant: Option<Extension<TenantId>>,
    Form(fields): Form<HashMap<String, String>>,
) -> Response {
    let Some(tenant) = tenant.as_ref() else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let Some(token) = visitor_token(&headers) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let Some(ctx) = here(&api, &tenant.0).await else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let language = language_of(&headers);
    let text = fields.get("text").cloned().unwrap_or_default();
    match xlarge_module_livechat::chat::say(ctx.handle(), token, &text, ctx.now()).await {
        Ok(opened) => {
            match xlarge_module_livechat::chat::chat_for_token(ctx.handle(), &opened.token).await {
                Ok(chat) => with_token(conversation_page(language, &chat, None), &opened.token),
                Err(_) => StatusCode::NOT_FOUND.into_response(),
            }
        }
        Err(err) => {
            tracing::warn!(code = %err.code, "a visitor's chat message was not kept");
            let (status, code) = visitor_status(&err.code);
            html(
                status,
                page_shell(
                    language,
                    &word(language, "livechat.page.title"),
                    &format!("<p>{}</p>", word(language, code)),
                ),
            )
        }
    }
}

/// `POST /chat/bot`: a button or the address the bot asked for.
async fn bot(
    State(api): State<Api>,
    headers: HeaderMap,
    tenant: Option<Extension<TenantId>>,
    Form(fields): Form<HashMap<String, String>>,
) -> Response {
    let Some(tenant) = tenant.as_ref() else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let Some(token) = visitor_token(&headers) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let Some(ctx) = here(&api, &tenant.0).await else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let language = language_of(&headers);
    let answer = xlarge_module_livechat::model::BotAnswer {
        choice: fields
            .get("choice")
            .and_then(|choice| choice.trim().parse::<i64>().ok()),
        text: fields.get("text").cloned(),
    };
    match xlarge_module_livechat::chat::bot_answer(ctx.handle(), token, answer, ctx.now()).await {
        Ok(chat) => conversation_page(language, &chat, None),
        Err(err) => {
            tracing::warn!(code = %err.code, "a visitor's bot step was not kept");
            let (status, code) = visitor_status(&err.code);
            html(
                status,
                page_shell(
                    language,
                    &word(language, "livechat.page.title"),
                    &format!("<p>{}</p>", word(language, code)),
                ),
            )
        }
    }
}

/// `POST /chat/rate`: the visitor's good, fine or bad at the end.
async fn rate(
    State(api): State<Api>,
    headers: HeaderMap,
    tenant: Option<Extension<TenantId>>,
    Form(fields): Form<HashMap<String, String>>,
) -> Response {
    let Some(tenant) = tenant.as_ref() else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let Some(token) = visitor_token(&headers) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let Some(ctx) = here(&api, &tenant.0).await else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let language = language_of(&headers);
    let rating = xlarge_module_livechat::model::Rating {
        rating: fields.get("rating").cloned().unwrap_or_default(),
        note: fields.get("note").cloned(),
    };
    match xlarge_module_livechat::chat::rate(ctx.handle(), token, rating, ctx.now()).await {
        Ok(chat) => conversation_page(language, &chat, None),
        Err(err) => {
            tracing::warn!(code = %err.code, "a chat rating was not kept");
            let (status, code) = visitor_status(&err.code);
            html(
                status,
                page_shell(
                    language,
                    &word(language, "livechat.page.title"),
                    &format!("<p>{}</p>", word(language, code)),
                ),
            )
        }
    }
}

/// `POST /chat/transcript`: the words to an address its owner proved, once a
/// minute; to any other, a link to prove it first, once a day.
async fn transcript(
    State(api): State<Api>,
    headers: HeaderMap,
    tenant: Option<Extension<TenantId>>,
) -> Response {
    let Some(tenant) = tenant.as_ref() else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let Some(token) = visitor_token(&headers) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let Some(ctx) = here(&api, &tenant.0).await else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let language = language_of(&headers);
    let Ok(chat) = xlarge_module_livechat::chat::chat_for_token(ctx.handle(), token).await else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let Some(base) = crate::site::origin_of(&headers) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    match xlarge_module_livechat::chat::visitor_transcript(
        &ctx,
        &chat.conversation.id,
        ctx.now(),
        language,
        &base,
    )
    .await
    {
        Ok(true) => conversation_page(language, &chat, Some("livechat.page.transcript_sent")),
        Ok(false) => conversation_page(language, &chat, Some("livechat.page.proof_sent")),
        Err(err) => {
            tracing::warn!(code = %err.code, "a chat transcript was not queued");
            let (status, code) = if err.code == "livechat.no_address" {
                (StatusCode::BAD_REQUEST, "livechat.no_address")
            } else if err.code == "livechat.too_fast" {
                (StatusCode::TOO_MANY_REQUESTS, "livechat.too_fast")
            } else {
                (StatusCode::BAD_REQUEST, "livechat.not_sent")
            };
            html(
                status,
                page_shell(
                    language,
                    &word(language, "livechat.page.title"),
                    &format!("<p>{}</p>", word(language, code)),
                ),
            )
        }
    }
}

/// `GET /chat/transcript/confirm`: the link an address was mailed opens a
/// page with one button. Opening it sends nothing, so a mail scanner that
/// follows every link does not prove the address.
async fn confirm_page(
    State(api): State<Api>,
    headers: HeaderMap,
    tenant: Option<Extension<TenantId>>,
    Query(query): Query<HashMap<String, String>>,
) -> Response {
    let Some(tenant) = tenant.as_ref() else {
        return StatusCode::NOT_FOUND.into_response();
    };
    if here(&api, &tenant.0).await.is_none() {
        return StatusCode::NOT_FOUND.into_response();
    }
    let Some(token) = query.get("t").filter(|token| !token.trim().is_empty()) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let language = language_of(&headers);
    let title = word(language, "livechat.page.proof_title");
    html(
        StatusCode::OK,
        page_shell(
            language,
            &title,
            &format!(
                "<h1>{title}</h1><form method=\"post\" action=\"/chat/transcript/confirm\">\
                 <input type=\"hidden\" name=\"t\" value=\"{token}\">\
                 <p><button type=\"submit\">{button}</button></p></form>",
                token = escaped(token),
                button = word(language, "livechat.page.proof_button"),
            ),
        ),
    )
}

/// `POST /chat/transcript/confirm`: the address is proved, and the words go.
async fn confirm(
    State(api): State<Api>,
    headers: HeaderMap,
    tenant: Option<Extension<TenantId>>,
    Form(fields): Form<HashMap<String, String>>,
) -> Response {
    let Some(tenant) = tenant.as_ref() else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let Some(ctx) = here(&api, &tenant.0).await else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let language = language_of(&headers);
    let token = fields.get("t").map(String::as_str).unwrap_or_default();
    let (status, code) =
        match xlarge_module_livechat::chat::transcript_proved(&ctx, token, ctx.now(), language)
            .await
        {
            Ok(()) => (StatusCode::OK, "livechat.page.transcript_sent"),
            Err(err) => {
                tracing::warn!(code = %err.code, "a chat transcript link was not taken");
                match err.code.as_str() {
                    "livechat.no_such_chat" | "livechat.not_found" => {
                        (StatusCode::NOT_FOUND, "livechat.page.not_found")
                    }
                    "livechat.too_fast" => (StatusCode::TOO_MANY_REQUESTS, "livechat.too_fast"),
                    _ => (StatusCode::BAD_REQUEST, "livechat.not_sent"),
                }
            }
        };
    html(
        status,
        page_shell(
            language,
            &word(language, "livechat.page.title"),
            &format!("<p>{}</p>", word(language, code)),
        ),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What this page answered for each `Accept-Language` before the
    /// platform's `negotiate` (spec 210 step 1); the move keeps every answer.
    #[test]
    fn the_chat_s_language_answers_what_it_answered_before() {
        let cases: [(Option<&str>, &str); 14] = [
            (None, "en"),
            (Some(""), "en"),
            (Some("tr"), "tr"),
            (Some("TR"), "tr"),
            (Some(" de "), "de"),
            (Some("tr-TR,tr;q=0.9,en-US;q=0.8,en;q=0.7"), "tr"),
            (Some("de-DE,de;q=0.9,en;q=0.8"), "de"),
            (Some("de-CH"), "de"),
            (Some("en-GB,en;q=0.9"), "en"),
            (Some("fr-FR,fr;q=0.9,de;q=0.8"), "de"),
            (Some("fr"), "en"),
            (Some("pt-BR,pt;q=0.9"), "en"),
            (Some("*"), "en"),
            (Some("zz, tr"), "tr"),
        ];
        for (asked, answered) in cases {
            let mut headers = HeaderMap::new();
            if let Some(asked) = asked {
                headers.insert(
                    axum::http::header::ACCEPT_LANGUAGE,
                    asked.parse().expect("a header value"),
                );
            }
            assert_eq!(language_of(&headers), answered, "{asked:?}");
        }
    }

    /// The widget is a script with no host but this one, and a button to the
    /// site's own chat page.
    #[test]
    fn the_widget_is_a_small_script_of_this_host() {
        let script = widget_script("en");
        assert!(script.contains("'/chat'"), "{script}");
        assert!(script.contains("\"Chat\""), "{script}");
        assert!(script.contains("X-Livechat-Token"), "{script}");
        assert!(script.contains("sessionStorage"), "{script}");
        assert!(!script.contains("http://"), "{script}");
        assert!(!script.contains("https://"), "{script}");
        let turkish = xlarge_module_livechat::chat::widget_script("tr");
        assert!(turkish.contains("\"Sohbet\""), "{turkish}");
    }

    #[test]
    fn a_page_says_the_language_of_its_words() {
        let page = page_shell("tr", "Sohbet", "<p>merhaba</p>");
        assert!(page.contains("<html lang=\"tr\">"), "{page}");
    }
}
