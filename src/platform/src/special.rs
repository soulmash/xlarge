//! Special categories of personal data (spec 211 §6, KVKK art. 6).
//!
//! A module marks a `[[personal]]` entry of its `module.toml` with
//! `special = "health" | "biometric" | "criminal"`. A field of such an entry is
//! masked to an outside agent (a connector, `/mcp`) at every level the owner
//! may choose, "whole" included, until its category is open for connectors.
//! The set is closed: a value not listed here stops the boot, so a typo can
//! never leave a health field unmarked.
//!
//! Opening a category is not built. It needs the owner's art. 6 act, whose
//! text waits for the lawyer (spec 211, Question 4), so [`is_open`] answers
//! "closed" for every category today.

/// One special category of personal data (KVKK art. 6).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Special {
    Health,
    Biometric,
    Criminal,
}

impl Special {
    /// Every category this build knows, in the order a manifest's reader
    /// lists them when it refuses an unknown one.
    pub const ALL: [Special; 3] = [Special::Health, Special::Biometric, Special::Criminal];

    pub fn as_str(self) -> &'static str {
        match self {
            Special::Health => "health",
            Special::Biometric => "biometric",
            Special::Criminal => "criminal",
        }
    }

    /// The category a manifest names, or nothing when it names none of them.
    pub fn parse(text: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|special| special.as_str() == text)
    }
}

/// Whether an outside agent may be shown this category's fields on this
/// server: never on the hosted service, and elsewhere only when the owner has
/// opened it (spec 211 §6).
pub fn is_open(category: Special) -> bool {
    open_where(
        crate::connector::server().hosted,
        category,
        opened_for_connectors,
    )
}

/// The hosted service keeps every category closed until the lawyer approves
/// (spec 211, Question 4), whatever `opened` answers: a later change to
/// [`opened_for_connectors`] cannot open one there.
fn open_where(hosted: bool, category: Special, opened: impl Fn(Special) -> bool) -> bool {
    !hosted && opened(category)
}

/// Whether a category is open for connectors. Spec 211 §6 asks all three of:
///
/// 1. the owner opened that category for connectors, by a chained act that
///    carries the art. 6 text;
/// 2. the person the agent acts for has a role that may read it;
/// 3. the connector's consent screen named the category.
///
/// None of them can hold yet: the art. 6 text waits for the lawyer (spec 211,
/// Question 4) and a job never writes legal text. So every category is
/// closed, and this is the one place that changes when the opening path is
/// built.
fn opened_for_connectors(_category: Special) -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_category_is_closed_today() {
        for category in Special::ALL {
            assert!(!opened_for_connectors(category), "{category:?}");
            assert!(!open_where(false, category, opened_for_connectors));
        }
    }

    /// Spec 211 §6: on a hosted-mode server the category cannot be opened,
    /// even once the owner's act is built and answers "open".
    #[test]
    fn a_hosted_server_reports_every_category_closed_even_when_it_is_opened() {
        for category in Special::ALL {
            assert!(!open_where(true, category, |_| true), "{category:?}");
            assert!(open_where(false, category, |_| true), "{category:?}");
        }
    }

    fn manifest(special: &str) -> String {
        format!(
            "key = \"ohs\"\nname = \"OHS\"\ngroup = \"quality\"\n\
             edition = \"community\"\nschema_version = 1\n\n[[personal]]\n\
             table = \"ohs_incident\"\nfields = [\"injury\"]\nspecial = \"{special}\"\n"
        )
    }

    #[test]
    fn an_unknown_special_value_stops_the_boot_and_says_which() {
        let refused = crate::manifest::ModuleManifest::parse(&manifest("genetic"))
            .expect_err("an unknown category is refused");
        assert_eq!(refused.code, "module.special_unknown");
        let said = format!("{refused:?}");
        for word in [
            "ohs",
            "ohs_incident",
            "genetic",
            "health, biometric, criminal",
        ] {
            assert!(said.contains(word), "{word} not said: {said}");
        }
        let read = crate::manifest::ModuleManifest::parse(&manifest("health")).expect("known");
        assert_eq!(read.personal[0].special(), Some(Special::Health));
    }

    fn nothing(_: crate::context::Ctx, _: serde_json::Value) -> crate::registry::ActionResult {
        Box::pin(async { Ok(serde_json::Value::Null) })
    }

    fn read(name: &'static str) -> crate::registry::ActionDef {
        crate::registry::ActionDef {
            name,
            permission: "payroll.admin",
            kind: crate::registry::ActionKind::Read,
            confirm: false,
            script_safe: false,
            summary: "",
            personal: &[],
            handler: nothing,
        }
    }

    /// A registry with an ohs read whose answer holds a special field, and
    /// payroll.run with its salary masked outside, as the manifests say.
    fn marked() -> crate::error::Result<crate::registry::Registry> {
        let mut registry = crate::registry::Registry::new();
        registry.add([read("payroll.run"), read("ohs.get")])?;
        let ohs = crate::manifest::ModuleManifest::parse(&manifest("health"))?;
        registry.declare_special(&ohs.personal);
        let masked = [("payroll.run".to_string(), vec!["gross".to_string()])].into();
        registry.mask_outside("payroll", &masked)?;
        Ok(registry)
    }

    /// The marks are the connector's: what the in-app assistant is told at
    /// each level is what it was told before them (spec 211 §6 is built on
    /// the connector's path alone).
    #[test]
    fn the_in_app_assistant_is_told_what_it_was_told_before_the_marks() -> crate::error::Result<()>
    {
        use crate::agents::Level;
        let registry = marked()?;
        let pay = serde_json::json!({ "items": [{ "gross": "40000", "employeeName": "Ayla" }] });
        let hurt = serde_json::json!({ "what": "A pallet slipped", "injury": "A crushed thumb" });
        for level in [Level::Masked, Level::Full] {
            let told = crate::agents::turn::told(
                &registry,
                registry.get("payroll.run")?,
                level,
                &pay,
                "@r1",
            );
            assert_eq!(
                told["answer"]["data"]["items"][0]["gross"], "40000",
                "{level:?}"
            );
        }
        let told = crate::agents::turn::told(
            &registry,
            registry.get("ohs.get")?,
            Level::Full,
            &hurt,
            "@r1",
        );
        assert_eq!(told["answer"]["data"]["injury"], "A crushed thumb");

        // Through a connector the same answers are marks.
        let shown = crate::connector::shown_to_the_agent(
            &registry,
            registry.get("payroll.run")?,
            Level::Masked,
            pay.clone(),
        );
        assert_eq!(shown["items"][0]["gross"], crate::agents::turn::MASKED);
        assert_eq!(shown["items"][0]["employeeName"], "Ayla");
        let shown = crate::connector::shown_to_the_agent(
            &registry,
            registry.get("payroll.run")?,
            Level::Full,
            pay,
        );
        assert_eq!(shown["items"][0]["gross"], "40000", "whole shows a salary");
        for level in [Level::Masked, Level::Full] {
            let shown = crate::connector::shown_to_the_agent(
                &registry,
                registry.get("ohs.get")?,
                level,
                hurt.clone(),
            );
            assert_eq!(shown["injury"], crate::agents::turn::MASKED, "{level:?}");
            assert_eq!(shown["what"], "A pallet slipped", "{level:?}");
            // Nothing is a mark too: whether there was an injury is not said.
            let shown = crate::connector::shown_to_the_agent(
                &registry,
                registry.get("ohs.get")?,
                level,
                serde_json::json!({ "what": "A near miss", "injury": null }),
            );
            assert_eq!(shown["injury"], crate::agents::turn::MASKED, "{level:?}");
        }
        Ok(())
    }

    #[test]
    fn a_mask_on_no_action_or_another_modules_stops_the_boot() -> crate::error::Result<()> {
        let mut registry = crate::registry::Registry::new();
        registry.add([read("payroll.run"), read("ohs.get")])?;
        for (module, action, code) in [
            ("payroll", "payroll.rn", "registry.masked_on_no_action"),
            ("payroll", "ohs.get", "registry.masked_of_another_module"),
        ] {
            let masked = [(action.to_string(), vec!["gross".to_string()])].into();
            let refused = registry
                .mask_outside(module, &masked)
                .expect_err("refused at boot");
            assert_eq!(refused.code, code, "{action}");
        }
        Ok(())
    }

    #[test]
    fn the_set_is_closed_and_spelled_as_a_manifest_writes_it() {
        for category in Special::ALL {
            assert_eq!(Special::parse(category.as_str()), Some(category));
        }
        for unknown in ["Health", "genetic", "", "health "] {
            assert_eq!(Special::parse(unknown), None, "{unknown}");
        }
    }
}
