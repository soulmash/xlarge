use super::*;

mod fields;
mod screens;
mod shapes;

/// A form with one field, so each of these can break exactly one thing.
fn form(field: &str) -> String {
    format!(
        r#"
            surface = "partners.form"
            title = "partners.title.form"

            [[components]]
            id = "root"
            type = "Form"
            submit = "partners.create"

            [[components]]
            id = "one"
            type = "Field"
            parent = "root"
            field = "name"
            label = "partners.field.name"
            {field}
        "#
    )
}

fn refused(text: &str) -> String {
    SurfaceDef::parse(text)
        .expect("parses")
        .validate()
        .expect_err("must be refused")
}

fn components_of(def: &SurfaceDef) -> Vec<crate::Component> {
    def.to_messages(serde_json::Value::Null)
        .into_iter()
        .find_map(|message| match message {
            ServerMessage::UpdateComponents { components, .. } => Some(components),
            _ => None,
        })
        .expect("components")
}
