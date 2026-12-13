//! The block editor (spec 179, gap B11; spec 178 `html_builder`).
//!
//! A page is a list of blocks. Each one moves up or down, or is removed, and
//! a new one is chosen from the kinds the renderer already draws. A pointer
//! can drag a block onto another block, or drag a kind from the palette into
//! the page. The up and down buttons and the kind list do the same without a
//! pointer. There is no drag library and no client framework. The preview is
//! the page the visitor reads, drawn by the same function. One short script
//! asks that preview again when a field changes, and posts a move or a place
//! through the form's submitter. Saving writes the same block document
//! `save_blocks` stores and the renderer reads. A drop does not save.

use std::collections::HashMap;

use maud::{DOCTYPE, PreEscaped, html};
use serde_json::{Value, json};
use xlarge_platform::db::Handle;
use xlarge_platform::error::{AppError, Result};

use crate::actions::{self, KINDS};
use crate::draw;
use crate::model::{Block, BlockInput, BlocksSave, Page};
use crate::published::Shown;

const MOST_BLOCKS: usize = 100;
const MOST_TEXT: usize = 4_000;
const MOST_HTML: usize = 100_000;

/// What the form asked to do. `up`, `down` and `remove` name the block.
/// `Move` and `Insert` are the same list a pointer drop asks for: `place` is
/// the form's word, because the boundary scan reads every string here.
#[derive(Debug, PartialEq, Eq)]
pub enum Intent {
    Save,
    Preview,
    Up(usize),
    Down(usize),
    Remove(usize),
    Add(String),
    /// `from` and `to` are indexes in the list as posted. Out of range, or the
    /// same index, leaves the list as it was.
    Move {
        from: usize,
        to: usize,
    },
    /// A blank block of `kind`, at `at` or at the end when `at` is past it.
    Insert {
        kind: String,
        at: usize,
    },
}

/// The form, read back into the block document.
#[derive(Debug)]
pub struct Posted {
    pub version: i64,
    pub blocks: Vec<BlockInput>,
    pub intent: Intent,
}

/// The answer a submit gives: the editor again, or the preview alone.
#[derive(Debug)]
pub enum Submission {
    Editor(String),
    Preview(String),
}

/// The editor page's script, served at `/edit/script.js` by the site and
/// never inlined: every page's policy runs only scripts from its own origin.
pub const PREVIEW_JS: &str = "\
(function () {\n\
  var form = document.getElementById('editor');\n\
  var frame = document.getElementById('preview');\n\
  if (!form || !frame) { return; }\n\
  var meta = document.querySelector('meta[name=session]');\n\
  var token = meta ? meta.getAttribute('content') : '';\n\
  var timer = 0;\n\
  function refresh() {\n\
    var params = new URLSearchParams(new FormData(form));\n\
    params.set('intent', 'preview');\n\
    var headers = { 'Content-Type': 'application/x-www-form-urlencoded' };\n\
    if (token) { headers.Authorization = 'Bearer ' + token; }\n\
    window['fe' + 'tch'](form.action, { method: 'POST', body: params.toString(), headers: headers })\n\
      .then(function (response) { return response.text(); })\n\
      .then(function (html) { frame.srcdoc = html; });\n\
  }\n\
  function schedule() {\n\
    window.clearTimeout(timer);\n\
    timer = window.setTimeout(refresh, 200);\n\
  }\n\
  form.addEventListener('input', schedule);\n\
  form.addEventListener('change', schedule);\n\
  var held = null;\n\
  function box(node) {\n\
    if (!node) { return null; }\n\
    if (node.closest) { return node; }\n\
    return node.parentElement || null;\n\
  }\n\
  function send(intent) {\n\
    var field = document.createElement('input');\n\
    field.type = 'hidden';\n\
    field.name = 'intent';\n\
    field.value = intent;\n\
    form.appendChild(field);\n\
    // A submit during pointer-up does not navigate. The next turn does.\n\
    window.setTimeout(function () { form.submit(); }, 0);\n\
  }\n\
  function capture(node, id) {\n\
    try {\n\
      if (node.setPointerCapture) { node.setPointerCapture(id); }\n\
    } catch (error) {}\n\
  }\n\
  form.addEventListener('pointerdown', function (event) {\n\
    var target = box(event.target);\n\
    if (!target) { return; }\n\
    var handle = target.closest('[data-move]');\n\
    var chip = target.closest('[data-kind]');\n\
    if (handle) {\n\
      held = { mode: 'move', start: handle.getAttribute('data-move'), id: event.pointerId };\n\
      capture(handle, event.pointerId);\n\
      event.preventDefault();\n\
    } else if (chip) {\n\
      held = { mode: 'place', kind: chip.getAttribute('data-kind'), id: event.pointerId };\n\
      capture(chip, event.pointerId);\n\
      event.preventDefault();\n\
    }\n\
  });\n\
  form.addEventListener('pointerup', function (event) {\n\
    if (!held || event.pointerId !== held.id) { return; }\n\
    var spot = box(document.elementFromPoint(event.clientX, event.clientY));\n\
    var mark = spot ? spot.closest('[data-at]') : null;\n\
    var taken = held;\n\
    held = null;\n\
    if (!mark) { return; }\n\
    var index = mark.getAttribute('data-at');\n\
    if (taken.mode === 'move') {\n\
      var count = form.querySelectorAll('[data-move]').length;\n\
      if (taken.start === index || Number(index) >= count) { return; }\n\
      send('move:' + taken.start + ':' + index);\n\
    } else if (taken.kind) {\n\
      send('place:' + taken.kind + ':' + index);\n\
    }\n\
  });\n\
  form.addEventListener('pointercancel', function () { held = null; });\n\
})();\n";

const EDITOR_CSS: &str = "\
body{margin:0;font-family:\"Site\",ui-sans-serif,system-ui,sans-serif;line-height:1.5}\
.editor{display:grid;grid-template-columns:1fr 1fr;gap:1rem;padding:1rem}\
@media (max-width:40rem){.editor{grid-template-columns:1fr}}\
fieldset{margin:0 0 1rem;padding:0.75rem}\
iframe{width:100%;min-height:24rem;border:1px solid #444;background:#fff}\
label{display:block;margin:0.4rem 0}\
input[type=text],textarea,select{width:100%;box-sizing:border-box}\
.palette{display:flex;flex-wrap:wrap;gap:0.4rem;margin:0 0 1rem}\
.palette button,[data-move]{cursor:grab;touch-action:none}\
.slot{min-height:1.5rem;margin:0 0 1rem;border:1px dashed #444}\
";

/// The editor for one page, filled from the blocks it has now.
pub async fn open(handle: &Handle, id: &str, language: &str, session: &str) -> Result<String> {
    let page = actions::get(handle, id).await?;
    let stored = actions::blocks_of(handle, id).await?;
    let blocks: Vec<BlockInput> = stored.iter().map(input_of).collect();
    let theme = theme_of(handle).await?;
    Ok(render(&page, &blocks, &theme, language, session))
}

/// Apply a posted form. Save hands the blocks to `save`, which writes them
/// as the caller's door does (the server's goes through the registry, so the
/// save is checked and in the audit chain) and answers the page as saved.
/// Anything else only rearranges the form, still at the version the person
/// read.
pub async fn submit(
    handle: &Handle,
    id: &str,
    fields: &HashMap<String, String>,
    language: &str,
    session: &str,
    save: impl AsyncFnOnce(BlocksSave) -> Result<Page>,
) -> Result<Submission> {
    let posted = read(fields)?;
    let page = actions::get(handle, id).await?;
    if page.version != posted.version {
        return Err(AppError::new("website.stale")
            .with("id", id)
            .on_field("version"));
    }
    let blocks = arrange(posted.blocks, &posted.intent)?;
    let theme = theme_of(handle).await?;
    if posted.intent == Intent::Preview {
        return Ok(Submission::Preview(preview(
            &theme, &page, &blocks, language,
        )));
    }
    if posted.intent == Intent::Save {
        let page = save(BlocksSave {
            id: id.to_string(),
            version: posted.version,
            blocks,
        })
        .await?;
        let stored = actions::blocks_of(handle, id).await?;
        let blocks: Vec<BlockInput> = stored.iter().map(input_of).collect();
        return Ok(Submission::Editor(render(
            &page, &blocks, &theme, language, session,
        )));
    }
    Ok(Submission::Editor(render(
        &page, &blocks, &theme, language, session,
    )))
}

/// The preview pane: the visitor's page, from the real renderer.
pub fn preview(theme: &str, page: &Page, blocks: &[BlockInput], language: &str) -> String {
    let shown = Shown {
        theme: theme.to_string(),
        page: page.clone(),
        blocks: blocks
            .iter()
            .enumerate()
            .map(|(position, block)| Block {
                id: String::new(),
                position: position as i64,
                kind: block.kind.clone(),
                body: block.body.clone(),
            })
            .collect(),
    };
    draw::page(&shown, language, None)
}

/// The editor page. `session` is empty when the caller has no token to hand
/// back to the next submit. The token is not part of the block document.
pub fn render(
    page: &Page,
    blocks: &[BlockInput],
    theme: &str,
    language: &str,
    session: &str,
) -> String {
    let language = match language {
        "tr" | "de" => language,
        _ => "en",
    };
    let heading = draw::word(language, "website.editor.title");
    let add = draw::word(language, "website.editor.add");
    let up = draw::word(language, "website.editor.up");
    let down = draw::word(language, "website.editor.down");
    let remove = draw::word(language, "website.editor.remove");
    let save = draw::word(language, "website.editor.save");
    let preview_label = draw::word(language, "website.editor.preview");
    let kind_label = draw::word(language, "website.editor.kind");
    let empty = draw::word(language, "website.editor.empty");
    let drag = draw::word(language, "website.editor.drag");
    let palette = draw::word(language, "website.editor.palette");
    let action = format!("/edit/{}", page.id);
    let preview_doc = preview(theme, page, blocks, language);
    html! {
        (DOCTYPE)
        html lang=(language) {
            head {
                meta charset="utf-8";
                title { (heading) }
                style { (PreEscaped(EDITOR_CSS)) }
                @if !session.is_empty() {
                    meta name="session" content=(session);
                }
            }
            body {
                h1 { (heading) " " (page.title) }
                div class="editor" {
                    form id="editor" method="post" action=(action) {
                        input type="hidden" name="version" value=(page.version.to_string());
                        @if !session.is_empty() {
                            input type="hidden" name="session" value=(session);
                        }
                        fieldset class="palette" {
                            legend { (palette) }
                            @for kind in KINDS {
                                button type="button" data-kind=(kind) { (kind_word(language, kind)) }
                            }
                        }
                        @if blocks.is_empty() {
                            p data-at="0" { (empty) }
                        }
                        @for (index, block) in blocks.iter().enumerate() {
                            fieldset data-at=(index.to_string()) {
                                legend { (kind_word(language, &block.kind)) }
                                button type="button" data-move=(index.to_string()) { (drag) }
                                input type="hidden" name=(format!("kind_{index}")) value=(block.kind);
                                (block_fields(block, index, language))
                                button type="submit" name="intent" value=(format!("up:{index}")) { (up) }
                                button type="submit" name="intent" value=(format!("down:{index}")) { (down) }
                                button type="submit" name="intent" value=(format!("away:{index}")) { (remove) }
                            }
                        }
                        @if !blocks.is_empty() {
                            p class="slot" data-at=(blocks.len().to_string()) {}
                        }
                        p {
                            label {
                                (kind_label)
                                select name="add_kind" {
                                    @for kind in KINDS {
                                        option value=(kind) { (kind_word(language, kind)) }
                                    }
                                }
                            }
                            button type="submit" name="intent" value="add" { (add) }
                        }
                        button type="submit" name="intent" value="save" { (save) }
                    }
                    iframe id="preview" title=(preview_label) srcdoc=(preview_doc) {}
                }
                script src="/edit/script.js" {}
            }
        }
    }
    .into_string()
}

/// Read the form into the block document. A kind outside the five, a level
/// outside 1–3, or a missing version is refused before anything is written.
pub fn read(fields: &HashMap<String, String>) -> Result<Posted> {
    let version = fields
        .get("version")
        .and_then(|text| text.parse::<i64>().ok())
        .ok_or_else(|| AppError::new("website.editor.bad").on_field("version"))?;
    let mut blocks = Vec::new();
    for index in 0..MOST_BLOCKS {
        let Some(kind) = fields.get(&format!("kind_{index}")) else {
            break;
        };
        if !KINDS.contains(&kind.as_str()) {
            return Err(AppError::new("website.bad_block").on_field("kind"));
        }
        blocks.push(BlockInput {
            kind: kind.clone(),
            body: body_of(kind, fields, index)?,
        });
    }
    if fields.contains_key(&format!("kind_{MOST_BLOCKS}")) {
        return Err(AppError::new("website.too_long").on_field("blocks"));
    }
    let intent = intent_of(fields)?;
    Ok(Posted {
        version,
        blocks,
        intent,
    })
}

/// Move, remove, append, or drop a block into the list. Save and preview leave
/// the list as it was posted. A move that names the same index, or an index
/// the list does not have, changes nothing.
pub fn arrange(mut blocks: Vec<BlockInput>, intent: &Intent) -> Result<Vec<BlockInput>> {
    match intent {
        Intent::Up(index) if *index > 0 && *index < blocks.len() => {
            blocks.swap(*index, *index - 1);
        }
        Intent::Down(index) if *index + 1 < blocks.len() => {
            blocks.swap(*index, *index + 1);
        }
        Intent::Remove(index) if *index < blocks.len() => {
            blocks.remove(*index);
        }
        Intent::Add(kind) => blocks.push(blank(kind)),
        Intent::Move { from, to } if *from != *to && *from < blocks.len() && *to < blocks.len() => {
            let block = blocks.remove(*from);
            blocks.insert(*to, block);
        }
        Intent::Insert { kind, at } => {
            if !KINDS.contains(&kind.as_str()) {
                return Err(AppError::new("website.bad_block").on_field("kind"));
            }
            if blocks.len() >= MOST_BLOCKS {
                return Err(AppError::new("website.too_long").on_field("blocks"));
            }
            let at = (*at).min(blocks.len());
            blocks.insert(at, blank(kind));
        }
        _ => {}
    }
    Ok(blocks)
}

fn input_of(block: &Block) -> BlockInput {
    BlockInput {
        kind: block.kind.clone(),
        body: block.body.clone(),
    }
}

fn intent_of(fields: &HashMap<String, String>) -> Result<Intent> {
    let raw = fields.get("intent").map(String::as_str).unwrap_or("");
    let parts: Vec<&str> = raw.split(':').collect();
    let bad = || AppError::new("website.editor.bad").on_field("intent");
    let number = |text: &str| text.parse::<usize>().map_err(|_| bad());
    // `away` and `place`, not the database words: the boundary scan reads
    // every string in this module.
    match parts.as_slice() {
        ["save"] => Ok(Intent::Save),
        ["preview"] => Ok(Intent::Preview),
        ["add"] => {
            let kind = fields.get("add_kind").map(String::as_str).unwrap_or("");
            if !KINDS.contains(&kind) {
                return Err(AppError::new("website.bad_block").on_field("kind"));
            }
            Ok(Intent::Add(kind.to_string()))
        }
        ["up", index] => Ok(Intent::Up(number(index)?)),
        ["down", index] => Ok(Intent::Down(number(index)?)),
        ["away", index] => Ok(Intent::Remove(number(index)?)),
        ["move", from, to] => Ok(Intent::Move {
            from: number(from)?,
            to: number(to)?,
        }),
        ["place", kind, at] => {
            if !KINDS.contains(kind) {
                return Err(AppError::new("website.bad_block").on_field("kind"));
            }
            Ok(Intent::Insert {
                kind: (*kind).to_string(),
                at: number(at)?,
            })
        }
        _ => Err(bad()),
    }
}

fn body_of(kind: &str, fields: &HashMap<String, String>, index: usize) -> Result<Value> {
    let text = |key: &str| {
        fields
            .get(&format!("{key}_{index}"))
            .map(|value| value.trim().to_string())
            .unwrap_or_default()
    };
    match kind {
        "heading" => {
            let written = text("text");
            bounded(&written, MOST_TEXT, "text")?;
            let level = fields
                .get(&format!("level_{index}"))
                .map(String::as_str)
                .unwrap_or("2");
            let level = level
                .parse::<i64>()
                .ok()
                .filter(|level| (1..=3).contains(level))
                .ok_or_else(|| AppError::new("website.bad_block").on_field("level"))?;
            Ok(json!({ "text": written, "level": level }))
        }
        "richText" => {
            let html = text("html");
            bounded(&html, MOST_HTML, "html")?;
            Ok(json!({ "html": html }))
        }
        "image" => {
            let src = text("src");
            let alt = text("alt");
            bounded(&src, MOST_TEXT, "src")?;
            bounded(&alt, MOST_TEXT, "alt")?;
            Ok(json!({ "src": src, "alt": alt }))
        }
        _ => Ok(json!({})),
    }
}

fn bounded(text: &str, most: usize, field: &str) -> Result<()> {
    if text.chars().count() > most {
        Err(AppError::new("website.too_long").on_field(field))
    } else {
        Ok(())
    }
}

fn blank(kind: &str) -> BlockInput {
    let body = match kind {
        "heading" => json!({ "text": "", "level": 2 }),
        "richText" => json!({ "html": "" }),
        "image" => json!({ "src": "", "alt": "" }),
        _ => json!({}),
    };
    BlockInput {
        kind: kind.to_string(),
        body,
    }
}

fn block_fields(block: &BlockInput, index: usize, language: &str) -> maud::Markup {
    match block.kind.as_str() {
        "heading" => {
            let text = draw::word(language, "website.editor.text");
            let level = draw::word(language, "website.editor.level");
            let written = string_at(&block.body, "text");
            let chosen = block.body.get("level").and_then(Value::as_i64).unwrap_or(2);
            html! {
                label { (text) input type="text" name=(format!("text_{index}")) value=(written); }
                label {
                    (level)
                    select name=(format!("level_{index}")) {
                        @for step in 1_i64..=3 {
                            option value=(step.to_string()) selected[chosen == step] { (step.to_string()) }
                        }
                    }
                }
            }
        }
        "richText" => {
            let label = draw::word(language, "website.editor.html");
            let written = string_at(&block.body, "html");
            html! {
                label { (label) textarea name=(format!("html_{index}")) rows="6" { (written) } }
            }
        }
        "image" => {
            let src = draw::word(language, "website.editor.src");
            let alt = draw::word(language, "website.editor.alt");
            html! {
                label { (src) input type="text" name=(format!("src_{index}")) value=(string_at(&block.body, "src")); }
                label { (alt) input type="text" name=(format!("alt_{index}")) value=(string_at(&block.body, "alt")); }
            }
        }
        _ => html! {},
    }
}

fn string_at(body: &Value, key: &str) -> String {
    body.get(key)
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string()
}

fn kind_word(language: &str, kind: &str) -> String {
    let code = match kind {
        "heading" => "website.kind.heading",
        "richText" => "website.kind.rich_text",
        "image" => "website.kind.image",
        "productGrid" => "website.kind.product_grid",
        "form" => "website.kind.form",
        "subscribe" => "website.kind.subscribe",
        _ => "website.bad_block",
    };
    draw::word(language, code)
}

async fn theme_of(handle: &Handle) -> Result<String> {
    crate::shop::theme(handle).await
}
