//! This module answers the platform's readings port
//! (`xlarge_platform::readings_sink`, spec 207 step 1.1): a hive's scale sends
//! its weights through the community server's instrument door, which names
//! no module. The binary wires [`wire`] once, before `serve_with`.

use xlarge_platform::context::Ctx;
use xlarge_platform::db::Handle;
use xlarge_platform::error::AppError;
use xlarge_platform::readings_sink::{Answer, Arrival, Keyed, ReadingsSink};

use crate::actions::{self, Recorded};
use crate::model::Batch;

/// The most weights one call may carry.
pub const MOST_IN_A_BATCH: usize = 100;

struct Scales;

impl ReadingsSink for Scales {
    fn module(&self) -> &'static str {
        "hives"
    }

    fn action(&self) -> &'static str {
        "hives.weigh"
    }

    fn most_in_a_batch(&self) -> usize {
        MOST_IN_A_BATCH
    }

    fn channel_of_key<'a>(&'a self, handle: &'a Handle, key: &'a str) -> Answer<'a, Option<Keyed>> {
        Box::pin(async move {
            Ok(actions::of_scale(handle, key).await?.map(|hive| Keyed {
                channel: hive.id.clone(),
                // An apiary is one company's: a hive names none.
                company: String::new(),
                held: Box::new(hive.id),
            }))
        })
    }

    fn door_open_for<'a>(&'a self, handle: &'a Handle, company: &'a str) -> Answer<'a, bool> {
        let _ = (handle, company);
        // A hive's scale is let in whenever the module is live; the door has
        // already asked that.
        Box::pin(async { Ok(true) })
    }

    fn arrive<'a>(
        &'a self,
        ctx: &'a Ctx,
        keyed: &'a Keyed,
        batch: &'a [u8],
    ) -> Answer<'a, Arrival> {
        Box::pin(async move {
            let hive = keyed
                .held
                .downcast_ref::<String>()
                .ok_or_else(|| AppError::internal("hives.batch_unreadable"))?;
            let batch: Batch = serde_json::from_slice(batch)
                .map_err(|_| AppError::new("hives.batch_unreadable"))?;
            if batch.readings.len() > MOST_IN_A_BATCH {
                return Err(AppError::new("hives.too_many_readings").with("most", MOST_IN_A_BATCH));
            }
            let (mut kept, mut refused, mut duplicates) = (0, 0, 0);
            for weight in &batch.readings {
                match actions::record(ctx.handle(), hive, weight).await {
                    Ok(Recorded::Kept) => kept += 1,
                    Ok(Recorded::Duplicate) => duplicates += 1,
                    Err(err) if err.code == "hives.not_a_weight" => refused += 1,
                    Err(err) => return Err(err),
                }
            }
            Ok(Arrival {
                kept,
                refused,
                duplicates,
                answer: serde_json::json!({
                    "kept": kept,
                    "refused": refused,
                    "duplicates": duplicates,
                }),
            })
        })
    }
}

static SCALES: Scales = Scales;

/// Wire this module as the build's readings sink. The first wiring of a
/// process stands, so the binary calls this before `serve_with`.
pub fn wire() -> bool {
    xlarge_platform::readings_sink::wire(&SCALES)
}
