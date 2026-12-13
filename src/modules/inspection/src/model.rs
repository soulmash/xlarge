//! An inspection as it crosses the wire (spec 158). The inspector is a staff
//! card. The customer is a partner. The item is words, not a product.

use serde::{Deserialize, Serialize};
use surrealdb::types::SurrealValue;

/// One inspection, as a list shows it.
#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct InspectionRow {
    pub id: String,
    pub code: String,
    pub partner: String,
    pub partner_name: Option<String>,
    pub item: String,
    pub site: Option<String>,
    pub region: String,
    pub region_name: Option<String>,
    pub scheme: String,
    pub scheme_name: Option<String>,
    pub template: String,
    pub inspector: Option<String>,
    pub inspector_name: Option<String>,
    pub planned_on: String,
    pub state: String,
    pub conclusion: Option<String>,
    pub reason: Option<String>,
    pub version: i64,
}

/// A checklist item copied onto an inspection.
#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct LineRow {
    pub id: String,
    pub position: i64,
    pub text: String,
    pub required: bool,
    pub verdict: Option<String>,
    pub note: Option<String>,
}

/// A photo on one item.
#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct PhotoRow {
    pub id: String,
    pub line: String,
    pub position: i64,
    pub name: String,
    pub checksum: String,
    pub taken_by: String,
    pub taken_at: chrono::DateTime<chrono::Utc>,
}

/// A frozen report.
#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct ReportRow {
    pub id: String,
    pub inspection: String,
    pub number: String,
    pub revision: i64,
    pub file: String,
    pub digest: String,
    pub amends: Option<String>,
    pub reason: Option<String>,
    pub replaced_by: Option<String>,
    pub signature: Option<String>,
    pub partner_name: Option<String>,
    pub inspector_name: Option<String>,
    pub photo_taker_names: Option<String>,
    pub retention_state: Option<String>,
    pub purpose: Option<String>,
    pub retention_until: Option<chrono::DateTime<chrono::Utc>>,
    pub legal_basis: Option<String>,
    pub legal_hold_until: Option<chrono::DateTime<chrono::Utc>>,
    #[serde(default)]
    pub erase_after_hold: bool,
    pub expired_at: Option<chrono::DateTime<chrono::Utc>>,
    pub reviewed_by: Option<String>,
    pub reviewed_at: Option<chrono::DateTime<chrono::Utc>>,
    #[serde(default)]
    pub retention_version: i64,
    pub issued_at: chrono::DateTime<chrono::Utc>,
}

/// One inspection, what was copied, and what may be done with it.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Inspection {
    #[serde(flatten)]
    pub row: InspectionRow,
    pub lines: Vec<LineRow>,
    pub photos: Vec<PhotoRow>,
    pub reports: Vec<ReportRow>,
    pub open: bool,
    pub planned: bool,
    pub in_progress: bool,
    pub done: bool,
    pub has_report: bool,
    pub can_issue: bool,
}

/// A named row of the register: a region, a scheme or a template.
#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct Named {
    pub id: String,
    pub name: String,
    pub active: Option<bool>,
    pub version: i64,
}

/// One item of a template, in order.
#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct TemplateItem {
    pub id: String,
    pub position: i64,
    pub text: String,
    pub required: bool,
}

/// A template and the items a new inspection will copy.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Template {
    #[serde(flatten)]
    pub row: Named,
    pub items: Vec<TemplateItem>,
}

/// Who may inspect under a scheme, and in which regions.
#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct Authorisation {
    pub id: String,
    pub employee: String,
    pub employee_name: Option<String>,
    pub scheme: String,
    pub scheme_name: Option<String>,
    pub regions: Vec<String>,
    pub region_names: Option<String>,
    pub basis: Option<String>,
    pub withdrawn: bool,
    pub version: i64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ById {
    pub id: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct At {
    pub id: String,
    pub version: i64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Issuing {
    pub id: String,
    pub version: i64,
    pub purpose: String,
    pub retention_until: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Reviewing {
    pub id: String,
    pub version: i64,
    pub purpose: String,
    pub retention_until: String,
    #[serde(default)]
    pub legal_basis: Option<String>,
    #[serde(default)]
    pub legal_hold_until: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NamedNew {
    pub name: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewItem {
    pub template: String,
    pub text: String,
    #[serde(default)]
    pub required: Option<bool>,
}

/// A form sends one region. The action also takes a list.
fn one_or_many<'de, D>(deserializer: D) -> std::result::Result<Vec<String>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    struct Visit;
    impl<'de> serde::de::Visitor<'de> for Visit {
        type Value = Vec<String>;

        fn expecting(&self, formatter: &mut std::fmt::Formatter) -> std::fmt::Result {
            formatter.write_str("a region or a list of regions")
        }

        fn visit_str<E: serde::de::Error>(
            self,
            value: &str,
        ) -> std::result::Result<Self::Value, E> {
            Ok(vec![value.to_string()])
        }

        fn visit_string<E: serde::de::Error>(
            self,
            value: String,
        ) -> std::result::Result<Self::Value, E> {
            Ok(vec![value])
        }

        fn visit_seq<A: serde::de::SeqAccess<'de>>(
            self,
            mut seq: A,
        ) -> std::result::Result<Self::Value, A::Error> {
            let mut out = Vec::new();
            while let Some(one) = seq.next_element()? {
                out.push(one);
            }
            Ok(out)
        }
    }
    deserializer.deserialize_any(Visit)
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Authorising {
    pub employee: String,
    pub scheme: String,
    #[serde(deserialize_with = "one_or_many")]
    pub regions: Vec<String>,
    #[serde(default)]
    pub basis: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewInspection {
    pub partner: String,
    pub item: String,
    #[serde(default)]
    pub site: Option<String>,
    pub region: String,
    pub scheme: String,
    pub template: String,
    pub planned_on: String,
    #[serde(default)]
    pub inspector: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Assigning {
    pub id: String,
    pub version: i64,
    pub inspector: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Changing {
    pub id: String,
    pub version: i64,
    #[serde(default)]
    pub item: Option<String>,
    #[serde(default)]
    pub site: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Cancelling {
    pub id: String,
    pub version: i64,
    #[serde(default)]
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Ticking {
    pub id: String,
    /// Counted from one. A screen's number box sends it as text.
    #[serde(deserialize_with = "xlarge_platform::wire::whole")]
    pub position: i64,
    pub verdict: String,
    #[serde(default)]
    pub note: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Photo {
    pub id: String,
    /// Counted from one. A screen's number box sends it as text.
    #[serde(deserialize_with = "xlarge_platform::wire::whole")]
    pub position: i64,
    pub file: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PhotoGone {
    pub id: String,
    pub photo: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Conclusion {
    pub id: String,
    pub version: i64,
    pub conclusion: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Amending {
    pub id: String,
    pub version: i64,
    pub reason: String,
}

/// Which inspections a list shows. The page's own fields ride along.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Filter {
    #[serde(default)]
    pub state: Option<String>,
    #[serde(default)]
    pub day: Option<String>,
}
