//! An applicant's skills (spec 178): the candidate's answer, drawn from the
//! workspace's own skill catalogue in the employees module.

use surrealdb::types::SurrealValue;
use xlarge_platform::company::{self, READ_AND, READ_IN};
use xlarge_platform::context::Ctx;
use xlarge_platform::db::Handle;
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::wire::tidy;

use crate::model::{ApplicantSkill, NewApplicantSkill};

const FIELDS: &str = "record::id(id) AS id, record::id(applicant) AS applicant_id, \
     record::id(skill) AS skill_id, level, note, version";

#[derive(Debug, Clone, serde::Deserialize, SurrealValue)]
struct SkillRow {
    id: String,
    applicant_id: String,
    skill_id: String,
    level: i64,
    note: Option<String>,
    version: i64,
}

fn a_level(level: i64) -> Result<i64> {
    if (1..=5).contains(&level) {
        Ok(level)
    } else {
        Err(AppError::new("recruitment.bad_skill_level").on_field("level"))
    }
}

async fn an_applicant(handle: &Handle, named: &str) -> Result<crate::model::ApplicantRow> {
    let id = named.trim().trim_start_matches("applicant:");
    crate::hiring::applicant_row(handle, id).await
}

pub async fn of(handle: &Handle, applicant: &str) -> Result<Vec<ApplicantSkill>> {
    let (open, companies) = company::bound(handle);
    let mut found = handle
        .company_read()
        .conn()
        .query(format!(
            "SELECT {FIELDS} FROM applicant_skill
             WHERE applicant = type::record('applicant', $applicant) {READ_AND}
             ORDER BY skill_name"
        ))
        .bind((
            "applicant",
            applicant
                .trim()
                .trim_start_matches("applicant:")
                .to_string(),
        ))
        .bind(("xl_open", open))
        .bind(("xl_companies", companies))
        .await
        .map_err(AppError::from)?;
    let rows: Vec<SkillRow> = found.take(0).map_err(AppError::from)?;
    let mut out = Vec::new();
    for row in rows {
        let skill = xlarge_module_employees::published::skill_by_id(handle, &row.skill_id)
            .await?
            .ok_or_else(|| AppError::not_found("recruitment.no_such_skill"))?;
        out.push(ApplicantSkill {
            id: row.id,
            applicant_id: row.applicant_id,
            skill_id: row.skill_id,
            skill_code: skill.code,
            skill_name: skill.name,
            level: row.level,
            note: row.note,
            version: row.version,
        });
    }
    Ok(out)
}

pub async fn set(ctx: &Ctx, input: NewApplicantSkill) -> Result<ApplicantSkill> {
    let applicant = match tidy(input.applicant).or_else(|| tidy(input.id)) {
        Some(named) => an_applicant(ctx.handle(), &named).await?,
        None => {
            return Err(AppError::new("recruitment.say_which_applicant").on_field("applicant"));
        }
    };
    company::write_company(ctx.handle(), Some(&applicant.company))?;
    let named = tidy(input.skill).or_else(|| tidy(input.skill_code));
    let skill = match named {
        Some(code) => xlarge_module_employees::published::skill(ctx.handle(), &code)
            .await?
            .ok_or_else(|| {
                AppError::new("recruitment.no_such_skill")
                    .with("code", code)
                    .on_field("skill")
            })?,
        None => return Err(AppError::new("recruitment.no_such_skill").on_field("skill")),
    };
    let level = a_level(input.level)?;
    ctx.handle()
        .guarded(
            "UPSERT type::record('applicant_skill', string::concat($applicant, '-', $skill)) SET
                 company = type::record('company', $company),
                 applicant = type::record('applicant', $applicant),
                 skill = type::record('skill', $skill), level = $level,
                 note = $note ?? NONE, version = (version ?? 0) + 1;",
        )
        .bind("applicant", &applicant.id)
        .bind("company", &applicant.company)
        .bind("skill", &skill.id)
        .bind("level", level)
        .bind("note", tidy(input.note))
        .run()
        .await?;
    let rows = of(ctx.handle(), &applicant.id).await?;
    rows.into_iter()
        .find(|row| row.skill_id == skill.id)
        .ok_or_else(|| AppError::internal("action.bad_output"))
}

pub async fn remove(ctx: &Ctx, id: &str) -> Result<()> {
    let (open, companies) = company::bound(ctx.handle());
    ctx.handle()
        .company_read()
        .conn()
        .query(format!(
            "DELETE type::record('applicant_skill', $id) WHERE {READ_IN} RETURN BEFORE;"
        ))
        .bind((
            "id",
            id.trim().trim_start_matches("applicant_skill:").to_string(),
        ))
        .bind(("xl_open", open))
        .bind(("xl_companies", companies))
        .await
        .map_err(AppError::from)?
        .check()
        .map_err(AppError::from)?;
    Ok(())
}
