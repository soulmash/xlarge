//! Chat rules, tags and expertise (spec 197). A rule decides the button on a
//! page. A tag names a conversation. An expertise names an operator, and a
//! new chat goes to the matching operator with the fewest open chats.

use serde::{Deserialize, Serialize};
use surrealdb::types::SurrealValue;
use xlarge_platform::company::{self, READ_AND};
use xlarge_platform::db::Handle;
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::ids;
use xlarge_platform::page::{Listing, Page};

const ACTIONS: [&str; 4] = ["show", "notify", "open", "hide"];

/// One rule, as the screen lists it.
#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct Rule {
    pub id: String,
    pub path: String,
    pub country: String,
    pub action: String,
    pub position: i64,
}

/// What the rules screen sends. `position` left out is 10.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewRule {
    pub path: String,
    #[serde(default)]
    pub country: String,
    pub action: String,
    #[serde(default, deserialize_with = "xlarge_platform::wire::optional_whole")]
    pub position: Option<i64>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuleDrop {
    pub path: String,
    #[serde(default)]
    pub country: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct Expertise {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewExpertise {
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Grant {
    pub operator: String,
    pub expertise: String,
}

fn country_of(raw: &str) -> Result<String> {
    let text = raw.trim().to_ascii_uppercase();
    if text.is_empty() || (text.len() == 2 && text.chars().all(|ch| ch.is_ascii_alphabetic())) {
        Ok(text)
    } else {
        Err(AppError::new("livechat.bad_country").on_field("country"))
    }
}

fn path_of(raw: &str) -> Result<String> {
    let text = raw.trim().to_string();
    let ok =
        text.starts_with('/') && text.len() <= 200 && !text.contains(' ') && !text.contains("..");
    if ok {
        Ok(text)
    } else {
        Err(AppError::new("livechat.bad_path").on_field("path"))
    }
}

fn action_of(raw: &str) -> Result<String> {
    let text = raw.trim().to_string();
    if ACTIONS.contains(&text.as_str()) {
        Ok(text)
    } else {
        Err(AppError::new("livechat.bad_action").on_field("action"))
    }
}

fn name_of(raw: &str) -> Result<String> {
    let text = raw.trim();
    if text.is_empty() || text.chars().count() > 80 || text.chars().any(|ch| ch.is_control()) {
        return Err(AppError::new("livechat.bad_name").on_field("name"));
    }
    Ok(text.to_string())
}

/// A path matches when it is the rule's path, or a page under it. `/shop`
/// matches `/shop` and `/shop/cart`, and not `/shopping`. `/` matches every
/// page.
pub fn path_matches(rule: &str, path: &str) -> bool {
    rule == "/" || path == rule || path.starts_with(&format!("{rule}/"))
}

/// The button for a page. The longest matching path wins. A country rule
/// beats a blank one of the same length. A lower position breaks the rest.
/// No rule means the button is shown.
pub fn decide(rules: &[Rule], path: &str, country: &str) -> String {
    let country = country.trim().to_ascii_uppercase();
    let mut best: Option<&Rule> = None;
    for rule in rules {
        if !path_matches(&rule.path, path) {
            continue;
        }
        if !rule.country.is_empty() && rule.country != country {
            continue;
        }
        best = Some(match best {
            None => rule,
            Some(current) => prefer(current, rule),
        });
    }
    best.map(|rule| rule.action.clone())
        .unwrap_or_else(|| "show".to_string())
}

fn prefer<'a>(current: &'a Rule, next: &'a Rule) -> &'a Rule {
    if next.path.len() != current.path.len() {
        return if next.path.len() > current.path.len() {
            next
        } else {
            current
        };
    }
    let next_country = !next.country.is_empty();
    let current_country = !current.country.is_empty();
    if next_country != current_country {
        return if next_country { next } else { current };
    }
    if next.position != current.position {
        return if next.position < current.position {
            next
        } else {
            current
        };
    }
    current
}

pub async fn rules(handle: &Handle, page: &Page) -> Result<Listing<Rule>> {
    rules_in(handle, page, None).await
}

async fn rules_in(handle: &Handle, page: &Page, company_id: Option<&str>) -> Result<Listing<Rule>> {
    let (open, companies) = company::bound(handle);
    let mut found = handle
        .company_read()
        .conn()
        .query(format!(
            "SELECT record::id(id) AS id, path, country, action, position
             FROM livechat_rule
             WHERE ($company = '' OR company = type::record('company', $company)) {READ_AND}
             ORDER BY position, path, country"
        ))
        .bind(("company", company_id.unwrap_or("")))
        .bind(("xl_open", open))
        .bind(("xl_companies", companies))
        .await
        .map_err(AppError::from)?;
    let mut rows: Vec<Rule> = found.take(0).map_err(AppError::from)?;
    if let Some(query) = page.searched() {
        let folded = xlarge_platform::i18n::fold_key(query);
        rows.retain(|rule| {
            xlarge_platform::i18n::fold_key(&rule.path).contains(&folded)
                || xlarge_platform::i18n::fold_key(&rule.country).contains(&folded)
                || xlarge_platform::i18n::fold_key(&rule.action).contains(&folded)
        });
    }
    Ok(Listing::of_all(rows, page))
}

pub async fn add_rule(handle: &Handle, input: NewRule) -> Result<Rule> {
    let path = path_of(&input.path)?;
    let country = country_of(&input.country)?;
    let action = action_of(&input.action)?;
    let position = input.position.unwrap_or(10);
    if position < 0 {
        return Err(AppError::new("livechat.bad_position").on_field("position"));
    }
    let company_id = company::write_company(handle, None)?;
    let (open, companies) = company::bound(handle);
    let mut found = handle
        .company_read()
        .conn()
        .query(format!(
            "SELECT VALUE record::id(id) FROM livechat_rule
             WHERE company = type::record('company', $company)
               AND path = $path AND country = $country {READ_AND} LIMIT 1"
        ))
        .bind(("company", company_id.clone()))
        .bind(("path", path.clone()))
        .bind(("country", country.clone()))
        .bind(("xl_open", open))
        .bind(("xl_companies", companies))
        .await
        .map_err(AppError::from)?;
    let existing: Vec<String> = found.take(0).map_err(AppError::from)?;
    let id = existing.into_iter().next().unwrap_or_else(ids::new_id);
    if existing_id(&id, &path, &country, handle).await? {
        handle
            .guarded(
                "UPDATE type::record('livechat_rule', $id)
                 SET action = $action, position = $position
                 WHERE company = type::record('company', $company);",
            )
            .bind("id", id.clone())
            .bind("company", &company_id)
            .bind("action", action.clone())
            .bind("position", position)
            .run()
            .await?;
    } else {
        handle
            .guarded(
                "CREATE type::record('livechat_rule', $id) SET
                 company = type::record('company', $company),
                 path = $path, country = $country, action = $action, position = $position;",
            )
            .bind("id", id.clone())
            .bind("company", &company_id)
            .bind("path", path.clone())
            .bind("country", country.clone())
            .bind("action", action.clone())
            .bind("position", position)
            .run()
            .await?;
    }
    Ok(Rule {
        id,
        path,
        country,
        action,
        position,
    })
}

/// Whether this id is the row we just found. The lookup and the write are
/// separate, so a missing id means create.
async fn existing_id(id: &str, path: &str, country: &str, handle: &Handle) -> Result<bool> {
    let company_id = company::write_company(handle, None)?;
    let (open, companies) = company::bound(handle);
    let mut found = handle
        .company_read()
        .conn()
        .query(format!(
            "SELECT VALUE record::id(id) FROM livechat_rule
             WHERE company = type::record('company', $company)
               AND path = $path AND country = $country {READ_AND} LIMIT 1"
        ))
        .bind(("company", company_id))
        .bind(("path", path.to_string()))
        .bind(("country", country.to_string()))
        .bind(("xl_open", open))
        .bind(("xl_companies", companies))
        .await
        .map_err(AppError::from)?;
    let ids: Vec<String> = found.take(0).map_err(AppError::from)?;
    Ok(ids.first().is_some_and(|found| found == id))
}

pub async fn remove_rule(handle: &Handle, drop: RuleDrop) -> Result<()> {
    let path = path_of(&drop.path)?;
    let country = country_of(&drop.country)?;
    let company_id = company::write_company(handle, None)?;
    handle
        .guarded(
            "DELETE livechat_rule WHERE company = type::record('company', $company)
             AND path = $path AND country = $country",
        )
        .bind("company", company_id)
        .bind("path", path)
        .bind("country", country)
        .run()
        .await?;
    Ok(())
}

/// The button a page should draw. No rule shows it. A missing table is an
/// error; the site hides the button rather than linking to a chat that is
/// not there.
/// Every rule is read: the staff list pages, and a rule past the first page
/// still decides.
pub async fn button_for(handle: &Handle, path: &str, country: &str) -> Result<String> {
    let company_id = company::write_company(handle, None)?;
    let mut cursor = None;
    let mut rows = Vec::new();
    loop {
        let listed = rules_in(
            handle,
            &Page {
                cursor,
                limit: Some(xlarge_platform::page::MAX_LIMIT),
                query: None,
            },
            Some(&company_id),
        )
        .await?;
        rows.extend(listed.rows);
        let Some(next) = listed.next_cursor else {
            break;
        };
        cursor = Some(next);
    }
    Ok(decide(&rows, path, country))
}

pub async fn expertises(handle: &Handle, page: &Page) -> Result<Listing<Expertise>> {
    let (open, companies) = company::bound(handle);
    let mut found = handle
        .company_read()
        .conn()
        .query(format!(
            "SELECT record::id(id) AS id, name FROM livechat_expertise WHERE true {READ_AND} ORDER BY name"
        ))
        .bind(("xl_open", open))
        .bind(("xl_companies", companies))
        .await
        .map_err(AppError::from)?;
    let mut rows: Vec<Expertise> = found.take(0).map_err(AppError::from)?;
    if let Some(query) = page.searched() {
        let folded = xlarge_platform::i18n::fold_key(query);
        rows.retain(|row| xlarge_platform::i18n::fold_key(&row.name).contains(&folded));
    }
    Ok(Listing::of_all(rows, page))
}

pub async fn add_expertise(handle: &Handle, input: NewExpertise) -> Result<Expertise> {
    ensure_expertise(handle, &input.name).await
}

async fn ensure_expertise(handle: &Handle, raw: &str) -> Result<Expertise> {
    let name = name_of(raw)?;
    let key = xlarge_platform::i18n::fold_key(&name);
    let company_id = company::write_company(handle, None)?;
    let (open, companies) = company::bound(handle);
    let mut found = handle
        .company_read()
        .conn()
        .query(format!(
            "SELECT record::id(id) AS id, name FROM livechat_expertise
             WHERE company = type::record('company', $company) AND name_key = $key {READ_AND} LIMIT 1"
        ))
        .bind(("company", company_id.clone()))
        .bind(("key", key))
        .bind(("xl_open", open))
        .bind(("xl_companies", companies))
        .await
        .map_err(AppError::from)?;
    let existing: Vec<Expertise> = found.take(0).map_err(AppError::from)?;
    if let Some(row) = existing.into_iter().next() {
        return Ok(row);
    }
    let id = ids::new_id();
    handle
        .guarded(
            "CREATE type::record('livechat_expertise', $id) SET
                 company = type::record('company', $company), name = $name;",
        )
        .bind("id", id.clone())
        .bind("company", company_id)
        .bind("name", name.clone())
        .run()
        .await?;
    Ok(Expertise { id, name })
}

pub async fn grant(handle: &Handle, input: Grant) -> Result<Grant> {
    let operator = input.operator.trim();
    if operator.is_empty()
        || operator.chars().count() > 64
        || operator.chars().any(char::is_control)
    {
        return Err(AppError::new("livechat.bad_operator").on_field("operator"));
    }
    let operator = operator.to_string();
    match xlarge_platform::identity::get_by_id(handle, &operator).await {
        Ok(_) => {}
        Err(err) if err.code == "identity.user_not_found" => {
            return Err(AppError::new("livechat.no_such_operator").on_field("operator"));
        }
        Err(err) => return Err(err),
    }
    let expertise = ensure_expertise(handle, &input.expertise).await?;
    let company_id = company::write_company(handle, None)?;
    handle
        .guarded(
            "DELETE livechat_operator_skill
             WHERE company = type::record('company', $company)
               AND operator = $operator AND expertise = type::record('livechat_expertise', $expertise);
             CREATE livechat_operator_skill SET
                 company = type::record('company', $company),
                 operator = $operator,
                 expertise = type::record('livechat_expertise', $expertise);",
        )
        .bind("company", company_id)
        .bind("operator", operator.clone())
        .bind("expertise", expertise.id)
        .run()
        .await?;
    Ok(Grant {
        operator,
        expertise: expertise.name,
    })
}

/// The operator with this expertise who has the fewest open chats. A tie
/// goes to the smaller account id, so two calls with the same load agree.
/// Nobody with the expertise means no routing.
pub async fn route(handle: &Handle, expertise: &str) -> Result<Option<String>> {
    let company_id = company::write_company(handle, None)?;
    route_in(handle, expertise, &company_id).await
}

pub(crate) async fn route_in(
    handle: &Handle,
    expertise: &str,
    company_id: &str,
) -> Result<Option<String>> {
    company::write_company(handle, Some(company_id))?;
    let key = xlarge_platform::i18n::fold_key(expertise.trim());
    if key.is_empty() {
        return Ok(None);
    }
    let (open, companies) = company::bound(handle);
    let mut found = handle
        .company_read()
        .conn()
        .query(format!(
            "SELECT VALUE record::id(id) FROM livechat_expertise
             WHERE company = type::record('company', $company) AND name_key = $key {READ_AND} LIMIT 1"
        ))
        .bind(("company", company_id))
        .bind(("key", key))
        .bind(("xl_open", open))
        .bind(("xl_companies", companies.clone()))
        .await
        .map_err(AppError::from)?;
    let ids: Vec<String> = found.take(0).map_err(AppError::from)?;
    let Some(expertise_id) = ids.into_iter().next() else {
        return Ok(None);
    };
    let mut found = handle
        .company_read()
        .conn()
        .query(format!(
            "SELECT VALUE operator FROM livechat_operator_skill
             WHERE company = type::record('company', $company)
               AND expertise = type::record('livechat_expertise', $id) {READ_AND}"
        ))
        .bind(("company", company_id))
        .bind(("id", expertise_id))
        .bind(("xl_open", open))
        .bind(("xl_companies", companies))
        .await
        .map_err(AppError::from)?;
    let operators: Vec<String> = found.take(0).map_err(AppError::from)?;
    let mut best: Option<(i64, String)> = None;
    for operator in operators {
        let open = open_chats(handle, &operator, company_id).await?;
        best = Some(match best {
            None => (open, operator),
            Some((count, id)) if open < count || (open == count && operator < id) => {
                (open, operator)
            }
            Some(kept) => kept,
        });
    }
    Ok(best.map(|(_, id)| id))
}

async fn open_chats(handle: &Handle, operator: &str, company_id: &str) -> Result<i64> {
    company::write_company(handle, Some(company_id))?;
    let (open, companies) = company::bound(handle);
    let mut found = handle
        .conn()
        .query(format!(
            "RETURN array::len(SELECT VALUE id FROM livechat_conversation
             WHERE routed = $operator AND state = 'open'
               AND company = type::record('company', $company) {READ_AND})"
        ))
        .bind(("operator", operator.to_string()))
        .bind(("company", company_id))
        .bind(("xl_open", open))
        .bind(("xl_companies", companies))
        .await
        .map_err(AppError::from)?;
    let counts: Vec<i64> = found.take(0).map_err(AppError::from)?;
    Ok(counts.into_iter().next().unwrap_or(0))
}

/// The catalog row for a tag, created when an operator uses the name.
pub async fn ensure_tag(handle: &Handle, raw: &str) -> Result<String> {
    let company_id = company::write_company(handle, None)?;
    ensure_tag_in(handle, raw, &company_id).await
}

pub(crate) async fn ensure_tag_in(handle: &Handle, raw: &str, company_id: &str) -> Result<String> {
    company::write_company(handle, Some(company_id))?;
    let name = name_of(raw)?;
    let key = xlarge_platform::i18n::fold_key(&name);
    let (open, companies) = company::bound(handle);
    let mut found = handle
        .company_read()
        .conn()
        .query(format!(
            "SELECT VALUE name FROM livechat_tag
             WHERE company = type::record('company', $company) AND name_key = $key {READ_AND} LIMIT 1"
        ))
        .bind(("company", company_id))
        .bind(("key", key))
        .bind(("xl_open", open))
        .bind(("xl_companies", companies))
        .await
        .map_err(AppError::from)?;
    let existing: Vec<String> = found.take(0).map_err(AppError::from)?;
    if let Some(name) = existing.into_iter().next() {
        return Ok(name);
    }
    let id = ids::new_id();
    handle
        .guarded(
            "CREATE type::record('livechat_tag', $id) SET
                 company = type::record('company', $company), name = $name;",
        )
        .bind("id", id)
        .bind("company", company_id)
        .bind("name", name.clone())
        .run()
        .await?;
    Ok(name)
}
