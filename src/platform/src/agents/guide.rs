//! A written guide (spec 150, part D). The file is in the repository. A step
//! names a screen, an optional dialog, a component to highlight and a
//! dictionary code. It has no action. The boot refuses a guide that names a
//! screen the build does not have, a highlight that is not a component on
//! that screen, a step with an action, or a ninth step.

use serde::Serialize;

use crate::error::{AppError, Result};

/// The most steps one guide may have. The same ceiling as one ask's tool
/// calls, and the walk itself is the person's Next, not that many calls.
pub const MOST: usize = 8;

/// One guide, as the file named it, after the shape check.
#[derive(Debug, Clone)]
pub struct Guide {
    pub id: String,
    pub title: String,
    pub steps: Vec<Step>,
}

/// One step. `sentence` is a dictionary code, in tr, en and de.
#[derive(Debug, Clone)]
pub struct Step {
    pub screen: String,
    pub dialog: Option<String>,
    pub highlight: String,
    pub sentence: String,
    pub needs_draft: bool,
}

/// What the person is shown. Product ids and dictionary codes, never a value.
/// The model is told the guide id and the step count, not this.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Shown {
    pub id: String,
    pub title: String,
    pub steps: Vec<StepShown>,
}

/// One step, as the walker reads it.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StepShown {
    pub screen: String,
    pub label: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dialog: Option<String>,
    pub highlight: String,
    pub sentence: String,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub needs_draft: bool,
}

#[derive(Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    id: String,
    title: String,
    steps: Vec<RawStep>,
}

#[derive(Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct RawStep {
    screen: String,
    #[serde(default)]
    dialog: Option<String>,
    highlight: String,
    sentence: String,
    #[serde(default)]
    needs_draft: bool,
}

/// Read one guide file. A submit, an action, an empty step or a ninth step
/// is not a guide. Screens and highlights are checked once the build's
/// screens are known.
pub fn parse(text: &str) -> Result<Guide> {
    let file: File = toml::from_str(text)
        .map_err(|err| AppError::internal("guide.invalid").with("because", err.to_string()))?;
    if file.id.is_empty()
        || file.title.is_empty()
        || file.steps.is_empty()
        || file.steps.len() > MOST
    {
        return Err(AppError::internal("guide.invalid").with("guide", &file.id));
    }
    let mut steps = Vec::with_capacity(file.steps.len());
    for step in file.steps {
        if step.screen.is_empty()
            || step.highlight.is_empty()
            || step.sentence.is_empty()
            || step.dialog.as_ref().is_some_and(|dialog| dialog.is_empty())
        {
            return Err(AppError::internal("guide.invalid").with("guide", &file.id));
        }
        steps.push(Step {
            screen: step.screen,
            dialog: step.dialog,
            highlight: step.highlight,
            sentence: step.sentence,
            needs_draft: step.needs_draft,
        });
    }
    Ok(Guide {
        id: file.id,
        title: file.title,
        steps,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one(extra: &str) -> String {
        format!(
            "id = \"invoice.bad\"\ntitle = \"invoice.guide.first\"\n[[steps]]\nscreen = \"invoice.invoices\"\nhighlight = \"new\"\nsentence = \"invoice.guide.first.1\"\n{extra}"
        )
    }

    #[test]
    fn a_step_that_submits_is_not_a_guide() {
        let err = parse(&one("submit = \"invoice.issue\"\n")).expect_err("a submit");
        assert_eq!(err.code, "guide.invalid");
        let err = parse(&one("action = \"invoice.issue\"\n")).expect_err("an action");
        assert_eq!(err.code, "guide.invalid");
    }

    #[test]
    fn a_ninth_step_is_not_a_guide() {
        let mut text = "id = \"invoice.bad\"\ntitle = \"invoice.guide.first\"\n".to_string();
        for n in 1..=9 {
            text.push_str(&format!(
                "[[steps]]\nscreen = \"invoice.invoices\"\nhighlight = \"new\"\nsentence = \"invoice.guide.first.{n}\"\n"
            ));
        }
        assert!(parse(&text).is_err());
        text.truncate(text.rfind("[[steps]]").expect("the ninth"));
        assert!(parse(&text).is_ok());
    }
}
