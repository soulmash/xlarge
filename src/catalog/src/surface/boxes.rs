//! What a box asks for, and the tones a state is drawn in.

use super::*;

impl SurfaceDef {
    /// What a box asks for, wherever it stands: a form's `Field`, or the box a
    /// detail row's value is corrected in (spec 009), which is the same box
    /// and is held to the same words.
    pub(super) fn check_box(&self, id: &str, properties: &toml::Table) -> Result<(), String> {
        let named = |what: &str, name: &str, allowed: &[&str]| {
            if allowed.contains(&name) {
                Ok(())
            } else {
                Err(format!(
                    "{}: component '{id}' asks for the {what} '{name}', which the catalog \
                     {CATALOG_ID} does not define. It has {allowed:?} — add one there, with a \
                     renderer that draws it, rather than a name only one screen knows",
                    self.surface
                ))
            }
        };
        let Some(toml::Value::String(kind)) = properties.get("input") else {
            return Err(format!(
                "{}: field '{id}' does not say what it asks for. An `input` from {:?}, \
                 so that a screen can be checked before somebody opens it",
                self.surface,
                crate::input::ALL
            ));
        };
        named("input", kind, &crate::input::ALL)?;
        // A choice's options read from the screen's data (spec 129: a
        // survey's), shown as they are.
        match properties.get("options_at") {
            None => {}
            Some(toml::Value::String(path))
                if path.starts_with('/') && kind == crate::input::CHOICE => {}
            Some(other) => {
                return Err(format!(
                    "{}: field '{id}' has `options_at = {other}`; a path into what the screen \
                     read, on a `choice` input",
                    self.surface
                ));
            }
        }
        // A box a code is read into with the camera (spec 131): text, so only
        // a `text` input.
        match properties.get("scan") {
            None | Some(toml::Value::Boolean(false)) => {}
            Some(toml::Value::Boolean(true)) if kind == crate::input::TEXT => {}
            Some(other) => {
                return Err(format!(
                    "{}: field '{id}' has `scan = {other}`; the camera reads a code into a \
                     `text` input",
                    self.surface
                ));
            }
        }
        // A box that offers places for what was typed (spec 192): the action
        // names a module and an action, and only a `text` box can ask it. The
        // list is filled on request, never at load.
        match properties.get("suggest") {
            None => {}
            Some(toml::Value::String(action))
                if kind == crate::input::TEXT
                    && action
                        .split_once('.')
                        .is_some_and(|(module, name)| !module.is_empty() && !name.is_empty()) => {}
            Some(other) => {
                return Err(format!(
                    "{}: field '{id}' has `suggest = {other}`; an action such as \
                     \"partners.suggest_address\", on a `text` input",
                    self.surface
                ));
            }
        }
        match properties.get("autofill") {
            None => {}
            Some(toml::Value::String(autofill)) => {
                named("autofill", autofill, &crate::autofill::ALL)?;
                let fits = crate::autofill::fits(autofill);
                if !fits.contains(&kind.as_str()) {
                    // A password manager filling the person's own password into
                    // a box that is not one, or a code into a password box,
                    // fills the wrong thing where it is least looked at.
                    return Err(format!(
                        "{}: field '{id}' asks to be filled with '{autofill}', which goes on \
                         an input from {fits:?}, not on '{kind}'",
                        self.surface
                    ));
                }
            }
            Some(other) => {
                return Err(format!(
                    "{}: field '{id}' has `autofill = {other}`; one name from {:?}",
                    self.surface,
                    crate::autofill::ALL
                ));
            }
        }
        // Ready texts of a kind of record offered in the box (spec 122):
        // text, so only into a box that holds text.
        match properties.get("ready") {
            None => {}
            Some(toml::Value::Table(offer))
                if offer
                    .get("kind")
                    .and_then(toml::Value::as_str)
                    .is_some_and(|of| READY_KINDS.contains(&of))
                    && offer.get("texts").and_then(toml::Value::as_str).is_some()
                    && offer.get("fill").and_then(toml::Value::as_str).is_some() =>
            {
                if kind != crate::input::TEXT && kind != crate::input::NOTE {
                    return Err(format!(
                        "{}: field '{id}' offers ready texts, which are text: on a `text` or \
                         `note` input, not on '{kind}'",
                        self.surface
                    ));
                }
            }
            Some(other) => {
                return Err(format!(
                    "{}: field '{id}' has `ready = {other}`; `{{ kind, texts, fill }}`, its kind \
                     one of {READY_KINDS:?}",
                    self.surface
                ));
            }
        }
        match properties.get("draft") {
            None | Some(toml::Value::Boolean(false)) => {}
            // A first version written by the workspace's model (spec 095):
            // text, so only into a box that holds text.
            Some(toml::Value::Boolean(true)) => {
                if kind != crate::input::TEXT && kind != crate::input::NOTE {
                    return Err(format!(
                        "{}: field '{id}' offers a draft, which is text: on a `text` or \
                         `note` input, not on '{kind}'",
                        self.surface
                    ));
                }
            }
            Some(other) => {
                return Err(format!(
                    "{}: field '{id}' has `draft = {other}`; `draft = true` or nothing",
                    self.surface
                ));
            }
        }
        match properties.get("checks") {
            None => {}
            Some(toml::Value::Array(checks)) => {
                for check in checks {
                    let Some(check) = check.as_str() else {
                        return Err(format!(
                            "{}: field '{id}' has a check that is not a name: {check}",
                            self.surface
                        ));
                    };
                    named("check", check, &crate::check::ALL)?;
                }
            }
            Some(other) => {
                return Err(format!(
                    "{}: field '{id}' has `checks = {other}`; a list of names from {:?}",
                    self.surface,
                    crate::check::ALL
                ));
            }
        }
        // Phrases inside a flag's label that are links. Only a flag has a
        // sentence long enough to hold them, and each phrase is a dictionary
        // code, never the words themselves.
        match properties.get("links") {
            None => {}
            Some(toml::Value::Array(links)) if kind == crate::input::FLAG => {
                for link in links {
                    let table = link.as_table();
                    let phrase = table
                        .and_then(|table| table.get("phrase"))
                        .and_then(toml::Value::as_str);
                    let href = table
                        .and_then(|table| table.get("href"))
                        .and_then(toml::Value::as_str);
                    let phrase_ok = phrase.is_some_and(|phrase| {
                        phrase.contains('.')
                            && phrase.split('.').all(|part| {
                                part.starts_with(|ch: char| ch.is_ascii_lowercase())
                                    && part.chars().all(|ch| {
                                        ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '_'
                                    })
                            })
                    });
                    let href_ok = href.is_some_and(|href| href.starts_with("https://"));
                    if !phrase_ok || !href_ok {
                        return Err(format!(
                            "{}: field '{id}' has `links` with {link}; each is \
                             `{{ phrase = \"<code>\", href = \"https://…\" }}`",
                            self.surface
                        ));
                    }
                }
            }
            Some(other) => {
                return Err(format!(
                    "{}: field '{id}' has `links = {other}`; a list of \
                     `{{ phrase, href }}` on a flag",
                    self.surface
                ));
            }
        }
        if matches!(kind.as_str(), crate::input::RECORD | crate::input::RECORDS) {
            for (key, advice) in [
                (
                    "from",
                    "does not say from where. `from = \"<module>.list\"`, which is checked \
                     like every other action a screen names",
                ),
                (
                    "show",
                    "does not say what to show of it. `show = \"code\"`, the field a person \
                     reads — a picker showing ids is a picker nobody can use, and there is \
                     no sensible default: the field a person recognises is `code` in one \
                     module and `name` in the next",
                ),
                (
                    "value",
                    "does not say what to store. `value = \"id\"` for a link, or \
                     `value = \"code\"` where the action takes the code — and no default, \
                     because a picker that sent the wrong one of those looks exactly like \
                     a picker that worked until the save is refused",
                ),
            ] {
                if !matches!(properties.get(key), Some(toml::Value::String(_))) {
                    return Err(format!(
                        "{}: field '{id}' picks a record and {advice}",
                        self.surface
                    ));
                }
            }
        }
        if kind == crate::input::FILE
            && !matches!(properties.get("retention"), Some(toml::Value::String(_)))
        {
            // The class the bytes are kept under is a decision about how
            // long a person's file lives, and it belongs beside the box
            // that asks for it rather than in a default nobody chose.
            return Err(format!(
                "{}: field '{id}' takes a file and does not say how long it is kept. \
                 `retention = \"scratch\"` for something read once and thrown away",
                self.surface
            ));
        }
        Ok(())
    }

    /// A `tones` table: each value a state may have, and the tone it is drawn
    /// in, from the catalog's list.
    pub(super) fn check_tones(
        &self,
        component: &ComponentDef,
        tones: Option<&toml::Value>,
    ) -> Result<(), String> {
        let Some(tones) = tones else {
            return Ok(());
        };
        let Some(table) = tones.as_table() else {
            return Err(format!(
                "{}: component '{}' has `tones = {tones}`; a table of each value and its tone \
                 from {:?}",
                self.surface,
                component.id,
                crate::tone::ALL
            ));
        };
        for (value, tone) in table {
            if !tone
                .as_str()
                .is_some_and(|tone| crate::tone::ALL.contains(&tone))
            {
                return Err(format!(
                    "{}: component '{}' draws '{value}' in the tone {tone}, which the catalog \
                     {CATALOG_ID} does not define. It has {:?}",
                    self.surface,
                    component.id,
                    crate::tone::ALL
                ));
            }
        }
        Ok(())
    }
}
