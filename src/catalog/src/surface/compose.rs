//! What the platform adds to a screen a module wrote: a fill hung from a
//! slot, the card of the workspace's own fields and the activities panel.

use super::*;

impl SurfaceDef {
    /// This screen with a fill hung from one of its slots (ADR 0025).
    ///
    /// The fill's root hangs from the component that names the slot; its other
    /// components keep their parents inside the fill. Every id of the fill is
    /// prefixed with the fill's own name, so two modules filling one slot
    /// cannot collide and a reader can see whose component it is. A fill for
    /// a slot this screen does not have is refused by name rather than dropped.
    pub fn with_fill(mut self, fill: &SurfaceDef) -> Result<Self, String> {
        let Some((into, slot)) = fill.fills_into() else {
            return Err(format!("{} is not a fill", fill.surface));
        };
        if into != self.surface {
            return Err(format!(
                "{} fills {into}, not {}",
                fill.surface, self.surface
            ));
        }
        let Some(place) = self
            .components
            .iter()
            .find(|component| {
                component
                    .properties
                    .get("slot")
                    .and_then(|value| value.as_str())
                    == Some(slot)
            })
            .map(|component| component.id.clone())
        else {
            return Err(format!("{} has no slot called {slot}", self.surface));
        };
        // What the fill reads comes with it: its rows are its own module's,
        // asked for by the module that owns them rather than by the screen it
        // hangs in.
        self.reads.extend(fill.query.iter().cloned());
        self.reads.extend(fill.reads.iter().cloned());
        let prefix = |id: &str| fill_id(&fill.surface, id);
        for component in &fill.components {
            let mut hung = component.clone();
            hung.id = prefix(&component.id);
            hung.parent = Some(match &component.parent {
                None => place.clone(),
                Some(parent) => prefix(parent),
            });
            self.components.push(hung);
        }
        Ok(self)
    }

    /// The kind of record this screen is about, as the chain names it: the
    /// `kind` its record's history is read with (spec 008). A screen about one
    /// record that shows no history names none.
    pub fn record_kind(&self) -> Option<(&str, Option<&str>)> {
        self.reads
            .iter()
            .find(|read| read.action == "audit.history")
            .and_then(|read| {
                let kind = read.with.as_ref()?.get("kind")?.as_str()?;
                Some((kind, read.about.as_deref()))
            })
            .filter(|_| self.about.is_some())
    }

    /// This screen with the card of the workspace's own fields (spec 134,
    /// decision 2): every screen about one record of a kind gains it, filled by
    /// the platform, without the module that wrote the screen knowing. Its
    /// rows are what the owner defined for the kind, read with the record
    /// (`fields.of`), each corrected in place through `fields.set`; the card
    /// shows only once the kind has a field. Placed after the record's own
    /// details, where a person looks for one more of them.
    pub fn with_own_fields(mut self) -> Self {
        let Some((kind, about)) = self.record_kind() else {
            return self;
        };
        let (kind, about) = (kind.to_string(), about.map(str::to_string));
        if self.components.iter().any(|c| c.id == OWN_FIELDS) {
            return self;
        }
        let Some(root) = self
            .components
            .iter()
            .find(|c| c.parent.is_none())
            .map(|c| c.id.clone())
        else {
            return self;
        };
        let mut with = toml::Table::new();
        with.insert("kind".into(), toml::Value::String(kind));
        self.reads.push(QueryDef {
            action: "fields.of".into(),
            key: Some(OWN_FIELDS_KEY.into()),
            page_size: None,
            about,
            with: Some(with),
            language: false,
        });
        let table = |pairs: &[(&str, &str)]| -> toml::Table {
            pairs
                .iter()
                .map(|(k, v)| ((*k).to_string(), toml::Value::String((*v).to_string())))
                .collect()
        };
        let card = ComponentDef {
            id: OWN_FIELDS.into(),
            component_type: crate::component::CARD.into(),
            parent: Some(root.clone()),
            properties: table(&[("title", "fields.title.own"), ("when", "/custom/any")]),
        };
        let detail = ComponentDef {
            id: format!("{OWN_FIELDS}_detail"),
            component_type: crate::component::DETAIL.into(),
            parent: Some(OWN_FIELDS.into()),
            properties: table(&[
                ("record", "/custom/record"),
                ("rows", "/custom/rows"),
                ("update", "fields.set"),
            ]),
        };
        // After the record's own details, where there are some on the root.
        let at = self
            .components
            .iter()
            .position(|c| {
                c.component_type == crate::component::DETAIL
                    && c.parent.as_deref() == Some(root.as_str())
            })
            .map_or(self.components.len(), |at| at + 1);
        self.components.insert(at, detail);
        self.components.insert(at, card);
        self
    }

    /// This screen with the activities panel (spec 178). Every screen about
    /// one record gains it, filled by the platform, without the module that
    /// wrote the screen knowing. A screen that already records a history uses
    /// that kind; one that does not (a CRM lead) uses its own screen name.
    /// The activity screens themselves are left alone, or the panel would sit
    /// on the activity it opens.
    pub fn with_activities(mut self) -> Self {
        if self.about.is_none() || self.surface.starts_with("activities.") {
            return self;
        }
        if self
            .components
            .iter()
            .any(|component| component.id == RECORD_ACTIVITIES)
        {
            return self;
        }
        let Some(root) = self
            .components
            .iter()
            .find(|component| component.parent.is_none())
            .map(|component| component.id.clone())
        else {
            return self;
        };
        let kind = self
            .record_kind()
            .map(|(kind, _)| kind.to_string())
            .unwrap_or_else(|| self.surface.clone());
        let mut with = toml::Table::new();
        with.insert("table".into(), toml::Value::String(kind));
        self.reads.push(QueryDef {
            action: "activities.of".into(),
            key: Some(RECORD_ACTIVITIES_KEY.into()),
            page_size: None,
            // The subject arrives as `id` even when the screen's own about
            // is another word, which is what `activities.of` reads.
            about: Some("id".into()),
            with: Some(with),
            language: false,
        });
        let pairs = |entries: &[(&str, &str)]| -> toml::Table {
            entries
                .iter()
                .map(|(key, value)| {
                    (
                        (*key).to_string(),
                        toml::Value::String((*value).to_string()),
                    )
                })
                .collect()
        };
        let column = |field: &str, label: &str, extra: &[(&str, toml::Value)]| -> toml::Value {
            let mut row = toml::Table::new();
            row.insert("field".into(), toml::Value::String(field.into()));
            row.insert("label".into(), toml::Value::String(label.into()));
            for (key, value) in extra {
                row.insert((*key).to_string(), value.clone());
            }
            toml::Value::Table(row)
        };
        let mut listed = pairs(&[
            ("rows", "/recordActivities"),
            ("row_action", "screen:activities.one"),
        ]);
        listed.insert(
            "columns".into(),
            toml::Value::Array(vec![
                column(
                    "summary",
                    "activities.field.summary",
                    &[
                        ("grow", toml::Value::Boolean(true)),
                        // A robot writes a dictionary code as the summary
                        // (`crm.robot.todo_text`); a person writes their own
                        // words. An empty prefix asks the client to translate
                        // a code and leave anything else as typed.
                        ("enum_prefix", toml::Value::String(String::new())),
                    ],
                ),
                column("typeName", "activities.field.type", &[]),
                column(
                    "dueOn",
                    "activities.field.due_on",
                    &[("format", toml::Value::String("date".into()))],
                ),
                column(
                    "state",
                    "activities.field.state",
                    &[(
                        "enum_prefix",
                        toml::Value::String("activities.state.".into()),
                    )],
                ),
            ]),
        );
        let card = ComponentDef {
            id: RECORD_ACTIVITIES.into(),
            component_type: crate::component::CARD.into(),
            parent: Some(root.clone()),
            properties: pairs(&[("title", "activities.title.on_record")]),
        };
        let table = ComponentDef {
            id: RECORD_ACTIVITIES_LIST.into(),
            component_type: crate::component::TABLE.into(),
            parent: Some(RECORD_ACTIVITIES.into()),
            properties: listed,
        };
        // After the workspace's own fields, where those were hung, else after
        // the record's own details.
        let at = if let Some(own) = self
            .components
            .iter()
            .position(|component| component.id == OWN_FIELDS)
        {
            own + 2
        } else {
            self.components
                .iter()
                .position(|component| {
                    component.component_type == crate::component::DETAIL
                        && component.parent.as_deref() == Some(root.as_str())
                })
                .map_or(self.components.len(), |at| at + 1)
        };
        self.components.insert(at, table);
        self.components.insert(at, card);
        self
    }
}
