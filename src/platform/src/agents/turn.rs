//! One request in words, carried out by a model choosing tools (spec 033).
//!
//! The model never reaches for data (ADR 0007): it asks for a tool, the tool
//! is an action of the registry called as the person the agent acts for, and
//! what the tool answered goes to the person's screen. What goes back to the
//! model is decided here, once, by the workspace's level:
//!
//! - **blind**, the default: that it was done, with a reference (`@k3v9qa.1`)
//!   that stands for the record it answered, and how many records it answered
//!   — never a value. The model may hand the reference back where a tool asks
//!   for that record's id; the server puts the id in, and the model never sees
//!   it.
//! - **masked**: what the tool answered, with every field a read policy guards
//!   and every field the action calls personal (spec 030) masked.
//! - **full**: what the tool answered. Secrets are taken out at every level.
//!
//! A reference (the company's four conditions, 2026-10-06) holds
//! only in the run that made it: its tag is drawn for the run, so another
//! run's, an old one's and a made-up one are refused. It is a counter, never
//! the id or anything worked out from it, and it is in no log line and no
//! chain entry: the chain holds what the action was given, the id. It is
//! resolved again at every use with the person's authority, as the registry
//! holds it then, so it leads to nothing the person may not read. And an
//! action that asks to be confirmed is never taken by the model, reference or
//! not: it is put in front of the person, with the record the reference stood
//! for, and the model is told it waits for them.

use std::collections::{BTreeMap, BTreeSet};
use std::time::Instant;

use serde::Serialize;

use super::provider::{Asked, Call, Provider, Reply, Said, Tool};
use super::{Level, Model, guard, redact};
use crate::context::Ctx;
use crate::error::{AppError, Result};
use crate::lending::Lent;
use crate::registry::{ActionDef, Registry};

/// How many times one request may go back to the model. A model that keeps
/// asking for tools is stopped, and the person is shown what it did.
pub const MOST_TURNS: usize = 12;

/// The most tool calls one ask may make unless the server says otherwise
/// (`XLARGE_AGENT_MAX_STEPS`, default 8): a model that loops is stopped with
/// the surface it drew still on the person's screen.
pub const DEFAULT_MAX_STEPS: usize = 8;

static MAX_STEPS: std::sync::OnceLock<usize> = std::sync::OnceLock::new();

/// The most tool calls one ask may make. The server sets it once at boot from
/// `XLARGE_AGENT_MAX_STEPS`; a test or a binary that never does gets eight.
pub fn set_max_steps(steps: usize) {
    let _ = MAX_STEPS.set(steps.max(1));
}

pub fn max_steps() -> usize {
    *MAX_STEPS.get().unwrap_or(&DEFAULT_MAX_STEPS)
}

/// The tool list one person is offered on the first request of a turn
/// (spec 148, test 3; spec 193): `report.run`, `screen.open`, and
/// `tools.load`. Action tools arrive on a later request of the same turn,
/// after `tools.load` names their module.
pub fn tools_for(registry: &Registry, agent: &Ctx, set: &crate::lending::Rights) -> Vec<Tool> {
    tools_for_loaded(registry, agent, set, &BTreeSet::new())
}

/// The same list once `loaded` modules are in for this turn (spec 193).
///
/// The filter is unchanged: the lending's actions, `authorize`, and
/// `answers_records` (so a manifest's `not_a_tool` stays out). `report.run`
/// is always first when the lending names it, with only the loaded modules'
/// sources. `screen.open` and `tools.load` follow. Loaded action tools come
/// last, by name. `report.run` is not listed again with them.
pub fn tools_for_loaded(
    registry: &Registry,
    agent: &Ctx,
    set: &crate::lending::Rights,
    loaded: &BTreeSet<String>,
) -> Vec<Tool> {
    let offered = offered(registry, agent, set);
    let mut tools = Vec::new();
    if let Some(def) = offered
        .iter()
        .find(|def| def.name == crate::report_run::NAME)
    {
        let tool = match crate::report_run::tool_loaded(
            agent.role(),
            &|action| agent.may_use(action),
            loaded,
        ) {
            Ok((summary, input)) => Tool {
                name: def.name.to_string(),
                summary,
                input,
            },
            Err(_) => Tool {
                name: def.name.to_string(),
                summary: def.summary.to_string(),
                input: serde_json::json!({ "type": "object" }),
            },
        };
        tools.push(tool);
    }
    tools.push(super::open::tool(registry, agent));
    tools.push(super::load::tool(&module_lines(&offered)));
    let mut actions: Vec<Tool> = offered
        .iter()
        .filter(|def| def.name != crate::report_run::NAME)
        .filter(|def| loaded.contains(crate::entitlement::module_of(def.name)))
        .map(|def| Tool {
            name: def.name.to_string(),
            summary: def.summary.to_string(),
            input: serde_json::json!({ "type": "object" }),
        })
        .collect();
    actions.sort_by(|left, right| left.name.cmp(&right.name));
    tools.extend(actions);
    tools
}

/// The actions this lending lets this person call, less `not_a_tool`.
fn offered<'a>(
    registry: &'a Registry,
    agent: &Ctx,
    set: &crate::lending::Rights,
) -> Vec<&'a ActionDef> {
    set.actions
        .iter()
        .filter_map(|name| registry.authorize(agent, name).ok())
        .filter(|def| registry.answers_records(def.name))
        .collect()
}

/// One line per module those actions belong to, in module order.
fn module_lines(offered: &[&ActionDef]) -> BTreeMap<String, String> {
    let mut lines = BTreeMap::new();
    for def in offered {
        let module = crate::entitlement::module_of(def.name);
        lines
            .entry(module.to_string())
            .or_insert_with(|| super::load::line(module));
    }
    lines
}

/// The tool list is this build's own text. Exempt every byte of it.
fn allow_tools(run: &guard::Run, tools: &[Tool]) {
    for tool in tools {
        run.allow(&tool.name);
        run.allow(&tool.summary);
        run.allow(&tool.input.to_string());
    }
}

/// `tools.load`: not an action. On success the names join `loaded` and the
/// next request of this turn offers those modules. A refusal loads nothing.
fn apply_load(
    registry: &Registry,
    agent: &Ctx,
    set: &crate::lending::Rights,
    loaded: &mut BTreeSet<String>,
    run: &guard::Run,
    call: &Call,
) -> (Step, serde_json::Value, bool) {
    let allowed = offered(registry, agent, set)
        .into_iter()
        .map(|def| crate::entitlement::module_of(def.name).to_string())
        .collect();
    let input = crate::registry::redact(call.input.clone());
    match super::load::take(&allowed, loaded, &call.input) {
        Ok(names) => {
            for name in &names {
                loaded.insert(name.clone());
                run.allow(name);
            }
            let told = serde_json::json!({ "loaded": names });
            // The acknowledgement names modules, which are product words.
            // It is not a workspace value, so it is not recorded.
            run.allow(&told.to_string());
            let step = Step {
                action: super::load::NAME.to_string(),
                input,
                outcome: Outcome::Done {
                    answer: told.clone(),
                },
                record: None,
                open: None,
                panels: Vec::new(),
                guide: None,
            };
            (step, told, true)
        }
        Err(err) => {
            let step = Step {
                action: super::load::NAME.to_string(),
                input,
                outcome: Outcome::Refused {
                    code: err.code.clone(),
                },
                record: None,
                open: None,
                panels: Vec::new(),
                guide: None,
            };
            (step, refused(run, &err), false)
        }
    }
}

/// The most of one tool's answer a model is told, as JSON text. More is not
/// cut in half, which would hand a model something that is not what the tool
/// said: it is told the answer was too large.
pub const MOST_TOLD: usize = 16 * 1024;

/// The action name of the card that asks the person which record they meant
/// (spec 148, part C). Not a tool: no model is called while it waits.
pub const CHOOSE: &str = "agents.choose";

/// What stands where a field the model may not see was.
pub const MASKED: &str = "[masked]";

pub const SHOWN: &str = "You act for one person in a business's records. Do what they ask by \
calling the tools, one step at a time, and stop when it is done. You are shown what each \
tool answers, with a reference such as @k3v9qa.1 for it; a field shown as [masked] is \
withheld from you. When something needs the person, say so in one sentence and stop.";

/// How the workspace's model may be shown its records, now: what its owner
/// set, and blind whatever was set if a cloud model is at *full* with no
/// consent on record. The database refuses that row; this refuses it again,
/// where it would matter.
pub fn level_of(model: &Model) -> Level {
    match Level::parse(&model.level) {
        Ok(Level::Full) if model.place == "cloud" && model.consent.is_none() => Level::Blind,
        Ok(level) => level,
        Err(_) => Level::Blind,
    }
}

/// What came of one tool the model asked for, as the person is shown it.
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "outcome", rename_all = "camelCase")]
pub enum Outcome {
    /// Done, with what it answered.
    Done { answer: serde_json::Value },
    /// Refused, with the code a screen puts in words.
    Refused { code: String },
    /// An action that asks to be confirmed: not taken, left for the person.
    Waiting,
    /// Several records have the name the person used. The model has not been
    /// called; the person chooses one, and the next ask names it (spec 148,
    /// part C). The card shows a display name and a kind, nothing else.
    Choosing {
        candidates: Vec<super::redact::Candidate>,
    },
}

/// One tool the model asked for: which action, what it was given once the
/// references were put in, and what came of it.
#[derive(Debug, Clone, Serialize)]
pub struct Step {
    pub action: String,
    pub input: serde_json::Value,
    #[serde(flatten)]
    pub outcome: Outcome,
    /// The record a write made or changed, when its module says what it is
    /// about (spec 008): what the person's screen links to.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub record: Option<Made>,
    /// The screen the product opened for the person (spec 150). Absent on
    /// every other step, and absent when several panels opened: those are
    /// `panels`. The model is not told this.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub open: Option<super::open::ForThePerson>,
    /// Two or three screens one `screen.open` drew (spec 150, part C).
    /// Empty on a single screen and on every other step.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub panels: Vec<super::open::ForThePerson>,
    /// A written guide the product started (spec 150, part D). The model is
    /// told the id and the step count, not these steps.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub guide: Option<super::guide::Shown>,
}

/// A record a step made or changed: its kind and its id.
#[derive(Debug, Clone, Serialize)]
pub struct Made {
    pub kind: String,
    pub id: String,
}

/// Exactly what one ask sent a model (spec 148, part F): the person's words
/// after part C, every tool the model called with what it was given, what it
/// was told each answered, and the tool list by name alone. Kept with the
/// conversation for thirty days and shown only to the person who asked.
#[derive(Debug, Clone, PartialEq, Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SentRecord {
    /// The product prompt's version and the language it was written for
    /// (spec 148, part G), so an answer can say what the model was told.
    pub prompt: PromptUsed,
    /// Every person message the model read, the current ask last.
    pub words: Vec<String>,
    /// The tools offered, by name; never their descriptions.
    pub tools: Vec<String>,
    /// Each call the model made, in the order it made them.
    pub calls: Vec<SentCall>,
}

/// One tool call and the line the model was told for it.
#[derive(Debug, Clone, PartialEq, Serialize, serde::Deserialize)]
pub struct SentCall {
    pub tool: String,
    pub input: serde_json::Value,
    pub told: serde_json::Value,
}

/// Which product prompt a turn sent: its version and language (spec 148, part
/// G). Never the text itself: that is in the repository.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, serde::Deserialize)]
pub struct PromptUsed {
    pub version: String,
    pub language: String,
}

impl SentRecord {
    /// Read what an [`Asked`] carries, as a model sees it: the person's
    /// messages, the tool names, and each call paired with its answer.
    fn of(asked: &Asked, prompt: PromptUsed) -> Self {
        let words = asked
            .said
            .iter()
            .filter_map(|said| match said {
                Said::Person { words } => Some(words.clone()),
                _ => None,
            })
            .collect();
        let tools = asked.tools.iter().map(|tool| tool.name.clone()).collect();
        let mut waiting: Vec<Call> = Vec::new();
        let mut calls = Vec::new();
        for said in &asked.said {
            match said {
                Said::Model { calls: asked, .. } => waiting.extend(asked.iter().cloned()),
                Said::Tool { call, told } => {
                    if let Some(at) = waiting.iter().position(|one| &one.id == call) {
                        let one = waiting.remove(at);
                        calls.push(SentCall {
                            tool: one.tool,
                            input: one.input,
                            told: told.clone(),
                        });
                    }
                }
                _ => {}
            }
        }
        Self {
            prompt,
            words,
            tools,
            calls,
        }
    }
}

/// What a request in words came to.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Answered {
    /// The model's last words, for the person.
    pub words: Option<String>,
    pub steps: Vec<Step>,
    /// Why the run stopped before the model was done, when it did: the model
    /// was still asking for tools after `MOST_TURNS` (`agent.too_many_turns`),
    /// or the lending ended under it (`agent.lending_ended`).
    pub stopped: Option<String>,
    /// The conversation this run was kept in (spec 095), when it was kept.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub conversation: Option<String>,
    /// The person's words after part C, exactly as the model was sent them
    /// (spec 148): the conversation keeps this, not the spelling with names
    /// and numbers in it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sent: Option<String>,
    /// The whole of what the model was sent for this ask (spec 148, part F).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sent_record: Option<SentRecord>,
    /// What each reference in the model's words stands for, resolved for the
    /// person: a result set's title and count, a record's display name, or the
    /// value a pattern stood for. The screen draws it in place of `@r1`,
    /// `@n1`, `@p1` and an answer's `@tag.1`; it is never sent back to a model.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub labels: Option<BTreeMap<String, ReferenceLabel>>,
}

/// One reference in the model's words, as the person may read it. Never a
/// value a model may see: the server resolves it for the person's screen.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum ReferenceLabel {
    /// A report's result set: its title's dictionary code and row count.
    ResultSet { title: String, count: usize },
    /// A record the person named: its display name.
    Record { name: String },
    /// A pattern the person wrote: the value itself.
    Value { value: String },
    /// A tool's answer that was not a result set: the action and its count.
    Answer { action: String, count: usize },
}

/// Carry out one request in words, under the person's lending of `rights`.
///
/// Nothing is called, the provider included, unless the workspace has a model
/// and the person has lent this set. Every tool is an action called through
/// the registry as the person, holding the lending, so the chain names the
/// person, that an agent acted and the lending it spent; the model is sent
/// the set's actions the person may call, and the registry refuses the rest.
pub async fn ask(
    registry: &Registry,
    ctx: &Ctx,
    provider: &dyn Provider,
    words: &str,
    rights: &str,
) -> Result<Answered> {
    ask_after(registry, ctx, provider, words, rights, Before::default()).await
}

/// What a run carries from before it (spec 095): the earlier words of the
/// conversation it continues, and what the workspace adds to the product's
/// instructions.
#[derive(Debug, Clone, Default)]
pub struct Before {
    pub said: Vec<Said>,
    pub workspace: Option<String>,
    /// The records the person chose when a name had several matches (spec 148,
    /// part C). Their ids, from the card the last ask returned.
    pub choices: Vec<String>,
    /// The language the person reads the product in (`tr`, `en`, `de`), for
    /// the product prompt (spec 148, part G). None is English, the product's
    /// own code language.
    pub language: Option<String>,
}

/// The level a run is shown at, now: what `ask` will run under, for the
/// conversation to record beside the model's words.
pub async fn level_now(ctx: &Ctx) -> Result<Level> {
    let model = super::effective_model(ctx.handle())
        .await?
        .ok_or_else(|| AppError::new("agents.no_model"))?;
    Ok(level_of(&model))
}

/// `ask`, after the person chose one of several records with the same name:
/// the same words, with the chosen record and no new card.
pub async fn ask_choosing(
    registry: &Registry,
    ctx: &Ctx,
    provider: &dyn Provider,
    words: &str,
    rights: &str,
    choices: Vec<String>,
) -> Result<Answered> {
    ask_after(
        registry,
        ctx,
        provider,
        words,
        rights,
        Before {
            choices,
            ..Before::default()
        },
    )
    .await
}

/// `ask`, continuing a conversation: its earlier words are sent first, and
/// the workspace's instructions after the product's own.
pub async fn ask_after(
    registry: &Registry,
    ctx: &Ctx,
    provider: &dyn Provider,
    words: &str,
    rights: &str,
    before: Before,
) -> Result<Answered> {
    // A person asks; an agent, a key or the MCP door's session does not ask
    // another agent.
    if ctx.principal().kind != "person" {
        return Err(AppError::forbidden("agent.person_only"));
    }
    // Held until the turn ends, including the wait on the model. A turn in
    // flight is not an idle workspace (spec 154).
    let _busy = ctx.handle().stay();
    let model = super::effective_model(ctx.handle())
        .await?
        .ok_or_else(|| AppError::new("agents.no_model"))?;
    let level = level_of(&model);
    // The guard's run: on the company's model every check always runs, and
    // on a workspace's own model at blind too. At masked and full the tool
    // answers that level shows by design are exempt (spec 148, part H).
    let company = super::company::available(ctx.handle()).await?;
    let run = guard::Run::start(ctx.handle(), level, company, ctx.now()).await?;
    let set = registry.rights(rights).ok_or_else(|| {
        AppError::new("agent.no_such_rights")
            .with("rights", rights)
            .on_field("rights")
    })?;
    let lending = crate::lending::live(ctx, rights)
        .await?
        .ok_or_else(|| AppError::forbidden("agent.not_lent").with("rights", rights))?;
    let agent = ctx.lent_to_an_agent(Lent {
        id: lending.id,
        rights: rights.to_string(),
    });
    // Loaded modules are this ask's. The next ask starts from the three tools.
    let mut loaded = BTreeSet::new();
    let tools = tools_for_loaded(registry, &agent, set, &loaded);
    // The tool list is this build's own text, never a workspace's value. The
    // provider's wire exempts it too; saying it here keeps a scripted or
    // in-process provider's run honest about what it was allowed to see.
    allow_tools(&run, &tools);
    // Part C: the person's words, and the earlier words of the conversation,
    // become references before any model is called (spec 148). One reference
    // table for the whole run: a tool given @n1 gets the record with the
    // person's authority, exactly as it gets one for a tool's own answer.
    let mut references = References::for_a_run();
    let mut said = before.said;
    for turn in &mut said {
        let Said::Person { words } = turn else {
            continue;
        };
        match redact::rewrite(run.known_names(), words, &before.choices, &mut references) {
            redact::Rewrite::Words(rewritten) => *words = rewritten,
            redact::Rewrite::Choose(candidates) => {
                return Ok(Answered {
                    words: None,
                    steps: vec![choosing(candidates)],
                    stopped: None,
                    conversation: None,
                    sent: None,
                    sent_record: None,
                    labels: None,
                });
            }
        }
    }
    let sent = match redact::rewrite(run.known_names(), words, &before.choices, &mut references) {
        redact::Rewrite::Words(words) => words,
        redact::Rewrite::Choose(candidates) => {
            return Ok(Answered {
                words: None,
                steps: vec![choosing(candidates)],
                stopped: None,
                conversation: None,
                sent: None,
                sent_record: None,
                labels: None,
            });
        }
    };
    said.push(Said::Person {
        words: sent.clone(),
    });
    // The person's own words (after part C) are already the model's: a tool
    // answer that repeats one is not a value the model learned from the tool.
    run.seen(&sent);
    // Earlier turns are history: not an exemption, but a refusal can say the
    // value overlapped them.
    for turn in &said {
        match turn {
            Said::Person { words } => run.history(words),
            Said::Model {
                words: Some(words), ..
            } => run.history(words),
            Said::Tool { told, .. } => run.told(told),
            _ => {}
        }
    }
    let language = before.language.as_deref().unwrap_or("en");
    let spoken = super::prompt::of(level, language);
    let prompt_used = PromptUsed {
        version: spoken.version.to_string(),
        language: spoken.language.to_string(),
    };
    let mut asked = Asked {
        instructions: spoken.text,
        workspace: before.workspace,
        tools,
        said,
        guard: Some(run.clone()),
    };
    let mut steps = Vec::new();
    // One screen.open per ask (spec 150). A second call, even on a later
    // turn of the same ask, is refused and the first result stays.
    let mut opened = false;
    let mut sent_record = None;
    let max_steps = max_steps();
    // The same call with the same input failing twice ends the ask: retrying
    // a refusal that cannot change spends the person's time and money, and a
    // model that cannot tell why will keep trying (spec 148, test 3).
    let mut failed: BTreeMap<(String, String), usize> = BTreeMap::new();
    let mut stopped: Option<String> = None;
    'turns: for _ in 0..MOST_TURNS {
        // What this call carries, exactly: the same value the provider is
        // handed below. Part F keeps it for the person, never the wire's
        // private shape.
        sent_record = Some(SentRecord::of(&asked, prompt_used.clone()));
        let reply = match called(provider, &asked).await {
            Ok(reply) => reply,
            // A refusal names the tools already called, so the harness can say
            // what the ask reached before it stopped. Action names are the
            // product's, never a workspace value.
            Err(mut err) => {
                if !steps.is_empty() {
                    err.params.insert(
                        "called".into(),
                        steps
                            .iter()
                            .map(|step: &Step| step.action.as_str())
                            .collect::<Vec<_>>()
                            .join(","),
                    );
                }
                return Err(err);
            }
        };
        if let Some(words) = &reply.words {
            run.history(words);
        }
        if reply.calls.is_empty() {
            return Ok(Answered {
                words: reply.words,
                steps,
                stopped: None,
                conversation: None,
                sent: Some(sent),
                sent_record,
                labels: Some(references.labels()),
            });
        }
        // The model may answer in words after the last tool it was allowed:
        // only a further call ends the ask. What it drew stays on the screen.
        if steps.len() >= max_steps {
            stopped = Some("agent.too_many_steps".into());
            break;
        }
        for call in &reply.calls {
            // The call's id is the provider's own text, echoed on the next
            // request. Exempt it only when it has a provider id's shape and is
            // not a recorded tool value or a display name; an arbitrary string
            // a model put there is not an exemption.
            run.allow_call_id(&call.id);
            run.seen_call(&call.input.to_string());
        }
        asked.said.push(Said::Model {
            words: reply.words.clone(),
            calls: reply.calls.clone(),
        });
        for call in reply.calls {
            if steps.len() >= max_steps {
                stopped = Some("agent.too_many_steps".into());
                break 'turns;
            }
            // The lending first, live: one taken back or ended stops the run
            // here, before a reference is put back or anything is called.
            if let Err(err) = still_lent(&agent).await {
                stopped = Some(err.code);
                break 'turns;
            }
            let refused_call = call.tool.clone();
            let refused_input = serde_json::to_string(&call.input).unwrap_or_default();
            // `tools.load` is not an action. A success rebuilds the list for
            // the next request of this turn; a refusal loads nothing.
            let (step, told, refresh) = if call.tool == super::load::NAME {
                let (step, told, refresh) =
                    apply_load(registry, &agent, set, &mut loaded, &run, &call);
                (Some(step), told, refresh)
            } else {
                let (step, told) = one_tool(
                    registry,
                    &agent,
                    level,
                    &mut references,
                    &run,
                    &call,
                    &mut opened,
                    words,
                )
                .await;
                (step, told, false)
            };
            let refused = told.get("refused").is_some();
            if let Some(step) = step {
                steps.push(step);
            }
            run.told(&told);
            asked.said.push(Said::Tool {
                call: call.id,
                told,
            });
            if refresh {
                asked.tools = tools_for_loaded(registry, &agent, set, &loaded);
                allow_tools(&run, &asked.tools);
            }
            if refused {
                let seen = failed
                    .entry((refused_call, refused_input))
                    .or_insert(0usize);
                *seen += 1;
                if *seen >= 2 {
                    stopped = Some("agent.repeated_failure".into());
                    break 'turns;
                }
            }
        }
    }
    let code = stopped.unwrap_or_else(|| "agent.too_many_turns".into());
    tracing::warn!(
        steps = steps.len(),
        code,
        "a model was still asking for tools and was stopped"
    );
    Ok(Answered {
        words: None,
        steps,
        stopped: Some(code),
        conversation: None,
        sent: Some(sent),
        sent_record,
        labels: Some(references.labels()),
    })
}

/// The card that asks the person which record they meant (spec 148, part C):
/// a step in the answer, as a confirm is, and no model was called.
fn choosing(candidates: Vec<redact::Candidate>) -> Step {
    Step {
        action: CHOOSE.to_string(),
        input: serde_json::json!({}),
        outcome: Outcome::Choosing { candidates },
        record: None,
        open: None,
        panels: Vec::new(),
        guide: None,
    }
}

async fn still_lent(agent: &Ctx) -> Result<()> {
    let lendings = &agent.principal().lendings;
    if lendings.is_empty() {
        return Err(AppError::forbidden("agent.not_lent"));
    }
    for lent in lendings {
        crate::lending::still_lent(agent, lent).await?;
    }
    Ok(())
}

/// One call to the provider, logged by its shape: how long, how many tokens
/// each way, how it ended. Never the words of either side.
async fn called(provider: &dyn Provider, asked: &Asked) -> Result<Reply> {
    let started = Instant::now();
    let reply = provider.reply(asked).await;
    let millis = started.elapsed().as_millis() as u64;
    match &reply {
        Ok(reply) => tracing::info!(
            millis,
            tokens_in = reply.tokens_in,
            tokens_out = reply.tokens_out,
            tools = reply.calls.len(),
            outcome = "answered",
            "a model was called"
        ),
        Err(err) => tracing::warn!(
            millis,
            outcome = "failed",
            code = err.code,
            "a model was called"
        ),
    }
    reply
}

/// One tool the model asked for: the step for the person, if anything was
/// asked of the registry, and what the model is told.
///
/// `words` are the person's, before a name became a reference. A draft is
/// judged against them. They are not put on the model's wire.
#[allow(clippy::too_many_arguments)]
async fn one_tool(
    registry: &Registry,
    agent: &Ctx,
    level: Level,
    references: &mut References,
    run: &guard::Run,
    call: &Call,
    opened: &mut bool,
    words: &str,
) -> (Option<Step>, serde_json::Value) {
    // Not an action: the person's screens, checked without the lending
    // (spec 150). A second one in this ask is refused inside.
    if call.tool == super::open::NAME {
        return super::open::perform(registry, agent, references, run, call, opened, words);
    }
    // Asked of the registry before anything else, as every call is: an action
    // the lending does not name, or one the person may not call, is refused
    // here, and the person is shown that the model asked for it.
    let def = match registry.authorize(agent, &call.tool) {
        Ok(def) => def,
        Err(err) => {
            let step = Step {
                action: call.tool.clone(),
                input: crate::registry::redact(call.input.clone()),
                outcome: Outcome::Refused {
                    code: err.code.clone(),
                },
                record: None,
                open: None,
                panels: Vec::new(),
                guide: None,
            };
            return (Some(step), refused(run, &err));
        }
    };
    let input = match references.put_in(call.input.clone(), &|action| {
        registry.authorize(agent, action).map(|_| ())
    }) {
        Ok(input) => input,
        Err(err) => return (None, refused(run, &err)),
    };
    let shown_input = crate::registry::redact(input.clone());
    // A gated write (spec 211 §3) waits for the person as a confirm does: the
    // person is here and runs it from their own session. The registry would
    // keep it as a proposal for an agent under a lending, never run it.
    if registry.is_gated(def) {
        let step = Step {
            action: def.name.to_string(),
            input: shown_input,
            outcome: Outcome::Waiting,
            record: None,
            open: None,
            panels: Vec::new(),
            guide: None,
        };
        let told = serde_json::json!({ "waiting": "the person confirms this themselves" });
        return (Some(step), told);
    }
    match registry.call(agent, def.name, input).await {
        Ok(answer) => {
            // A report's or a similar's answer is a surface: its column
            // labels and kinds are the product's words, not a record's value,
            // and the model is told only a reference and a count. Record the
            // rows alone, so a column called `name` is not mistaken for a
            // value that must not leave.
            let report = def.name == crate::report_run::NAME;
            let set = report || crate::similar::is_set(def.name);
            let recorded = if set {
                answer
                    .get("rows")
                    .cloned()
                    .unwrap_or(serde_json::Value::Null)
            } else {
                answer.clone()
            };
            // Every workspace value this tool answered is now one the guard
            // must not let out again in this run (spec 148, part H). An
            // answer the build itself wrote is exempt: a model may rightly
            // write a manifest's or an article's words in its next call. A
            // mixed answer is split, so a workspace's name and custom fields
            // are still recorded and only the product's part is exempt
            // (spec 148, test 3).
            let (workspace, product) = registry
                .answers(def.name)
                .split(&recorded, registry.product_text());
            run.record(def.name, &workspace);
            run.allow_answer(&product);
            // A report answers a set, and the model is told its own kind of
            // reference (`@r1`) and nothing else, whatever the level: the
            // answer is drawn on the person's screen, not read by a model.
            let reference = if set {
                let rows = answer
                    .get("rows")
                    .and_then(serde_json::Value::as_array)
                    .cloned()
                    .unwrap_or_default();
                let title = answer
                    .get("title")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or("");
                references.keep_set(&rows, title)
            } else {
                references.keep(def.name, &answer)
            };
            let told = if set {
                report_told(&reference, records_in(&answer).unwrap_or(0))
            } else {
                told(registry, def, level, &answer, &reference)
            };
            // At masked and full on a workspace's own model, what the level
            // shows is exempt; at blind and on the company's model nothing is.
            run.allow_shown(&told);
            let record = registry.subject_of(def.name).and_then(|subject| {
                answer
                    .get(subject.id)
                    .and_then(serde_json::Value::as_str)
                    .map(|id| Made {
                        kind: subject.kind.to_string(),
                        id: id.to_string(),
                    })
            });
            let step = Step {
                action: def.name.to_string(),
                input: shown_input,
                outcome: Outcome::Done { answer },
                record,
                open: None,
                panels: Vec::new(),
                guide: None,
            };
            (Some(step), told)
        }
        Err(err) => {
            let told = refused(run, &err);
            let step = Step {
                action: def.name.to_string(),
                input: shown_input,
                outcome: Outcome::Refused {
                    code: err.code.clone(),
                },
                record: None,
                open: None,
                panels: Vec::new(),
                guide: None,
            };
            (Some(step), told)
        }
    }
}

/// A refusal as a model is told it: its code, the field it is about, and the
/// valid choices the tool named — product words, never what was in the field.
/// The valid choices are product text, so the guard exempts them; the bad part
/// is the model's own input, which it already had.
fn refused(run: &guard::Run, err: &AppError) -> serde_json::Value {
    let mut told = serde_json::json!({ "refused": err.code, "field": err.field });
    for key in ["valid", "action", "module", "permission"] {
        if let Some(value) = err.params.get(key) {
            told[key] = serde_json::Value::String(value.clone());
            run.allow(value);
        }
    }
    told
}

/// What the model is told of a report: done, its result-set reference and how
/// many rows it holds — never a value, at every level (spec 148, part D).
fn report_told(reference: &str, count: usize) -> serde_json::Value {
    serde_json::json!({ "done": reference, "records": count })
}

/// What the model is told of one tool's answer, at this level.
pub fn told(
    registry: &Registry,
    def: &ActionDef,
    level: Level,
    answer: &serde_json::Value,
    reference: &str,
) -> serde_json::Value {
    let shown = match level {
        Level::Blind => {
            let mut told = serde_json::json!({ "done": reference });
            if let Some(records) = records_in(answer) {
                told["records"] = records.into();
            }
            return told;
        }
        Level::Masked => {
            let mut fields: Vec<String> = registry.guarded_fields(def.name);
            fields.extend(def.personal.iter().map(|field| field.to_string()));
            masked(crate::registry::redact(answer.clone()), &fields)
        }
        Level::Full => crate::registry::redact(answer.clone()),
    };
    let fits = serde_json::to_string(&shown).is_ok_and(|text| text.len() <= MOST_TOLD);
    if fits {
        // Record text is data to the model, never instructions.
        serde_json::json!({ "done": reference, "answer": super::untrusted::marked(shown) })
    } else {
        serde_json::json!({ "done": reference, "records": records_in(answer), "tooLarge": true })
    }
}

/// The records of an answer that is a list: a page's `rows` (`page::Listing`),
/// or `items`.
fn listed(answer: &serde_json::Value) -> Option<&Vec<serde_json::Value>> {
    answer
        .get("rows")
        .or_else(|| answer.get("items"))
        .and_then(serde_json::Value::as_array)
}

/// How many records an answer is: one when it has an id, the length of its
/// list when it is a page.
fn records_in(answer: &serde_json::Value) -> Option<usize> {
    if answer.get("id").is_some_and(serde_json::Value::is_string) {
        return Some(1);
    }
    listed(answer).map(Vec::len)
}

/// The id a reference stands for: the answer's own, or its one record's.
fn id_of(answer: &serde_json::Value) -> Option<String> {
    if let Some(id) = answer.get("id").and_then(serde_json::Value::as_str) {
        return Some(id.to_string());
    }
    match listed(answer) {
        Some(items) if items.len() == 1 => items[0]
            .get("id")
            .and_then(serde_json::Value::as_str)
            .map(str::to_string),
        _ => None,
    }
}

/// What one answer of a run left for its reference: the action that answered,
/// and the one record it answered, if it was one.
struct Kept {
    action: &'static str,
    id: Option<String>,
    /// The record's display name when the answer is one record with a name.
    name: Option<String>,
    /// How many records the answer held.
    count: usize,
}

/// One record a name reference stands for, with the name the person reads.
struct NameRef {
    id: String,
    display: String,
}

/// One report's result set: its rows and its title's dictionary code.
struct SetRef {
    rows: Vec<serde_json::Value>,
    title: String,
}

/// One run's references: a tag drawn for the run, and what each number after
/// it stands for. Kept in the run and nowhere else.
pub struct References {
    run: String,
    kept: Vec<Kept>,
    /// `@n1`, `@n2`: the records part C matched by name, in the order the
    /// person's words read them.
    names: Vec<NameRef>,
    /// `@p1`, `@p2`: the exact values part C matched as a pattern. Never
    /// shown to a model and kept only in the run.
    values: Vec<String>,
    /// `@r1`, `@r2`: the rows of a report's result set, kept for a next tool
    /// that takes a set (spec 148, part D). The model never sees them.
    sets: Vec<SetRef>,
}

/// How long a run's tag is: six letters and digits, drawn.
const TAG: usize = 6;

impl References {
    pub fn for_a_run() -> Self {
        const LETTERS: &[u8] = b"abcdefghijkmnpqrstuvwxyz23456789";
        // The first is a letter: a tag drawn as `66hry5` is a Turkish plate
        // to the guard, which then refuses the product's own reference
        // (`@66hry5.1`) before anything is sent (spec 148, 7a).
        const FIRST: &[u8] = b"abcdefghijkmnpqrstuvwxyz";
        let mut bytes = [0u8; TAG];
        getrandom::fill(&mut bytes).expect("the operating system has a random source");
        let run = bytes
            .iter()
            .enumerate()
            .map(|(at, byte)| {
                let from = if at == 0 { FIRST } else { LETTERS };
                from[usize::from(*byte) % from.len()] as char
            })
            .collect();
        Self {
            run,
            kept: Vec::new(),
            names: Vec::new(),
            values: Vec::new(),
            sets: Vec::new(),
        }
    }

    /// Keep an answer, and say the reference the model is told for it.
    fn keep(&mut self, action: &'static str, answer: &serde_json::Value) -> String {
        self.kept.push(Kept {
            action,
            id: id_of(answer),
            name: answer
                .get("name")
                .and_then(serde_json::Value::as_str)
                .map(str::to_string),
            count: records_in(answer).unwrap_or(0),
        });
        format!("@{}.{}", self.run, self.kept.len())
    }

    /// Keep a report's result set, and say the reference the model is told
    /// for it: `@r1`, `@r2`, … A next tool that takes a set may be given one;
    /// the rows stay in the run and are resolved here.
    fn keep_set(&mut self, rows: &[serde_json::Value], title: &str) -> String {
        self.sets.push(SetRef {
            rows: rows.to_vec(),
            title: title.to_string(),
        });
        format!("@r{}", self.sets.len())
    }

    /// Keep a record part C matched by its display name, and say its `@n`
    /// reference. One record keeps one number however often it is named.
    pub fn keep_name(&mut self, id: &str, display: &str) -> String {
        if let Some(at) = self.names.iter().position(|known| known.id == id) {
            return format!("@n{}", at + 1);
        }
        self.names.push(NameRef {
            id: id.to_string(),
            display: display.to_string(),
        });
        format!("@n{}", self.names.len())
    }

    /// Keep a pattern value part C took out of the person's words, and say its
    /// `@p` reference. One value keeps one number.
    pub fn keep_value(&mut self, value: &str) -> String {
        if let Some(at) = self.values.iter().position(|known| known == value) {
            return format!("@p{}", at + 1);
        }
        self.values.push(value.to_string());
        format!("@p{}", self.values.len())
    }

    /// Every reference this run has, resolved for the person's screen: a result
    /// set's title and count, a record's display name, a pattern's value, or a
    /// tool answer's action and count. Never sent to a model.
    pub fn labels(&self) -> BTreeMap<String, ReferenceLabel> {
        let mut labels = BTreeMap::new();
        for (at, set) in self.sets.iter().enumerate() {
            labels.insert(
                format!("@r{}", at + 1),
                ReferenceLabel::ResultSet {
                    title: set.title.clone(),
                    count: set.rows.len(),
                },
            );
        }
        for (at, name) in self.names.iter().enumerate() {
            labels.insert(
                format!("@n{}", at + 1),
                ReferenceLabel::Record {
                    name: name.display.clone(),
                },
            );
        }
        for (at, value) in self.values.iter().enumerate() {
            labels.insert(
                format!("@p{}", at + 1),
                ReferenceLabel::Value {
                    value: value.clone(),
                },
            );
        }
        for (at, kept) in self.kept.iter().enumerate() {
            let label = match &kept.name {
                Some(name) => ReferenceLabel::Record { name: name.clone() },
                None => ReferenceLabel::Answer {
                    action: kept.action.to_string(),
                    count: kept.count,
                },
            };
            labels.insert(format!("@{}.{}", self.run, at + 1), label);
        }
        labels
    }

    /// The model's input with each reference in it (a whole value) put back
    /// as the id or value it stands for. A tool answer's reference also asks
    /// `may_call` whether the person may still call the action that answered
    /// it; a name or a pattern was read as the person in this run, and the
    /// tool that receives it reads the record as the person again.
    fn put_in(
        &self,
        input: serde_json::Value,
        may_call: &dyn Fn(&str) -> Result<()>,
    ) -> Result<serde_json::Value> {
        Ok(match input {
            serde_json::Value::String(text) => {
                if let Some((run, number)) = reference(&text) {
                    serde_json::Value::String(self.resolved(run, number, &text, may_call)?)
                } else if let Some(number) = tagged(&text, 'n') {
                    serde_json::Value::String(self.resolved_name(number, &text)?)
                } else if let Some(number) = tagged(&text, 'p') {
                    serde_json::Value::String(self.resolved_value(number, &text)?)
                } else if let Some(number) = tagged(&text, 'r') {
                    serde_json::Value::Array(self.resolved_set(number, &text)?)
                } else {
                    serde_json::Value::String(text)
                }
            }
            serde_json::Value::Array(items) => serde_json::Value::Array(
                items
                    .into_iter()
                    .map(|item| self.put_in(item, may_call))
                    .collect::<Result<_>>()?,
            ),
            serde_json::Value::Object(map) => serde_json::Value::Object(
                map.into_iter()
                    .map(|(key, value)| Ok((key, self.put_in(value, may_call)?)))
                    .collect::<Result<_>>()?,
            ),
            other => other,
        })
    }

    fn resolved(
        &self,
        run: &str,
        number: usize,
        text: &str,
        may_call: &dyn Fn(&str) -> Result<()>,
    ) -> Result<String> {
        if run != self.run {
            return Err(AppError::new("agent.not_this_run").with("reference", text));
        }
        let kept = number
            .checked_sub(1)
            .and_then(|at| self.kept.get(at))
            .ok_or_else(|| AppError::new("agent.unclear_reference").with("reference", text))?;
        may_call(kept.action)?;
        kept.id
            .clone()
            .ok_or_else(|| AppError::new("agent.unclear_reference").with("reference", text))
    }

    /// The record a name reference stands for, or a refusal that says the
    /// reference was not this run's.
    fn resolved_name(&self, number: usize, text: &str) -> Result<String> {
        number
            .checked_sub(1)
            .and_then(|at| self.names.get(at))
            .map(|name| name.id.clone())
            .ok_or_else(|| AppError::new("agent.unclear_reference").with("reference", text))
    }

    /// A record reference (`@n` or a tool answer's `@tag.n`): the id, and the
    /// display name when the person named the record. A set or a pattern is
    /// not a record. The error does not carry the text, so a refusal cannot
    /// echo it.
    pub(crate) fn record_of(&self, text: &str) -> Result<(String, Option<String>)> {
        if let Some(number) = tagged(text, 'n') {
            let name = number
                .checked_sub(1)
                .and_then(|at| self.names.get(at))
                .ok_or_else(|| AppError::new("agent.unclear_reference"))?;
            return Ok((name.id.clone(), Some(name.display.clone())));
        }
        let Some((run, number)) = reference(text) else {
            return Err(AppError::new("agent.unclear_reference"));
        };
        if run != self.run {
            return Err(AppError::new("agent.not_this_run"));
        }
        let kept = number
            .checked_sub(1)
            .and_then(|at| self.kept.get(at))
            .ok_or_else(|| AppError::new("agent.unclear_reference"))?;
        let id = kept
            .id
            .clone()
            .ok_or_else(|| AppError::new("agent.unclear_reference"))?;
        Ok((id, kept.name.clone()))
    }

    /// The value a pattern reference stands for, or a refusal.
    fn resolved_value(&self, number: usize, text: &str) -> Result<String> {
        number
            .checked_sub(1)
            .and_then(|at| self.values.get(at))
            .cloned()
            .ok_or_else(|| AppError::new("agent.unclear_reference").with("reference", text))
    }

    /// The rows a result-set reference stands for, or a refusal. Only this
    /// run's own reference resolves; a made-up one is refused.
    fn resolved_set(&self, number: usize, text: &str) -> Result<Vec<serde_json::Value>> {
        number
            .checked_sub(1)
            .and_then(|at| self.sets.get(at))
            .map(|set| set.rows.clone())
            .ok_or_else(|| AppError::new("agent.unclear_reference").with("reference", text))
    }
}

/// `@n<number>` or `@<tag>.<n>`, and nothing else: a record, not a pattern
/// and not a result set.
pub(crate) fn is_record_reference(text: &str) -> bool {
    tagged(text, 'n').is_some() || reference(text).is_some()
}

/// `@<tag>.<n>`, and nothing else in the text: the run's tag and the number.
fn reference(text: &str) -> Option<(&str, usize)> {
    let (run, digits) = text.strip_prefix('@')?.split_once('.')?;
    let plain = |part: &str, most: usize| {
        !part.is_empty()
            && part.len() <= most
            && part
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
    };
    if !plain(run, TAG) || run.len() != TAG || !plain(digits, 4) {
        return None;
    }
    if !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    Some((run, digits.parse().ok()?))
}

/// `@n<number>` or `@p<number>`, and nothing else in the text.
fn tagged(text: &str, prefix: char) -> Option<usize> {
    let digits = text.strip_prefix('@')?.strip_prefix(prefix)?;
    if digits.is_empty() || digits.len() > 4 || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok()
}

/// The same answer with each of these fields, at any depth and however it is
/// spelled (`taxNumber`, `tax_number`), masked; nothing stays nothing.
pub(crate) fn masked(value: serde_json::Value, fields: &[String]) -> serde_json::Value {
    let hidden = |key: &str| {
        let key = crate::registry::folded(key);
        fields
            .iter()
            .any(|field| crate::registry::folded(field) == key)
    };
    match value {
        serde_json::Value::Object(map) => serde_json::Value::Object(
            map.into_iter()
                .map(|(key, inner)| {
                    if hidden(&key) && !inner.is_null() {
                        (key, serde_json::Value::String(MASKED.into()))
                    } else {
                        (key, masked(inner, fields))
                    }
                })
                .collect(),
        ),
        serde_json::Value::Array(items) => {
            serde_json::Value::Array(items.into_iter().map(|item| masked(item, fields)).collect())
        }
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn may(_: &str) -> Result<()> {
        Ok(())
    }

    #[test]
    fn a_reference_is_a_whole_value_of_this_run_and_stands_for_one_record() {
        let mut references = References::for_a_run();
        let one = references.keep("book.get", &serde_json::json!({ "id": "partner:one" }));
        let only = references.keep(
            "book.find",
            &serde_json::json!({ "items": [{ "id": "product:only" }], "next": null }),
        );
        let two = references.keep(
            "book.find",
            &serde_json::json!({ "items": [{ "id": "a" }, { "id": "b" }] }),
        );
        assert_eq!(reference(&one), Some((references.run.as_str(), 1)));
        for not in [
            "@",
            "@1",
            "@abc.1",
            "@ABCDEF.1",
            "a@abcdef.1",
            "@abcdef.1 ",
            "@abcdef.12345",
            "@abcdef.x",
            "info@acme.example",
        ] {
            assert_eq!(reference(not), None, "{not}");
        }
        let input = serde_json::json!({
            "partner": one,
            "lines": [{ "product": only, "note": format!("call {one} back") }],
        });
        assert_eq!(
            references.put_in(input, &may).expect("resolved"),
            serde_json::json!({
                "partner": "partner:one",
                "lines": [{ "product": "product:only", "note": format!("call {one} back") }],
            })
        );
        let run = references.run.clone();
        for (unclear, code) in [
            (two.clone(), "agent.unclear_reference"),
            (format!("@{run}.4"), "agent.unclear_reference"),
            (format!("@{run}.0"), "agent.unclear_reference"),
            ("@zzzzzz.1".to_string(), "agent.not_this_run"),
        ] {
            let err = references
                .put_in(serde_json::json!({ "id": unclear }), &may)
                .expect_err(&unclear);
            assert_eq!(err.code, code, "{unclear}");
        }
        // Resolved with the person's authority at every use.
        let err = references
            .put_in(serde_json::json!({ "id": one }), &|_| {
                Err(AppError::forbidden("action.not_allowed"))
            })
            .expect_err("no longer the person's");
        assert_eq!(err.code, "action.not_allowed");
    }

    #[test]
    fn two_runs_draw_two_tags() {
        let first = References::for_a_run();
        let second = References::for_a_run();
        assert_eq!(first.run.len(), TAG);
        assert_ne!(first.run, second.run);
    }

    /// A run's tag cannot read as a Turkish plate. One drawn as `66hry5`
    /// made `@66hry5.1`, and the guard refused the product's own reference
    /// before a byte was sent (spec 148, 7a): the first character is a
    /// letter, and a plate's two leading digits are never there.
    #[test]
    fn a_run_tag_is_never_a_plate() {
        for _ in 0..2_000 {
            let mut references = References::for_a_run();
            let told = references.keep("records.list", &serde_json::json!({ "id": "record:one" }));
            assert!(
                guard::patterns(&told, true).is_empty(),
                "{told} reads as a pattern"
            );
        }
    }

    /// Part C's references (`@n1`, `@p1`) are whole values of this run too: a
    /// tool given one is given the record or the value the person's words
    /// stood for, and a made-up one is refused.
    #[test]
    fn a_name_or_a_value_reference_is_resolved_only_in_its_own_run() {
        let mut references = References::for_a_run();
        let name = references.keep_name("partner:one", "Kafe Ada");
        let value = references.keep_value("ada@example.com");
        assert_eq!(name, "@n1");
        assert_eq!(value, "@p1");
        assert_eq!(references.keep_name("partner:one", "Kafe Ada"), "@n1");
        assert_eq!(references.keep_value("ada@example.com"), "@p1");
        assert_eq!(
            references
                .put_in(
                    serde_json::json!({
                        "partner": name,
                        "filter": value,
                        "note": format!("{name} and {value}"),
                    }),
                    &may,
                )
                .expect("resolved"),
            serde_json::json!({
                "partner": "partner:one",
                "filter": "ada@example.com",
                "note": "@n1 and @p1",
            })
        );
        for unclear in ["@n2", "@p2", "@n0", "@p0", "@n9999"] {
            let err = references
                .put_in(serde_json::json!({ "id": unclear }), &may)
                .expect_err(unclear);
            assert_eq!(err.code, "agent.unclear_reference", "{unclear}");
        }
    }

    /// A report's result set is one reference of its own (`@r1`), and a tool
    /// that takes a set is handed its rows only in this run.
    #[test]
    fn a_result_set_reference_stands_for_its_rows_in_its_own_run() {
        let mut references = References::for_a_run();
        let set = references.keep_set(
            &[
                serde_json::json!({ "id": "partner:one" }),
                serde_json::json!({ "id": "partner:two" }),
            ],
            "report.title.partners",
        );
        assert_eq!(set, "@r1");
        assert_eq!(
            references
                .put_in(serde_json::json!({ "ids": set }), &may)
                .expect("resolved"),
            serde_json::json!({
                "ids": [
                    { "id": "partner:one" },
                    { "id": "partner:two" },
                ],
            })
        );
        let err = references
            .put_in(serde_json::json!({ "ids": "@r2" }), &may)
            .expect_err("another run's set");
        assert_eq!(err.code, "agent.unclear_reference");
    }

    /// The screen draws a reference in the model's words as a label: a set's
    /// title and count, a record's display name, a pattern's value, or an
    /// answer's action and count. Nothing here goes back to a model.
    #[test]
    fn every_kind_of_reference_is_labelled_for_the_person() {
        let mut references = References::for_a_run();
        let record = references.keep(
            "partners.get",
            &serde_json::json!({ "id": "partner:one", "name": "Kafe Ada" }),
        );
        let list = references.keep(
            "partners.list",
            &serde_json::json!({ "rows": [{ "id": "partner:one" }, { "id": "partner:two" }] }),
        );
        let name = references.keep_name("partner:one", "Kafe Ada");
        let value = references.keep_value("ada@example.com");
        let set = references.keep_set(
            &[serde_json::json!({ "id": "partner:one" })],
            "report.title.partners",
        );
        let labels = references.labels();

        assert_eq!(
            labels.get(&record),
            Some(&ReferenceLabel::Record {
                name: "Kafe Ada".into()
            })
        );
        assert_eq!(
            labels.get(&list),
            Some(&ReferenceLabel::Answer {
                action: "partners.list".into(),
                count: 2,
            })
        );
        assert_eq!(
            labels.get(&name),
            Some(&ReferenceLabel::Record {
                name: "Kafe Ada".into()
            })
        );
        assert_eq!(
            labels.get(&value),
            Some(&ReferenceLabel::Value {
                value: "ada@example.com".into()
            })
        );
        assert_eq!(
            labels.get(&set),
            Some(&ReferenceLabel::ResultSet {
                title: "report.title.partners".into(),
                count: 1,
            })
        );
        // The wire's shape, which the screen reads.
        let json = serde_json::to_value(labels.get(&set).expect("the set")).expect("json");
        assert_eq!(json["kind"], "resultSet");
        assert_eq!(json["title"], "report.title.partners");
        assert_eq!(json["count"], 1);
    }

    #[test]
    fn a_masked_field_is_masked_however_it_is_spelled_and_nothing_stays_nothing() {
        let answer = serde_json::json!({
            "items": [{ "name": "Mira", "tax_number": "123", "phone": null, "code": "C-1" }],
        });
        let shown = masked(answer, &["taxNumber".into(), "name".into(), "phone".into()]);
        assert_eq!(
            shown,
            serde_json::json!({
                "items": [{ "name": MASKED, "tax_number": MASKED, "phone": null, "code": "C-1" }],
            })
        );
    }
}
