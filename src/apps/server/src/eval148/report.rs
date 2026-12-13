//! What a run leaves behind: each answer, its cost, the report and its scoreboard row.

use super::*;

/// A guard refusal, as the harness reports it: the incident's kind and the
/// matched span's class, never the value that matched.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Refusal {
    pub kind: String,
    pub class: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool: Option<String>,
    /// Which part of the request the value overlapped: the person's words,
    /// the model's own calls, a told line, the history. Never the value.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
}

/// The tokens one question spent, and what they cost, in millionths of a US
/// dollar. An amount is an integer here, as everywhere in the product: a float
/// cannot hold a cent.
#[derive(Debug, Clone, Copy, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Spent {
    pub tokens_in: u64,
    pub tokens_out: u64,
    pub cost_micros: u64,
}

/// The price of a million tokens each way, in millionths of a US dollar. The
/// two models the scoreboard measures: `beam-free` is free on the company's
/// account; the fallback uses the provider's paid rate and a missing name uses
/// the same. The number is an estimate, for the budget and the scoreboard.
pub fn prices(model: &str) -> (u64, u64) {
    match model {
        "beam-free" => (0, 0),
        // $0.30 and $1.20 a million tokens.
        _ => (300_000, 1_200_000),
    }
}

impl Spent {
    pub(super) fn of(model: &str, tokens_in: u64, tokens_out: u64) -> Self {
        let (in_rate, out_rate) = prices(model);
        Self {
            tokens_in,
            tokens_out,
            cost_micros: tokens_in
                .saturating_mul(in_rate)
                .saturating_add(tokens_out.saturating_mul(out_rate))
                / 1_000_000,
        }
    }

    /// The cost as a decimal string with four places, for the report.
    pub fn usd(&self) -> String {
        format!(
            "{}.{:04}",
            self.cost_micros / 1_000_000,
            (self.cost_micros % 1_000_000) / 100
        )
    }
}

/// A dollar amount the command was given, in millionths of a dollar. No float:
/// `0.1` is not a number a float can hold, and this one decides a budget.
pub fn micros(text: &str) -> Result<u64> {
    let text = text.trim();
    let (whole, fraction) = text.split_once('.').unwrap_or((text, ""));
    let digits = |part: &str| part.chars().all(|ch| ch.is_ascii_digit());
    if whole.is_empty() || !digits(whole) || !digits(fraction) || fraction.len() > 6 {
        return Err(AppError::new("eval.bad_budget").with("given", text));
    }
    let whole: u64 = whole
        .parse()
        .map_err(|_| AppError::new("eval.bad_budget").with("given", text))?;
    let mut fraction = fraction.to_string();
    while fraction.len() < 6 {
        fraction.push('0');
    }
    let fraction: u64 = fraction
        .parse()
        .map_err(|_| AppError::new("eval.bad_budget").with("given", text))?;
    whole
        .checked_mul(1_000_000)
        .and_then(|whole| whole.checked_add(fraction))
        .ok_or_else(|| AppError::new("eval.bad_budget").with("given", text))
}

/// What became of one question.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Answered {
    pub id: String,
    pub kind: String,
    pub lang: String,
    pub question: String,
    pub expected_tool: String,
    pub accept_tools: Vec<String>,
    pub called: Vec<String>,
    /// Every tool call this question made, in order: its step, name, and `ok`
    /// or the refusal's code (spec 148, test 3).
    pub steps: Vec<StepTrace>,
    /// How many tool calls the question made.
    pub step_count: usize,
    /// What each provider call took and what came back, in order.
    pub calls: Vec<CallTrace>,
    /// How long the whole question took, including every round.
    pub millis: u64,
    pub tool_ok: bool,
    pub conditions_ok: bool,
    pub rows_ok: bool,
    pub finished: bool,
    pub refusal_ok: bool,
    /// Which of `tool`, `conditions`, `rows` and `finished` failed, so a
    /// person reading the report does not have to work it out from four flags.
    pub failed: Vec<String>,
    /// A condition difference that did not fail: the expected rows and the
    /// screen's rows were equal under the expected source (spec 148, test 3).
    pub conditions_differed: bool,
    /// The conditions the fixture expected, and the ones the model gave, kept
    /// for every report answer so a wrong one can be told apart from a lucky
    /// one (spec 148, test 3).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expected_conditions: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub got_conditions: Option<Value>,
    /// All the checks that apply to this question passed.
    pub right: bool,
    pub spent: Spent,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub words: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub refusal: Option<Refusal>,
    /// The model's own words, with what each reference in them stands for,
    /// resolved for the person's screen. Words stay as they came (spec 148,
    /// test 3).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub labels: Option<BTreeMap<String, turn::ReferenceLabel>>,
}

/// The whole run, as the JSON file and the scoreboard keep it.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub model: String,
    pub url: String,
    pub date: String,
    pub price_in_micros_per_million: u64,
    pub price_out_micros_per_million: u64,
    pub questions: usize,
    pub asked: usize,
    pub right: usize,
    /// Tenths of a percent: 853 is 85.3%, an integer because a share is not a
    /// quantity a float should hold.
    pub percent_tenths: u32,
    pub turkish_questions: usize,
    pub turkish_right: usize,
    pub turkish_percent_tenths: u32,
    pub english_questions: usize,
    pub english_right: usize,
    pub english_percent_tenths: u32,
    pub by_kind: BTreeMap<String, Tally>,
    pub by_tool: BTreeMap<String, Tally>,
    pub spent: Spent,
    /// The median input tokens of one request across the run's calls, as the
    /// provider counted them: the size of the system prompt and tool list.
    pub median_input_tokens: u64,
    /// The tool list as the wire carried it: how many tools, and their bytes.
    pub tool_count: usize,
    pub tool_bytes: usize,
    pub budget_micros: Option<u64>,
    pub stopped_by_budget: bool,
    /// Five asks in a row failed at the provider: the run stopped instead of
    /// spending the rest of the set on the same failure.
    pub stopped_by_failures: bool,
    /// Why calls failed, by the error's type and its HTTP status: shape only,
    /// never a provider's words.
    pub failures: Vec<Failure>,
    /// A seeded value that left for the model, folded as the guard folds it.
    /// One is a failed run.
    pub canary_leaks: Vec<String>,
    pub answers: Vec<Answered>,
}

/// One kind of failure and the HTTP status it carried, if any, with how many
/// asks it stopped. `kind` is our own type (`http`, `provider`, `timeout`, a
/// product code), never the provider's message.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Failure {
    pub kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status: Option<u16>,
    pub count: usize,
}

impl Failure {
    /// The failure of one error, and whether it happened at the provider.
    pub(super) fn of(err: &AppError) -> (Self, bool) {
        let at_provider = matches!(
            err.code.as_str(),
            "agents.provider_failed"
                | "agents.company_unavailable"
                | "agents.company_timeout"
                | "agents.company_over_limit"
        );
        let kind = if err.code == "agents.provider_failed" {
            err.params
                .get("kind")
                .cloned()
                .unwrap_or_else(|| "provider".into())
        } else if let Some(rest) = err.code.strip_prefix("agents.company_") {
            // The ladder restates a provider's failure under its own code;
            // the kind it carried is the provider's error type.
            err.params
                .get("kind")
                .cloned()
                .unwrap_or_else(|| rest.to_string())
        } else if err.code == guard::REFUSED {
            "refused".to_string()
        } else {
            err.code.clone()
        };
        let status = err
            .params
            .get("status")
            .and_then(|status| status.parse::<u16>().ok());
        (
            Self {
                kind,
                status,
                count: 0,
            },
            at_provider,
        )
    }
}

impl Report {
    /// Why calls failed, as one line the command prints: kinds and statuses,
    /// counts, and none of the provider's words.
    pub fn failures_text(&self) -> String {
        self.failures
            .iter()
            .map(|failure| match failure.status {
                Some(status) => format!("{} {} x{}", failure.kind, status, failure.count),
                None => format!("{} x{}", failure.kind, failure.count),
            })
            .collect::<Vec<_>>()
            .join(", ")
    }
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Tally {
    pub asked: usize,
    pub right: usize,
    pub percent_tenths: u32,
}

impl Tally {
    pub(super) fn add(&mut self, right: bool) {
        self.asked += 1;
        if right {
            self.right += 1;
        }
        self.percent_tenths = percent(self.right, self.asked);
    }
}

pub(super) fn percent(right: usize, asked: usize) -> u32 {
    if asked == 0 {
        return 0;
    }
    let tenths = (right as u64 * 1000).saturating_add((asked as u64) / 2) / asked as u64;
    u32::try_from(tenths).unwrap_or(u32::MAX)
}

/// The scoreboard row for a report, appended by the command.
pub fn scoreboard_row(report: &Report) -> String {
    format!(
        "| {} | {} | {} | {}% ({}/{}) | {}% ({}/{}) | {}% ({}/{}) | {} |\n",
        report.model,
        report.date,
        report.asked,
        share(report.turkish_percent_tenths),
        report.turkish_right,
        report.turkish_questions,
        share(report.english_percent_tenths),
        report.english_right,
        report.english_questions,
        share(report.percent_tenths),
        report.right,
        report.asked,
        report.spent.usd()
    )
}

/// The file this run writes. Two runs on the same day used to choose the same
/// `148-<model>-<date>.json`, so the later one erased the earlier report. A
/// taken name gains `-run2`, `-run3`, ... after the date: both runs stay on
/// disk, the model and the date stay in the name, and the reader that lists
/// `148-*.json` still finds every run to compare.
pub fn out_file(base: &Path) -> PathBuf {
    if !base.exists() {
        return base.to_path_buf();
    }
    let parent = base.parent().unwrap_or_else(|| Path::new(""));
    let stem = base
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or("148");
    let extension = base.extension().and_then(|extension| extension.to_str());
    let mut run = 2;
    loop {
        let name = match extension {
            Some(extension) => format!("{stem}-run{run}.{extension}"),
            None => format!("{stem}-run{run}"),
        };
        let candidate = parent.join(name);
        if !candidate.exists() {
            return candidate;
        }
        run += 1;
    }
}

/// Tenths of a percent as a person reads it (`853` is `85.3`).
pub fn scoreboard_share(tenths: u32) -> String {
    format!("{}.{}", tenths / 10, tenths % 10)
}

fn share(tenths: u32) -> String {
    scoreboard_share(tenths)
}
