//! The company model's in-process stand-in (spec 148, test 5).
//!
//! A development server can answer with this instead of calling a provider.
//! It never opens a socket: the ladder selects it when the company model's
//! address is [`super::company::SCRIPTED_ADDRESS`], which is not fetched.
//! A release build never reaches that address (`server.company_model_scripted_refused`).
//!
//! The replies are the shapes the bubble's walk asks for. Markers are the
//! same token in every language, because the walk types them. A quote is
//! recognised by the word each language uses for one, on the sentence after
//! names have already become references.

use futures::future::BoxFuture;

use super::provider::{Asked, Provider, Reply, Said};
use crate::error::{AppError, Result};

/// Typed by the walk when it wants the plain "provider is down" message.
const PROVIDER_DOWN: &str = "walk-provider-down";

/// Typed by the walk when it wants the ask stopped for too many steps.
const STEP_LIMIT: &str = "walk-step-limit";

/// Answers from a script in this process. One for the whole ladder: the
/// stand-in is not a second model to try after a failure.
pub struct StandIn;

impl Provider for StandIn {
    fn reply<'a>(&'a self, asked: &'a Asked) -> BoxFuture<'a, Result<Reply>> {
        Box::pin(async move {
            // A help question carries no tools. Answering it with a tool call
            // would throw away the articles, so it is told the articles do
            // not cover it and nothing is called.
            if asked.tools.is_empty() {
                return Ok(counted(Reply::saying("NOT_COVERED")));
            }
            let words = person_words(asked);
            if words.contains(PROVIDER_DOWN) {
                return Err(AppError::new("agents.provider_failed")
                    .with("kind", "http")
                    .with("status", 503));
            }
            // Still asking, even after a tool was told: the turn's own step
            // limit is what stops it.
            if words.contains(STEP_LIMIT) {
                return Ok(counted(Reply::calling(
                    "partners.list",
                    serde_json::json!({ "query": "a" }),
                )));
            }
            if asked.last_told().is_some() {
                return Ok(counted(Reply::saying("Done.")));
            }
            let lower = words.to_lowercase();
            // A guide or several screens, before a quote and before one
            // invoice list: "teklifler" contains "teklif", and a panels
            // sentence can mention invoices without being only that list.
            if let Some(reply) = guide_or_panels(&words) {
                return Ok(counted(reply));
            }
            // The three product languages' word for a quote, matched on the
            // redacted sentence. ASCII in every language, so no dictionary
            // lookup and no letter that belongs only in one of them.
            if lower.contains("teklif") || lower.contains("quote") || lower.contains("angebot") {
                return Ok(counted(Reply::calling(
                    "sales.create_quote",
                    serde_json::json!({ "partner": partner_reference(&words) }),
                )));
            }
            if let Some((surface, with_draft)) = screen_to_open(&words) {
                let mut screen = serde_json::json!({ "surface": surface });
                if with_draft {
                    // The redacted sentence is the date words the person typed.
                    // The server checks them against the original sentence.
                    screen["draft"] = serde_json::json!({
                        "partner": partner_reference(&words),
                        "startsAt": words,
                    });
                } else if words.contains("@n") {
                    screen["about"] = serde_json::json!(partner_reference(&words));
                }
                return Ok(counted(Reply::calling(
                    "screen.open",
                    serde_json::json!({ "screens": [screen] }),
                )));
            }
            Ok(counted(Reply::calling(
                "report.run",
                serde_json::json!({
                    "source": "partners",
                    "view": "table",
                    "columns": ["name"],
                    "filters": [{ "field": "kind", "op": "eq", "value": "customer" }],
                }),
            )))
        })
    }
}

fn counted(mut reply: Reply) -> Reply {
    reply.tokens_in = reply.tokens_in.max(1);
    reply.tokens_out = reply.tokens_out.max(1);
    reply
}

fn person_words(asked: &Asked) -> String {
    asked
        .said
        .iter()
        .filter_map(|said| match said {
            Said::Person { words } | Said::Looking { words, .. } => Some(words.as_str()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// A written guide, or the card with the invoices and the orders. Checked
/// before a single invoice list and before a quote, so those sentences are
/// not stolen by a shorter match.
fn guide_or_panels(words: &str) -> Option<Reply> {
    let lower = words.to_lowercase();
    // turkish-on-purpose: the guide sentence spec 150 names, and its English and German.
    // `İ` does not become `i` under to_lowercase, so the Turkish sentence is
    // matched on the fold the guard already uses.
    let folded = super::guard::normalized(words);
    if folded.contains("ilkfatura")
        || lower.contains("first invoice")
        || lower.contains("erste rechnung")
    {
        return Some(Reply::calling(
            "screen.open",
            serde_json::json!({ "guide": "invoice.first" }),
        ));
    }
    let card = lower.contains("kart") || lower.contains("card") || lower.contains("karte");
    let invoices =
        lower.contains("fatura") || lower.contains("invoice") || lower.contains("rechnung");
    let orders = lower.contains("sipariş")
        || lower.contains("siparis")
        || lower.contains("order")
        || lower.contains("auftrag");
    if !(card && invoices && orders) {
        return None;
    }
    let about = partner_reference(words);
    let mut screens = vec![
        serde_json::json!({ "surface": "partners.partner", "about": about }),
        serde_json::json!({ "surface": "invoice.invoices", "about": about }),
        serde_json::json!({ "surface": "sales.orders", "about": about }),
    ];
    // A fourth screen in the same ask. "teklifler" is not a quote to write.
    if lower.contains("quotes") || lower.contains("teklifler") || lower.contains("angebote") {
        screens.push(serde_json::json!({ "surface": "sales.quotes", "about": about }));
    }
    Some(Reply::calling(
        "screen.open",
        serde_json::json!({ "screens": screens }),
    ))
}

// turkish-on-purpose: these are the open sentences spec 150 names, after a name has become a reference.
fn screen_to_open(words: &str) -> Option<(&'static str, bool)> {
    let lower = words.to_lowercase();
    if lower.contains("open the invoices") || lower.contains("faturalarını aç") {
        return Some(("invoice.invoices", false));
    }
    // German, and not a panels sentence: those are matched above.
    if (lower.contains("rechnungen") || lower.contains("rechnung "))
        && !lower.contains("auftrag")
        && !lower.contains("karte")
    {
        return Some(("invoice.invoices", false));
    }
    if lower.contains("open the results") || lower.contains("sonuçlarını aç") {
        return Some(("lab_results.sample_results", false));
    }
    // A booking is a draft on the list, not a screen about a record.
    if lower.contains("randevu") || lower.contains("appointment") {
        return Some(("appointment.list", true));
    }
    None
}

/// The first `@n` reference in the sentence, which part C wrote in place of
/// a partner's name. `@n1` when the sentence has none: the turn then refuses
/// the call instead of inventing a partner.
fn partner_reference(words: &str) -> String {
    let mut at = 0;
    while let Some(found) = words[at..].find("@n") {
        let start = at + found;
        let digits = words[start + 2..]
            .chars()
            .take_while(|c| c.is_ascii_digit())
            .count();
        if digits > 0 {
            return words[start..start + 2 + digits].to_string();
        }
        at = start + 2;
    }
    "@n1".to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agents::provider::{Said, Tool};

    fn asking(words: &str, told: bool) -> Asked {
        let mut said = vec![Said::Person {
            words: words.to_string(),
        }];
        if told {
            said.push(Said::Tool {
                call: "call-1".into(),
                told: serde_json::json!({ "done": true }),
            });
        }
        Asked {
            instructions: "act",
            workspace: None,
            tools: vec![Tool {
                name: "report.run".into(),
                summary: "Run a report".into(),
                input: serde_json::json!({}),
            }],
            said,
            guard: None,
        }
    }

    #[tokio::test]
    async fn a_help_question_is_not_a_tool_call() {
        let asked = Asked {
            instructions: "help",
            workspace: None,
            tools: Vec::new(),
            said: vec![Said::Person {
                words: "Answer in: Turkish\nQuestion: teklif".into(),
            }],
            guard: None,
        };
        let reply = StandIn.reply(&asked).await.expect("answered");
        assert!(reply.calls.is_empty());
        assert_eq!(reply.words.as_deref(), Some("NOT_COVERED"));
    }

    #[tokio::test]
    async fn the_walk_s_markers_and_the_ordinary_replies() {
        let down = StandIn
            .reply(&asking("walk-provider-down", false))
            .await
            .expect_err("down");
        assert_eq!(down.code, "agents.provider_failed");
        assert_eq!(down.params.get("status").map(String::as_str), Some("503"));

        let steps = StandIn
            .reply(&asking("walk-step-limit", true))
            .await
            .expect("still asking");
        assert_eq!(steps.calls[0].tool, "partners.list");

        let quote = StandIn
            .reply(&asking("prepare a quote for @n2", false))
            .await
            .expect("a quote");
        assert_eq!(quote.calls[0].tool, "sales.create_quote");
        assert_eq!(quote.calls[0].input["partner"], "@n2");

        let report = StandIn
            .reply(&asking("how many customers", false))
            .await
            .expect("a report");
        assert_eq!(report.calls[0].tool, "report.run");

        // A ready question about open invoices stays a report. An ask that
        // names the screen is an open.
        // turkish-on-purpose: the ready question keeps this name, and it must stay a report.
        let listed = StandIn
            .reply(&asking("Ahmet Yılmaz's open invoices", false))
            .await
            .expect("still a report");
        assert_eq!(listed.calls[0].tool, "report.run");
        let opened = StandIn
            .reply(&asking("open the invoices of @n1", false))
            .await
            .expect("an open");
        assert_eq!(opened.calls[0].tool, "screen.open");
        assert_eq!(
            opened.calls[0].input["screens"][0]["surface"],
            "invoice.invoices"
        );
        assert_eq!(opened.calls[0].input["screens"][0]["about"], "@n1");
        assert!(opened.calls[0].input["screens"][0].get("draft").is_none());
        // turkish-on-purpose: the redacted invoice and sample sentences spec 150 names still open a screen.
        let invoices = StandIn
            .reply(&asking("@n1 faturalarını aç", false))
            .await
            .expect("the invoices");
        assert_eq!(invoices.calls[0].tool, "screen.open");
        assert_eq!(
            invoices.calls[0].input["screens"][0]["surface"],
            "invoice.invoices"
        );
        assert_eq!(invoices.calls[0].input["screens"][0]["about"], "@n1");
        assert!(invoices.calls[0].input["screens"][0].get("draft").is_none());
        let results = StandIn
            .reply(&asking("@n1 numunesinin sonuçlarını aç", false))
            .await
            .expect("the results");
        assert_eq!(
            results.calls[0].input["screens"][0]["surface"],
            "lab_results.sample_results"
        );
        assert_eq!(results.calls[0].input["screens"][0]["about"], "@n1");
        assert!(results.calls[0].input["screens"][0].get("draft").is_none());
        // turkish-on-purpose: the booking sentence spec 150 names, after the name is a reference.
        let booked = StandIn
            .reply(&asking("Yarın 10'a @n1 randevu", false))
            .await
            .expect("a booking");
        assert_eq!(booked.calls[0].tool, "screen.open");
        assert_eq!(
            booked.calls[0].input["screens"][0]["surface"],
            "appointment.list"
        );
        assert!(booked.calls[0].input["screens"][0].get("about").is_none());
        assert_eq!(
            booked.calls[0].input["screens"][0]["draft"]["partner"],
            "@n1"
        );
        assert_eq!(
            booked.calls[0].input["screens"][0]["draft"]["startsAt"],
            "Yarın 10'a @n1 randevu"
        );
        let booked_en = StandIn
            .reply(&asking("appointment tomorrow at 10 for @n1", false))
            .await
            .expect("a booking in English");
        assert_eq!(
            booked_en.calls[0].input["screens"][0]["surface"],
            "appointment.list"
        );
        assert!(
            booked_en.calls[0].input["screens"][0]
                .get("about")
                .is_none()
        );
        assert_eq!(
            booked_en.calls[0].input["screens"][0]["draft"]["partner"],
            "@n1"
        );
        assert_eq!(
            booked_en.calls[0].input["screens"][0]["draft"]["startsAt"],
            "appointment tomorrow at 10 for @n1"
        );
        assert_eq!(report.calls[0].input["source"], "partners");
        assert!(report.tokens_out >= 1);

        let done = StandIn
            .reply(&asking("how many customers", true))
            .await
            .expect("done");
        assert!(done.calls.is_empty());
        assert_eq!(done.words.as_deref(), Some("Done."));
    }

    /// The first-invoice sentence is the guide. The card with the invoices
    /// and the orders is three screens, and quotes in the same sentence is
    /// the fourth the server then refuses.
    #[tokio::test]
    async fn a_guide_and_three_panels_are_one_open() {
        // turkish-on-purpose: the guide sentence spec 150 names, including the dotted capital I.
        let guide = StandIn
            .reply(&asking("İlk faturamı nasıl keserim", false))
            .await
            .expect("the guide");
        assert_eq!(guide.calls[0].tool, "screen.open");
        assert_eq!(guide.calls[0].input["guide"], "invoice.first");
        let english = StandIn
            .reply(&asking("how do I issue my first invoice", false))
            .await
            .expect("the guide in English");
        assert_eq!(english.calls[0].input["guide"], "invoice.first");

        let panels = StandIn
            .reply(&asking(
                "open the card, the invoices and the open orders of @n1",
                false,
            ))
            .await
            .expect("three panels");
        let screens = panels.calls[0].input["screens"]
            .as_array()
            .expect("screens");
        assert_eq!(screens.len(), 3);
        assert_eq!(screens[0]["surface"], "partners.partner");
        assert_eq!(screens[1]["surface"], "invoice.invoices");
        assert_eq!(screens[2]["surface"], "sales.orders");
        assert!(screens.iter().all(|screen| screen["about"] == "@n1"));

        // turkish-on-purpose: the three-panel sentence, and teklifler is the fourth.
        let four = StandIn
            .reply(&asking(
                "Ahmet'in kartını, faturalarını, açık siparişlerini ve tekliflerini aç",
                false,
            ))
            .await
            .expect("four screens");
        let screens = four.calls[0].input["screens"].as_array().expect("screens");
        assert_eq!(screens.len(), 4);
        assert_eq!(screens[3]["surface"], "sales.quotes");
    }
}
