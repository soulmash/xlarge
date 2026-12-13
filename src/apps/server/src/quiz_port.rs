//! Wires trainings' published quiz into the port company events owns (ADR 0050).
//!
//! The call lives in this file so `modules.rs` still names each module once.
//! The read returns prompts and choices. It does not return the correct index
//! and it does not write an attempt.

use std::future::Future;
use std::pin::Pin;

use xlarge_platform::db::Handle;
use xlarge_platform::error::Result;

/// The host calls this from `registry`, once, when it mounts the modules.
pub fn wire() {
    xlarge_module_company_events::quiz::wire(&TRAININGS);
}

struct Trainings;

const TRAININGS: Trainings = Trainings;

impl xlarge_module_company_events::quiz::TrackQuiz for Trainings {
    fn sheet<'a>(
        &'a self,
        handle: &'a Handle,
        code: &'a str,
    ) -> Pin<
        Box<
            dyn Future<Output = Result<Option<xlarge_module_company_events::quiz::QuizSheet>>>
                + Send
                + 'a,
        >,
    > {
        Box::pin(async move {
            let Some(rows) = xlarge_module_trainings::published::questions(handle, code).await?
            else {
                return Ok(None);
            };
            Ok(Some(xlarge_module_company_events::quiz::QuizSheet {
                questions: rows
                    .into_iter()
                    .map(|row| xlarge_module_company_events::quiz::QuizAsk {
                        prompt: row.prompt,
                        choices: row.choices,
                    })
                    .collect(),
            }))
        })
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_host_wires_trainings_into_company_events() {
        super::wire();
        assert!(xlarge_module_company_events::quiz::is_wired());
    }
}
