//! The weighbridge's scale comes through the device bridge (spec 192, H).

use std::future::Future;
use std::pin::Pin;
use std::sync::OnceLock;

use xlarge_platform::devices::{self, Bridge, Done, Job};
use xlarge_platform::error::Result;

struct Fake;

static FAKE: Fake = Fake;

impl Bridge for Fake {
    fn run<'a>(&'a self, job: &'a Job) -> Pin<Box<dyn Future<Output = Result<Done>> + Send + 'a>> {
        if job.device == "hang" {
            return Box::pin(std::future::pending::<Result<Done>>());
        }
        let grams = match job.device.as_str() {
            // Under a kilogram, which the ticket cannot store as 0.
            "light" => 999,
            // Below zero. The reading is not a first weight yet.
            "negative" => -5,
            // Exactly one kilogram.
            "one" => 1_000,
            _ => 12_345,
        };
        Box::pin(async move { Ok(Done::Weight { grams }) })
    }
}

static WIRED: OnceLock<()> = OnceLock::new();

#[tokio::test]
async fn the_scale_reads_through_the_local_bridge() -> Result<()> {
    WIRED.get_or_init(|| devices::wire(&FAKE));
    assert_eq!(
        xlarge_module_weighbridge::read_scale("scale").await?,
        12_345
    );
    assert_eq!(xlarge_module_weighbridge::read_scale_kg("scale").await?, 12);
    Ok(())
}

fn refused(found: Result<i64>) -> xlarge_platform::error::AppError {
    match found {
        Err(err) => err,
        Ok(kg) => panic!("expected a refusal, got {kg} kg"),
    }
}

#[tokio::test]
async fn a_reading_under_one_kilogram_is_refused_and_a_negative_is_not_a_first_weight() -> Result<()>
{
    WIRED.get_or_init(|| devices::wire(&FAKE));
    let light = refused(xlarge_module_weighbridge::read_scale_kg("light").await);
    assert_eq!(light.code, "weighbridge.bad_weight");
    assert_ne!(
        light.field.as_deref(),
        Some("firstKg"),
        "a gram reading is not the first weight"
    );
    let negative = refused(xlarge_module_weighbridge::read_scale_kg("negative").await);
    assert_eq!(negative.code, "weighbridge.bad_weight");
    assert_ne!(
        negative.field.as_deref(),
        Some("firstKg"),
        "the function has not been told which weight this is"
    );
    assert_eq!(xlarge_module_weighbridge::read_scale_kg("one").await?, 1);
    Ok(())
}

#[tokio::test]
async fn a_scale_that_never_answers_is_refused() -> Result<()> {
    WIRED.get_or_init(|| devices::wire(&FAKE));
    let err =
        xlarge_module_weighbridge::read_scale_within("hang", std::time::Duration::from_millis(200))
            .await
            .expect_err("a bridge that accepts and says nothing");
    assert_eq!(err.code, "devices.no_answer");
    assert_eq!(
        xlarge_platform::devices::BRIDGE_WAIT,
        std::time::Duration::from_secs(10),
        "the door's own read waits this long, and no longer"
    );
    Ok(())
}
