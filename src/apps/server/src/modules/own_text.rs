//! The strings this build wrote itself, for the leak guard.

use xlarge_platform::manifest::ModuleManifest;

use super::{dictionary, manifests, surfaces};

/// The strings this build wrote itself (spec 148, test 4): the names its
/// manifests and screens carry, the words its navigation uses, the enum
/// choices its screens offer, and the keys of its dictionaries. A mixed tool
/// answer may exempt only these; anything else in a product key is a
/// workspace's value and is recorded.
pub fn product_text() -> Vec<String> {
    let mut texts = Vec::new();
    if let Ok(platform) = xlarge_platform::manifest() {
        manifest_text(&platform, &mut texts);
    }
    for manifest in manifests().unwrap_or_default() {
        manifest_text(&manifest, &mut texts);
    }
    for (key, source) in surfaces() {
        texts.push(key.to_string());
        if let Ok(value) = toml::from_str::<toml::Value>(source) {
            toml_text(&value, &mut texts);
        }
    }
    for language in xlarge_platform::i18n::LANGUAGES {
        if let Ok(dictionary) = dictionary(language)
            && let Some(words) = dictionary.as_object()
        {
            texts.extend(words.keys().cloned());
        }
    }
    texts.extend(
        xlarge_catalog::icon::ALL
            .iter()
            .map(|icon| (*icon).to_string()),
    );
    texts
}

fn manifest_text(manifest: &ModuleManifest, texts: &mut Vec<String>) {
    let mut add = |text: &str| {
        if !text.is_empty() {
            texts.push(text.to_string());
        }
    };
    add(&manifest.key);
    add(&manifest.name);
    add(&manifest.group);
    let extends = &manifest.extends;
    for list in [
        &extends.schema,
        &extends.actions,
        &extends.hooks,
        &extends.events,
        &extends.approvals,
        &extends.surfaces,
        &extends.slots,
        &extends.seeds,
        &extends.i18n,
        &extends.permissions,
    ] {
        for text in list {
            add(text);
        }
    }
    for entry in &extends.nav {
        add(&entry.surface);
        add(&entry.label);
        add(&entry.group);
        if let Some(icon) = &entry.icon {
            add(icon);
        }
    }
    for source in &manifest.reportable {
        add(&source.name);
        add(&source.table);
        if let Some(date) = &source.date {
            add(date);
        }
        for field in &source.fields {
            add(&field.name);
            add(&field.kind);
        }
    }
    for similar in &manifest.similar {
        add(&similar.table);
        add(&similar.display);
        if let Some(description) = &similar.description {
            add(description);
        }
    }
    for personal in &manifest.personal {
        add(&personal.table);
        for field in &personal.fields {
            add(field);
        }
        for field in [
            personal.of.as_deref(),
            personal.kept_from.as_deref(),
            personal.erased_by.as_deref(),
        ]
        .into_iter()
        .flatten()
        {
            add(field);
        }
    }
    for keeps in &manifest.keeps {
        add(&keeps.table);
        add(&keeps.link);
        add(&keeps.day);
    }
    for follow in &manifest.follows {
        add(&follow.table);
        for read in &follow.reads {
            add(read);
        }
        for changed in &follow.changed_by {
            add(&changed.table);
            add(&changed.link);
        }
    }
    for lend in &manifest.lends {
        add(&lend.name);
        add(&lend.summary);
        for action in &lend.actions {
            add(action);
        }
    }
    for calendar in &manifest.calendar {
        add(&calendar.action);
        add(&calendar.label);
    }
    for policy in &manifest.read_policies {
        add(&policy.name);
        for action in &policy.actions {
            add(action);
        }
        for field in &policy.fields {
            add(field);
        }
        for role in &policy.hidden_from {
            add(role);
        }
        for field in [
            policy.recorded_on.as_deref(),
            policy.kind.as_deref(),
            policy.id.as_deref(),
        ]
        .into_iter()
        .flatten()
        {
            add(field);
        }
    }
    for action in &manifest.agent.not_a_tool {
        add(action);
    }
    for field in &manifest.publishes.fields {
        add(field);
    }
    for table in &manifest.invariants.legacy_tables {
        add(table);
    }
    for quantity in &manifest.invariants.quantities {
        add(quantity);
    }
}

/// Every string in a parsed surface file: screen ids, titles, field names,
/// labels and the choices a form offers.
fn toml_text(value: &toml::Value, texts: &mut Vec<String>) {
    match value {
        toml::Value::String(text) => texts.push(text.clone()),
        toml::Value::Array(items) => {
            for item in items {
                toml_text(item, texts);
            }
        }
        toml::Value::Table(table) => {
            for item in table.values() {
                toml_text(item, texts);
            }
        }
        _ => {}
    }
}
