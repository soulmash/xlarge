//! What this product puts on the wire, against A2UI's own published schema.
//!
//! The product says A2UI is its only wire format. That is a claim about
//! somebody else's specification, so it is checked against their file rather
//! than against our reading of it: `tests/a2ui-v1_0/` holds the schemas exactly
//! as published, and these tests validate real messages against them.
//!
//! Without this, "we speak A2UI" is a sentence in a document. It was one until
//! 2026-09-16, and it was wrong: the messages carried `"version": "v1.0"`,
//! which is not a string the specification has ever accepted. The published
//! 1.0 string is `1.0`.
//!
//! It was wrong a second time until spec 208. Wherever the schema reached for
//! `catalog.json`, this test accepted anything, so the components themselves —
//! `componentType`, properties under `properties`, a child naming its parent —
//! were never checked, and no A2UI renderer but ours could draw them. Now
//! `catalog.json` is our own catalog definition (`src/catalog/catalog.json`),
//! nothing is opened, and every screen this product ships is validated.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use serde_json::{Value, json};
use xlarge_catalog::{Component, Envelope, PROTOCOL_VERSION, ServerMessage, SurfaceDef};

use crate::a2ui::{errors_of, must_conform, refused};

const SCHEMAS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/a2ui-v1_0");

fn published(name: &str) -> Value {
    crate::a2ui::published(Path::new(SCHEMAS), name)
}

fn validator(schema: &Value) -> jsonschema::Validator {
    crate::a2ui::validator(schema, Path::new(SCHEMAS))
}

static AGENT_TO_RENDERER: LazyLock<jsonschema::Validator> =
    LazyLock::new(|| validator(&published("agent_to_renderer")));
static RENDERER_TO_AGENT: LazyLock<jsonschema::Validator> =
    LazyLock::new(|| validator(&published("renderer_to_agent")));

fn one_component() -> Component {
    Component::new("root", "Card").prop("title", "partners.title.list")
}

fn components(components: Value) -> Value {
    json!({
        "version": PROTOCOL_VERSION,
        "updateComponents": { "surfaceId": "partners.list", "components": components }
    })
}

#[test]
fn the_version_on_the_wire_is_one_a2ui_has_published() {
    // The published 1.0 envelope says `1.0`. `v1.0` is the string this product
    // used to send, and the specification does not accept it.
    assert_eq!(PROTOCOL_VERSION, "1.0");
}

#[test]
fn our_catalog_is_a_catalog_a2ui_describes() {
    let definition = validator(&published("catalog_definition"));
    let catalog: Value = serde_json::from_str(xlarge_catalog::CATALOG).expect("json");
    must_conform(&definition, &catalog, "src/catalog/catalog.json");
    assert_eq!(catalog["catalogId"], xlarge_catalog::CATALOG_ID);
    assert_eq!(catalog["protocolVersion"], PROTOCOL_VERSION);
    // The catalog file and the Rust list are one vocabulary.
    let mut named: Vec<&str> = catalog["components"]
        .as_object()
        .expect("components")
        .keys()
        .map(String::as_str)
        .collect();
    named.sort_unstable();
    let mut listed = xlarge_catalog::component::ALL.to_vec();
    listed.sort_unstable();
    assert_eq!(named, listed);
}

#[test]
fn a_new_surface_is_the_message_a2ui_describes() {
    let message = Envelope::new(ServerMessage::CreateSurface {
        surface_id: "partners.list".into(),
        catalog_id: xlarge_catalog::CATALOG_ID.into(),
    });
    let sent = serde_json::to_value(&message).expect("it serialises");
    must_conform(&AGENT_TO_RENDERER, &sent, "createSurface");
}

#[test]
fn the_components_of_a_surface_are_their_own_message() {
    let message = Envelope::new(ServerMessage::UpdateComponents {
        surface_id: "partners.list".into(),
        components: vec![one_component()],
    });
    let sent = serde_json::to_value(&message).expect("it serialises");
    must_conform(&AGENT_TO_RENDERER, &sent, "updateComponents");
    assert_eq!(
        sent["updateComponents"]["components"][0]["component"],
        "Card"
    );
}

#[test]
fn the_old_component_shape_is_refused() {
    // What this product sent until spec 208, each part on its own.
    refused(
        &AGENT_TO_RENDERER,
        &components(json!([{ "id": "root", "componentType": "Card" }])),
        "a component typed as componentType",
    );
    refused(
        &AGENT_TO_RENDERER,
        &components(json!([{
            "id": "root", "component": "Card", "properties": { "title": "x.title" }
        }])),
        "properties nested under `properties`",
    );
    refused(
        &AGENT_TO_RENDERER,
        &components(json!([{ "id": "table", "component": "Table", "parent": "root" }])),
        "a child naming its parent",
    );
    refused(
        &AGENT_TO_RENDERER,
        &components(json!([{ "id": "table", "component": "Table", "rows": "/deals" }])),
        "a binding as a bare string",
    );
    must_conform(
        &AGENT_TO_RENDERER,
        &components(json!([
            { "id": "root", "component": "Card", "children": ["table"] },
            { "id": "table", "component": "Table", "rows": { "@path": "/deals" } }
        ])),
        "the same, in A2UI's shape",
    );
}

#[test]
fn a_component_or_a_property_outside_the_catalog_is_refused() {
    refused(
        &AGENT_TO_RENDERER,
        &components(json!([{ "id": "root", "component": "AudioPlayer" }])),
        "a component our catalog does not have",
    );
    refused(
        &AGENT_TO_RENDERER,
        &components(json!([{ "id": "root", "component": "Card", "colour": "red" }])),
        "a property our catalog does not define",
    );
}

#[test]
fn the_data_behind_a_surface_is_its_own_message() {
    let message = Envelope::new(ServerMessage::UpdateDataModel {
        surface_id: "partners.list".into(),
        path: "/rows".into(),
        value: json!([{ "name": "Ege Kimya" }]),
    });
    let sent = serde_json::to_value(&message).expect("it serialises");
    must_conform(&AGENT_TO_RENDERER, &sent, "updateDataModel");
}

#[test]
fn a_null_value_is_allowed_and_a_missing_one_is_refused() {
    // 1.0 makes `value` required. `null` is how the specification deletes the
    // key at `path`. Omitting `value`, which v0.9.1 treated as a delete, is
    // no longer a message.
    let message = Envelope::new(ServerMessage::UpdateDataModel {
        surface_id: "partners.list".into(),
        path: "/rows".into(),
        value: Value::Null,
    });
    let sent = serde_json::to_value(&message).expect("it serialises");
    must_conform(&AGENT_TO_RENDERER, &sent, "updateDataModel null");

    let omitted = json!({
        "version": PROTOCOL_VERSION,
        "updateDataModel": { "surfaceId": "partners.list", "path": "/rows" }
    });
    refused(
        &AGENT_TO_RENDERER,
        &omitted,
        "an updateDataModel with no value",
    );
}

#[test]
fn closing_a_surface_is_the_message_a2ui_describes() {
    let message = Envelope::new(ServerMessage::DeleteSurface {
        surface_id: "partners.list".into(),
    });
    let sent = serde_json::to_value(&message).expect("it serialises");
    must_conform(&AGENT_TO_RENDERER, &sent, "deleteSurface");
}

#[test]
fn what_a_screen_sends_back_is_the_message_a2ui_describes() {
    // What a renderer sends: every field A2UI requires, including the two this
    // side does not read. An agent or a script calling the same action leaves
    // out the component and the time, which is our door's business and not
    // A2UI's; this test is about the renderer.
    let action = xlarge_catalog::ClientAction {
        name: "partners.create".into(),
        surface_id: "partners.form".into(),
        source_component_id: Some("save".into()),
        timestamp: Some("2026-09-16T12:00:00Z".into()),
        context: json!({ "name": "Ege Kimya" }),
    };
    let sent =
        serde_json::to_value(xlarge_catalog::ClientMessage::new(action)).expect("it serialises");
    must_conform(&RENDERER_TO_AGENT, &sent, "the action a screen sends back");
}

#[test]
fn a_message_the_specification_refuses_fails_this_test() {
    // The guard on the guard: if the schema were loosened until everything
    // passed, this would stop failing and nobody would notice the rest had
    // become decoration.
    let nonsense = json!({ "version": PROTOCOL_VERSION, "createSurface": { "surfaceId": 7 } });
    refused(
        &AGENT_TO_RENDERER,
        &nonsense,
        "a surface id that is a number",
    );
}

#[test]
fn a_component_without_an_id_is_refused() {
    refused(
        &AGENT_TO_RENDERER,
        &components(json!([{ "component": "Card" }])),
        "a component with no id",
    );
}

#[test]
fn a_theme_on_a_surface_is_refused() {
    let message = json!({
        "version": PROTOCOL_VERSION,
        "createSurface": {
            "surfaceId": "partners.list",
            "catalogId": xlarge_catalog::CATALOG_ID,
            "theme": { "primaryColor": "#FF0000" }
        }
    });
    refused(&AGENT_TO_RENDERER, &message, "a theme on createSurface");
}

#[test]
fn the_old_version_strings_are_refused() {
    for version in ["v0.9", "v0.9.1", "v1.0"] {
        let message = json!({
            "version": version,
            "deleteSurface": { "surfaceId": "partners.list" }
        });
        refused(&AGENT_TO_RENDERER, &message, version);
    }
}

#[test]
fn a_surface_id_is_any_string() {
    // A surface id is any string: empty, a space, a slash, a letter outside
    // ASCII. A number is still refused, above.
    for id in ["", " ", "auth.sign-in", "a/b", "café"] {
        let message = json!({
            "version": PROTOCOL_VERSION,
            "createSurface": { "surfaceId": id, "catalogId": xlarge_catalog::CATALOG_ID }
        });
        must_conform(&AGENT_TO_RENDERER, &message, id);
    }
}

/// Every `surfaces/*.toml` under `src/`, as the files are written.
fn surface_files() -> Vec<PathBuf> {
    fn walk(dir: &Path, found: &mut Vec<PathBuf>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if path.is_dir() {
                if name != "node_modules" && name != "target" && !name.starts_with('.') {
                    walk(&path, found);
                }
            } else if name.ends_with(".toml")
                && path
                    .parent()
                    .and_then(Path::file_name)
                    .is_some_and(|dir| dir == "surfaces")
            {
                found.push(path);
            }
        }
    }
    let mut found = Vec::new();
    walk(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join(".."),
        &mut found,
    );
    found.sort();
    found
}

/// Every screen, the way the server draws it: each fill hung in its slot,
/// the platform's own panels added, a list with a state made a board.
fn every_screen() -> Vec<SurfaceDef> {
    let mut screens = Vec::new();
    let mut fills: HashMap<String, Vec<SurfaceDef>> = HashMap::new();
    for path in surface_files() {
        let text = std::fs::read_to_string(&path).expect("readable");
        let def =
            SurfaceDef::parse(&text).unwrap_or_else(|err| panic!("{}: {err}", path.display()));
        match def.fills_into() {
            Some((into, _)) => fills.entry(into.to_string()).or_default().push(def),
            None => screens.push(def),
        }
    }
    screens
        .into_iter()
        .map(|screen| {
            let surface = screen.surface.clone();
            let mut def = fills
                .get(&surface)
                .into_iter()
                .flatten()
                .fold(screen, |def, fill| {
                    def.with_fill(fill)
                        .unwrap_or_else(|err| panic!("{surface}: {err}"))
                });
            def = def.with_own_fields().with_activities();
            def.infer_boards();
            def
        })
        .collect()
}

/// What A2UI 1.0 asks of a surface's tree beyond the schema: one component
/// called `root`, every child there, nothing drawn twice or never.
fn tree_faults(components: &[Value]) -> Vec<String> {
    let mut faults = Vec::new();
    let mut ids = HashSet::new();
    let mut children: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for component in components {
        let id = component["id"].as_str().unwrap_or_default();
        if !ids.insert(id) {
            faults.push(format!("'{id}' twice"));
        }
        let listed = component["children"].as_array().into_iter().flatten();
        children.insert(id, listed.filter_map(Value::as_str).collect());
    }
    if !ids.contains(xlarge_catalog::ROOT) {
        faults.push("no component called root".into());
    }
    let mut reached = HashSet::new();
    let mut stack = vec![xlarge_catalog::ROOT];
    while let Some(id) = stack.pop() {
        if !reached.insert(id) {
            faults.push(format!("'{id}' has two parents"));
            continue;
        }
        for child in children.get(id).into_iter().flatten() {
            if !ids.contains(child) {
                faults.push(format!("'{id}' lists '{child}', which is not there"));
            }
            stack.push(child);
        }
    }
    for id in &ids {
        if !reached.contains(id) {
            faults.push(format!("'{id}' hangs from nothing"));
        }
    }
    faults
}

#[test]
fn every_screen_this_product_ships_is_what_a2ui_describes() {
    // Each screen, as the server draws it, through the published schema with
    // our catalog in it. A property a surface writes that the catalog does not
    // define, a binding sent bare, a tree A2UI cannot draw: each is a line of
    // the failure below, by screen.
    let screens = every_screen();
    assert!(screens.len() > 400, "only {} screens found", screens.len());
    let mut failures = Vec::new();
    for def in &screens {
        if let Err(err) = def.validate() {
            failures.push(format!("{}: {err}", def.surface));
            continue;
        }
        for message in def.to_messages(json!({})) {
            let sent = serde_json::to_value(Envelope::new(message)).expect("it serialises");
            if errors_of(&AGENT_TO_RENDERER, &sent).is_empty() {
                continue;
            }
            // The schema says only that the message matches none of A2UI's
            // messages. Each component on its own says which one, and why.
            let alone: Vec<Value> = sent["updateComponents"]["components"]
                .as_array()
                .cloned()
                .unwrap_or_default();
            let mut named = false;
            for component in alone {
                let id = component["id"].as_str().unwrap_or("?").to_string();
                let kind = component["component"].as_str().unwrap_or("?").to_string();
                for (key, value) in component.as_object().into_iter().flatten() {
                    let mut one = json!({ "id": id.clone(), "component": kind.clone() });
                    one[key.as_str()] = value.clone();
                    if !errors_of(&AGENT_TO_RENDERER, &components(json!([one]))).is_empty() {
                        named = true;
                        let shown: String = value.to_string().chars().take(120).collect();
                        failures.push(format!(
                            "{}: {kind} '{id}' property '{key}' = {shown}",
                            def.surface
                        ));
                    }
                }
            }
            if !named {
                let shown: String = sent.to_string().chars().take(200).collect();
                failures.push(format!("{}: {shown}", def.surface));
            }
            if let Some(components) = sent["updateComponents"]["components"].as_array() {
                for fault in tree_faults(components) {
                    failures.push(format!("{}: {fault}", def.surface));
                }
            }
        }
    }
    assert!(
        failures.is_empty(),
        "{} faults in {} screens:\n{}",
        failures.len(),
        screens.len(),
        failures
            .iter()
            .take(60)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    );
}

#[test]
fn a_binding_crosses_as_a_path_and_a_literal_as_itself() {
    let def = SurfaceDef::parse(
        r#"
surface = "x.list"
title = "x.title"

[query]
action = "x.list"

[[components]]
id = "root"
type = "Card"
title = "x.title"
subtitle = "x.subtitle"

[[components]]
id = "table"
type = "Table"
parent = "root"
rows = "/x"

[[components]]
id = "add"
type = "Form"
parent = "root"
submit = "x.create"
when = "/x_open"

[[components]]
id = "where"
type = "Field"
parent = "add"
field = "where"
label = "x.field.where"
input = "text"
example = "/OLD"
"#,
    )
    .expect("a screen");
    def.validate().expect("valid");
    let sent: Vec<Value> = def
        .to_messages(Value::Null)
        .into_iter()
        .map(|message| serde_json::to_value(Envelope::new(message)).expect("json"))
        .collect();
    let components = sent[1]["updateComponents"]["components"]
        .as_array()
        .expect("components");
    let by_id = |id: &str| {
        components
            .iter()
            .find(|component| component["id"] == id)
            .expect("there")
    };
    assert_eq!(by_id("root")["children"], json!(["table", "add"]));
    assert_eq!(by_id("root")["subtitle"], "x.subtitle");
    assert_eq!(by_id("table")["rows"], json!({ "@path": "/x" }));
    assert_eq!(by_id("add")["when"], json!({ "@path": "/x_open" }));
    assert_eq!(by_id("add")["children"], json!(["where"]));
    // A placeholder that starts with a slash is still a placeholder.
    assert_eq!(by_id("where")["example"], "/OLD");
    assert!(
        components
            .iter()
            .all(|component| component.get("parent").is_none())
    );
}

/// A screen of one figure and one chart, `span` written as the TOML says it
/// (spec 213, question 4), as the server sends it.
fn spanned(span: Option<&str>) -> Vec<Value> {
    let span = span
        .map(|span| format!("span = {span}\n"))
        .unwrap_or_default();
    let def = SurfaceDef::parse(&format!(
        r#"
surface = "x.today"
title = "x.title"

[[components]]
id = "root"
type = "Card"
title = "x.title"

[[components]]
id = "figure"
type = "Metric"
parent = "root"
value = "/x/count"
label = "x.metric.count"
format = "number"
{span}
[[components]]
id = "chart"
type = "Chart"
parent = "root"
data = "/x/byStatus"
kind = "donut"
label = "x.title.by_status"
{span}"#
    ))
    .expect("a screen");
    def.validate().expect("valid");
    def.to_messages(json!({}))
        .into_iter()
        .map(|message| serde_json::to_value(Envelope::new(message)).expect("json"))
        .collect()
}

#[test]
fn a_tile_and_a_chart_may_say_how_wide_they_are_and_need_not() {
    // `span` is optional (spec 213, question 4): a screen that does not
    // write it is the screen it was, and one that does crosses as a number.
    for span in [None, Some("4"), Some("1"), Some("12")] {
        for message in spanned(span) {
            must_conform(&AGENT_TO_RENDERER, &message, &format!("span {span:?}"));
        }
    }
    let sent = spanned(Some("4"));
    let components = sent[1]["updateComponents"]["components"]
        .as_array()
        .expect("components");
    for id in ["figure", "chart"] {
        let component = components
            .iter()
            .find(|component| component["id"] == id)
            .expect("there");
        assert_eq!(component["span"], json!(4), "{component}");
    }
    let unspanned = spanned(None);
    assert!(
        unspanned[1]["updateComponents"]["components"]
            .as_array()
            .expect("components")
            .iter()
            .all(|component| component.get("span").is_none())
    );
}

#[test]
fn a_width_outside_the_twelve_columns_or_not_a_whole_number_is_refused() {
    // Twelve columns, each counted whole: nought, thirteen, a word and a
    // fraction are not widths, on either component.
    for span in ["0", "13", "\"4\"", "4.5", "-1"] {
        let sent = spanned(Some(span));
        assert!(
            sent.iter()
                .any(|message| !errors_of(&AGENT_TO_RENDERER, message).is_empty()),
            "the schema accepted span = {span}"
        );
        for kind in ["Metric", "Chart"] {
            let value: Value = serde_json::from_str(span).expect("json");
            refused(
                &AGENT_TO_RENDERER,
                &components(json!([
                    { "id": "root", "component": "Card", "children": ["one"] },
                    { "id": "one", "component": kind, "span": value }
                ])),
                &format!("{kind} span = {span}"),
            );
        }
    }
    // Only these two say a width: a card does not.
    refused(
        &AGENT_TO_RENDERER,
        &components(json!([{ "id": "root", "component": "Card", "span": 4 }])),
        "a span on a Card",
    );
}
