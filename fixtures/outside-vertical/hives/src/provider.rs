//! This module answers the platform's report port
//! (`xlarge_platform::report_provider`, spec 207 step 1.6): a hive's printed
//! page carries its number and its last weight, and neither the door nor the
//! sign screen names this crate. The binary wires [`wire`] once, before
//! `serve_with`.

use xlarge_platform::context::Ctx;
use xlarge_platform::db::Handle;
use xlarge_platform::readings_sink::Answer;
use xlarge_platform::report_provider::ReportProvider;

use crate::actions;

struct Reports;

impl ReportProvider for Reports {
    fn number<'a>(&'a self, ctx: &'a Ctx, subject: &'a str) -> Answer<'a, String> {
        Box::pin(async move {
            let hive = actions::get(ctx.handle(), subject).await?;
            Ok(format!("HIVE-{}", hive.id))
        })
    }

    fn marks<'a>(&'a self, handle: &'a Handle, subject: &'a str) -> Answer<'a, Vec<String>> {
        Box::pin(async move {
            Ok(actions::last_weight(handle, subject)
                .await?
                .map(|weight| format!("{} kg, {}", weight.kilograms, weight.at))
                .into_iter()
                .collect())
        })
    }
}

static REPORTS: Reports = Reports;

/// Wire this module as the build's report provider. The first wiring of a
/// process stands, so the binary calls this before `serve_with`.
pub fn wire() -> bool {
    xlarge_platform::report_provider::wire(&REPORTS)
}
