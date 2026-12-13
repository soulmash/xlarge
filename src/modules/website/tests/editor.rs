//! The block editor (spec 179, gap B11). A form rearranges the blocks, and
//! saving writes the document the visitor's page is drawn from.

use std::collections::HashMap;

use serde_json::json;
use xlarge_module_website::actions;
use xlarge_module_website::draw;
use xlarge_module_website::editor::{self, Intent, Submission};
use xlarge_module_website::model::{Block, BlockInput, BlocksSave, NewPage, Page};
use xlarge_module_website::published::Shown;
use xlarge_platform::db::{Db, Handle, TenantId};
use xlarge_platform::error::Result;

async fn ready() -> Result<(Db, Handle)> {
    let db = Db::in_memory().await?;
    xlarge_platform::tenant::migrate(&db).await?;
    let tenant = TenantId::parse("acme")?;
    let handle = db.tenant(&tenant).await?;
    xlarge_platform::identity::migrate(&handle).await?;
    xlarge_module_website::migrate(&handle).await?;
    Ok((db, handle))
}

/// The module's own save, as a door with no chain of its own would write it.
fn saved(handle: &Handle) -> impl AsyncFnOnce(BlocksSave) -> Result<Page> {
    async move |save| actions::save_blocks(handle, save).await
}

fn about() -> Page {
    Page {
        id: "page1".into(),
        slug: "about".into(),
        title: "About".into(),
        description: None,
        canonical: None,
        hreflang: None,
        published: false,
        noindex: false,
        archived: false,
        version: 1,
    }
}

fn heading(text: &str) -> BlockInput {
    BlockInput {
        kind: "heading".into(),
        body: json!({ "text": text, "level": 1 }),
    }
}

fn image() -> BlockInput {
    BlockInput {
        kind: "image".into(),
        body: json!({ "src": "/flask.png", "alt": "Flask" }),
    }
}

fn shown(page: &Page, blocks: &[BlockInput]) -> Shown {
    Shown {
        theme: "default".into(),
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
    }
}

#[test]
fn the_editor_is_a_form_and_the_preview_is_the_page() {
    let page = about();
    let blocks = vec![heading("Welcome"), image()];
    let html = editor::render(&page, &blocks, "default", "en", "");
    assert!(html.contains("Edit the page"), "{html}");
    assert!(html.contains("Add a block"), "{html}");
    assert!(html.contains(">Up<"), "{html}");
    assert!(html.contains(">Down<"), "{html}");
    assert!(html.contains(">Remove<"), "{html}");
    assert!(html.contains(">Save<"), "{html}");
    assert!(html.contains("value=\"heading\""), "{html}");
    assert!(html.contains("value=\"richText\""), "{html}");
    assert!(html.contains("value=\"image\""), "{html}");
    assert!(html.contains("value=\"productGrid\""), "{html}");
    assert!(html.contains("value=\"form\""), "{html}");
    assert!(html.contains("value=\"Welcome\""), "{html}");
    // The script is a file of its own, never inline.
    assert!(html.contains("<script src=\"/edit/script.js\">"), "{html}");
    let script = editor::PREVIEW_JS;
    assert!(script.contains("FormData"), "{script}");
    assert!(script.contains("window['fe' + 'tch']"), "{script}");
    assert!(script.contains("pointerdown"), "{script}");
    assert!(script.contains("pointerup"), "{script}");
    assert!(script.contains("form.submit()"), "{script}");
    // An iframe is raw text until its end tag. Without one, the drag script
    // is swallowed and never runs.
    let iframe_end = html.find("</iframe>").expect("closed iframe");
    let script_at = html.find("<script").expect("script");
    assert!(iframe_end < script_at, "{html}");
    assert!(html.contains("data-move=\"0\""), "{html}");
    assert!(html.contains("data-kind=\"heading\""), "{html}");
    assert!(html.contains("data-at=\"0\""), "{html}");
    assert!(html.contains(">Drag<"), "{html}");
    assert!(html.contains("Palette"), "{html}");
    assert!(html.contains("type=\"button\""), "{html}");
    assert_eq!(html.matches("<script").count(), 1, "{html}");
    assert!(!html.contains("name=\"session\""), "{html}");
    let lower = html.to_ascii_lowercase();
    for banned in [
        "sortable",
        "draggable",
        "dragula",
        "react",
        "vue",
        "solid-js",
        "solidjs",
    ] {
        assert!(!lower.contains(banned), "{banned} is in the editor");
    }

    let preview = editor::preview("default", &page, &blocks, "en");
    assert!(!preview.contains("<script"), "{preview}");
    assert!(preview.contains("Welcome"), "{preview}");
    assert!(preview.contains("/flask.png"), "{preview}");
    assert_eq!(preview, draw::page(&shown(&page, &blocks), "en", None));

    for language in ["en", "tr", "de"] {
        let sentence = draw::word(language, "website.editor.bad");
        assert_ne!(sentence, "website.editor.bad", "{language}");
        assert_ne!(
            draw::word(language, "website.editor.add"),
            "website.editor.add",
            "{language}"
        );
        assert_ne!(
            draw::word(language, "website.editor.drag"),
            "website.editor.drag",
            "{language}"
        );
        assert_ne!(
            draw::word(language, "website.editor.palette"),
            "website.editor.palette",
            "{language}"
        );
    }
}

#[test]
fn arranging_moves_removes_and_appends_without_a_library() {
    let blocks = vec![heading("Welcome"), image()];
    let stayed = arranged(blocks.clone(), &Intent::Up(0));
    assert_eq!(stayed[0].kind, "heading");
    let raised = arranged(blocks.clone(), &Intent::Up(1));
    assert_eq!(raised[0].kind, "image");
    assert_eq!(raised[1].kind, "heading");
    let lowered = arranged(blocks.clone(), &Intent::Down(0));
    assert_eq!(lowered[0].kind, "image");
    let last = arranged(blocks.clone(), &Intent::Down(1));
    assert_eq!(last[1].kind, "image");
    let removed = arranged(blocks.clone(), &Intent::Remove(0));
    assert_eq!(removed.len(), 1);
    assert_eq!(removed[0].kind, "image");
    let added = arranged(blocks.clone(), &Intent::Add("form".into()));
    assert_eq!(added.len(), 3);
    assert_eq!(added[2].kind, "form");
    assert_eq!(added[2].body, json!({}));
    assert_eq!(arranged(blocks.clone(), &Intent::Save).len(), 2);
    assert_eq!(
        arranged(blocks, &Intent::Preview).len(),
        2,
        "a preview does not rearrange"
    );
}

fn arranged(blocks: Vec<BlockInput>, intent: &Intent) -> Vec<BlockInput> {
    editor::arrange(blocks, intent).expect("the list")
}

#[test]
fn a_drop_is_the_same_list_the_buttons_write() {
    let blocks = vec![heading("Welcome"), image()];
    let dropped = arranged(blocks.clone(), &Intent::Move { from: 0, to: 1 });
    let lowered = arranged(blocks.clone(), &Intent::Down(0));
    assert_eq!(dropped[0].kind, lowered[0].kind);
    assert_eq!(dropped[1].kind, lowered[1].kind);
    assert_eq!(dropped[1].body["text"], json!("Welcome"));
    assert_eq!(dropped[0].body["src"], json!("/flask.png"));

    let same = arranged(blocks.clone(), &Intent::Move { from: 1, to: 1 });
    assert_eq!(same[0].kind, "heading");
    let missed = arranged(blocks.clone(), &Intent::Move { from: 0, to: 4 });
    assert_eq!(missed[0].kind, "heading");
    assert_eq!(missed[1].kind, "image");

    let placed = arranged(
        blocks.clone(),
        &Intent::Insert {
            kind: "form".into(),
            at: 0,
        },
    );
    assert_eq!(placed[0].kind, "form");
    assert_eq!(placed[0].body, json!({}));
    assert_eq!(placed[1].body["text"], json!("Welcome"));
    let appended = arranged(
        blocks.clone(),
        &Intent::Insert {
            kind: "form".into(),
            at: 9,
        },
    );
    let added = arranged(blocks, &Intent::Add("form".into()));
    assert_eq!(appended[2].kind, added[2].kind);
    assert_eq!(appended[2].body, added[2].body);

    let many = vec![heading("x"); 100];
    let err = editor::arrange(
        many,
        &Intent::Insert {
            kind: "form".into(),
            at: 0,
        },
    )
    .expect_err("one past the cap");
    assert_eq!(err.code, "website.too_long");
    assert_eq!(err.field.as_deref(), Some("blocks"));

    let err = editor::arrange(
        vec![heading("x")],
        &Intent::Insert {
            kind: "carousel".into(),
            at: 0,
        },
    )
    .expect_err("an unknown kind");
    assert_eq!(err.code, "website.bad_block");
    assert_eq!(err.field.as_deref(), Some("kind"));
}

#[test]
fn a_posted_form_is_the_block_document_and_a_bad_one_is_refused() {
    let mut fields = HashMap::new();
    fields.insert("version".into(), "2".into());
    fields.insert("intent".into(), "save".into());
    fields.insert("kind_0".into(), "heading".into());
    fields.insert("text_0".into(), " Welcome ".into());
    fields.insert("level_0".into(), "1".into());
    fields.insert("kind_1".into(), "richText".into());
    fields.insert("html_1".into(), "<p>Hello</p>".into());
    fields.insert("kind_2".into(), "productGrid".into());
    fields.insert("session".into(), "secret-token".into());
    let posted = editor::read(&fields).expect("the form");
    assert_eq!(posted.version, 2);
    assert_eq!(posted.intent, Intent::Save);
    assert_eq!(posted.blocks.len(), 3);
    assert_eq!(posted.blocks[0].body["text"], json!("Welcome"));
    assert_eq!(posted.blocks[1].body["html"], json!("<p>Hello</p>"));
    assert_eq!(posted.blocks[2].body, json!({}));
    assert!(
        !posted
            .blocks
            .iter()
            .any(|block| block.body.to_string().contains("secret-token")),
        "the session is not a block field"
    );

    fields.insert("level_0".into(), "9".into());
    let err = editor::read(&fields).expect_err("a level outside 1 to 3");
    assert_eq!(err.code, "website.bad_block");
    assert_eq!(err.field.as_deref(), Some("level"));

    fields.insert("level_0".into(), "1".into());
    fields.insert("kind_0".into(), "carousel".into());
    let err = editor::read(&fields).expect_err("an unknown kind");
    assert_eq!(err.code, "website.bad_block");

    fields.insert("kind_0".into(), "heading".into());
    fields.remove("version");
    let err = editor::read(&fields).expect_err("no version");
    assert_eq!(err.code, "website.editor.bad");

    fields.insert("version".into(), "1".into());
    fields.insert("intent".into(), "sideways".into());
    let err = editor::read(&fields).expect_err("an unknown intent");
    assert_eq!(err.code, "website.editor.bad");

    fields.insert("intent".into(), "add".into());
    fields.remove("add_kind");
    let err = editor::read(&fields).expect_err("an add with no kind");
    assert_eq!(err.code, "website.bad_block");

    fields.insert("intent".into(), "move:1:0".into());
    let posted = editor::read(&fields).expect("a move");
    assert_eq!(posted.intent, Intent::Move { from: 1, to: 0 });

    fields.insert("intent".into(), "place:image:2".into());
    let posted = editor::read(&fields).expect("a place");
    assert_eq!(
        posted.intent,
        Intent::Insert {
            kind: "image".into(),
            at: 2,
        }
    );

    fields.insert("intent".into(), "place:carousel:0".into());
    let err = editor::read(&fields).expect_err("a place of an unknown kind");
    assert_eq!(err.code, "website.bad_block");

    fields.insert("intent".into(), "move:1".into());
    let err = editor::read(&fields).expect_err("a move with one index");
    assert_eq!(err.code, "website.editor.bad");

    fields.insert("kind_100".into(), "form".into());
    fields.insert("intent".into(), "save".into());
    let err = editor::read(&fields).expect_err("one block past the cap");
    assert_eq!(err.code, "website.too_long");
}

#[tokio::test]
async fn saving_writes_the_document_the_renderer_reads() -> Result<()> {
    let (_db, handle) = ready().await?;
    let page = actions::create(
        &handle,
        NewPage {
            slug: "about".into(),
            title: "About".into(),
        },
    )
    .await?;
    let opened = editor::open(&handle, &page.id, "tr", "").await?;
    assert!(opened.contains("Blok ekle"), "{opened}");
    assert!(opened.contains("Palet"), "{opened}");
    assert_eq!(opened.matches("<script").count(), 1);

    let mut fields = HashMap::new();
    fields.insert("version".into(), page.version.to_string());
    fields.insert("intent".into(), "add".into());
    fields.insert("add_kind".into(), "heading".into());
    let Submission::Editor(with_heading) =
        editor::submit(&handle, &page.id, &fields, "en", "", saved(&handle)).await?
    else {
        panic!("adding a block does not preview");
    };
    assert!(with_heading.contains("name=\"text_0\""), "{with_heading}");
    assert!(
        actions::blocks_of(&handle, &page.id).await?.is_empty(),
        "moving the form does not write"
    );

    fields.insert("intent".into(), "add".into());
    fields.insert("add_kind".into(), "image".into());
    fields.insert("kind_0".into(), "heading".into());
    fields.insert("text_0".into(), "Welcome".into());
    fields.insert("level_0".into(), "1".into());
    editor::submit(&handle, &page.id, &fields, "en", "", saved(&handle)).await?;

    fields.insert("intent".into(), "up:1".into());
    fields.insert("kind_1".into(), "image".into());
    fields.insert("src_1".into(), "/flask.png".into());
    fields.insert("alt_1".into(), "Flask".into());
    let Submission::Editor(raised) =
        editor::submit(&handle, &page.id, &fields, "en", "", saved(&handle)).await?
    else {
        panic!("moving up stays on the editor");
    };
    assert!(raised.contains("name=\"src_0\""), "{raised}");

    fields.insert("intent".into(), "save".into());
    fields.insert("session".into(), "secret-token".into());
    fields.remove("kind_0");
    fields.remove("text_0");
    fields.remove("level_0");
    fields.remove("kind_1");
    fields.remove("src_1");
    fields.remove("alt_1");
    fields.insert("kind_0".into(), "image".into());
    fields.insert("src_0".into(), "/flask.png".into());
    fields.insert("alt_0".into(), "Flask".into());
    fields.insert("kind_1".into(), "heading".into());
    fields.insert("text_1".into(), "Welcome".into());
    fields.insert("level_1".into(), "1".into());
    fields.insert("kind_2".into(), "richText".into());
    fields.insert(
        "html_2".into(),
        "<script>alert(1)</script><p>Hello</p>".into(),
    );
    let Submission::Editor(saved_html) = editor::submit(
        &handle,
        &page.id,
        &fields,
        "en",
        "secret-token",
        saved(&handle),
    )
    .await?
    else {
        panic!("saving returns the editor");
    };
    assert!(saved_html.contains("value=\"Welcome\""), "{saved_html}");
    assert!(saved_html.contains("name=\"session\""), "{saved_html}");

    let stored = actions::blocks_of(&handle, &page.id).await?;
    assert_eq!(stored.len(), 3);
    assert_eq!(stored[0].kind, "image");
    assert_eq!(stored[0].body["src"], json!("/flask.png"));
    assert_eq!(stored[1].kind, "heading");
    assert_eq!(stored[1].body["text"], json!("Welcome"));
    assert_eq!(stored[2].kind, "richText");
    let html = stored[2].body["html"].as_str().unwrap_or("");
    assert!(!html.contains("<script"), "{html}");
    assert!(!html.contains("alert(1)"), "{html}");
    assert!(html.contains("Hello"), "{html}");
    for block in &stored {
        assert!(
            !block.body.to_string().contains("secret-token"),
            "the session is not stored"
        );
    }

    let fresh = actions::get(&handle, &page.id).await?;
    assert!(fresh.version > page.version);
    let inputs: Vec<BlockInput> = stored
        .iter()
        .map(|block| BlockInput {
            kind: block.kind.clone(),
            body: block.body.clone(),
        })
        .collect();
    let preview = editor::preview("default", &fresh, &inputs, "en");
    assert_eq!(preview, draw::page(&shown(&fresh, &inputs), "en", None));
    assert!(preview.contains("Welcome"), "{preview}");
    assert!(preview.contains("/flask.png"), "{preview}");
    assert!(!preview.contains("<script"), "{preview}");
    assert!(!preview.contains("alert(1)"), "{preview}");

    fields.insert("version".into(), page.version.to_string());
    let stale = editor::submit(&handle, &page.id, &fields, "en", "", saved(&handle))
        .await
        .expect_err("a stale save");
    assert_eq!(stale.code, "website.stale");
    assert_eq!(
        actions::blocks_of(&handle, &page.id).await?.len(),
        3,
        "a stale save writes nothing"
    );

    let missing = editor::open(&handle, "missing", "en", "")
        .await
        .expect_err("no such page");
    assert_eq!(missing.code, "website.not_found");
    Ok(())
}

#[tokio::test]
async fn a_drop_reorders_and_places_a_kind_until_save() -> Result<()> {
    let (_db, handle) = ready().await?;
    let page = actions::create(
        &handle,
        NewPage {
            slug: "built".into(),
            title: "Built".into(),
        },
    )
    .await?;
    let mut fields = HashMap::new();
    fields.insert("version".into(), page.version.to_string());
    fields.insert("intent".into(), "place:heading:0".into());
    let Submission::Editor(placed) =
        editor::submit(&handle, &page.id, &fields, "de", "", saved(&handle)).await?
    else {
        panic!("placing stays on the editor");
    };
    assert!(placed.contains("Ziehen"), "{placed}");
    assert!(placed.contains(">Palette<"), "{placed}");
    assert!(
        placed.contains("<script src=\"/edit/script.js\">"),
        "{placed}"
    );
    assert!(editor::PREVIEW_JS.contains("pointerdown"));
    assert!(
        actions::blocks_of(&handle, &page.id).await?.is_empty(),
        "a drop does not save"
    );

    fields.insert("kind_0".into(), "heading".into());
    fields.insert("text_0".into(), "Welcome".into());
    fields.insert("level_0".into(), "1".into());
    fields.insert("intent".into(), "place:image:0".into());
    let Submission::Editor(image_first) =
        editor::submit(&handle, &page.id, &fields, "en", "", saved(&handle)).await?
    else {
        panic!("placing stays on the editor");
    };
    assert!(image_first.contains("name=\"src_0\""), "{image_first}");
    assert!(image_first.contains("name=\"text_1\""), "{image_first}");
    assert!(actions::blocks_of(&handle, &page.id).await?.is_empty());

    fields.insert("kind_0".into(), "image".into());
    fields.insert("src_0".into(), "/flask.png".into());
    fields.insert("alt_0".into(), "Flask".into());
    fields.remove("text_0");
    fields.remove("level_0");
    fields.insert("kind_1".into(), "heading".into());
    fields.insert("text_1".into(), "Welcome".into());
    fields.insert("level_1".into(), "1".into());
    fields.insert("intent".into(), "move:0:1".into());
    let Submission::Editor(moved) =
        editor::submit(&handle, &page.id, &fields, "en", "", saved(&handle)).await?
    else {
        panic!("moving stays on the editor");
    };
    assert!(moved.contains("name=\"text_0\""), "{moved}");
    assert!(moved.contains("name=\"src_1\""), "{moved}");
    assert!(moved.contains(">Up<"), "{moved}");
    assert!(moved.contains(">Down<"), "{moved}");
    assert!(actions::blocks_of(&handle, &page.id).await?.is_empty());

    fields.insert("intent".into(), "save".into());
    fields.insert("kind_0".into(), "heading".into());
    fields.insert("text_0".into(), "Welcome".into());
    fields.insert("level_0".into(), "1".into());
    fields.remove("src_0");
    fields.remove("alt_0");
    fields.insert("kind_1".into(), "image".into());
    fields.insert("src_1".into(), "/flask.png".into());
    fields.insert("alt_1".into(), "Flask".into());
    fields.remove("text_1");
    fields.remove("level_1");
    editor::submit(&handle, &page.id, &fields, "en", "", saved(&handle)).await?;
    let stored = actions::blocks_of(&handle, &page.id).await?;
    assert_eq!(stored.len(), 2);
    assert_eq!(stored[0].kind, "heading");
    assert_eq!(stored[0].body["text"], json!("Welcome"));
    assert_eq!(stored[1].kind, "image");
    assert_eq!(stored[1].body["src"], json!("/flask.png"));
    Ok(())
}
