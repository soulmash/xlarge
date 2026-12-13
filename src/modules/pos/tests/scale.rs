//! The till's scale comes through the device bridge (spec 192, H).

use std::future::Future;
use std::pin::Pin;
use std::sync::OnceLock;

use xlarge_platform::devices::{self, Bridge, Done, Job};
use xlarge_platform::error::Result;

struct Fake;

static FAKE: Fake = Fake;

impl Bridge for Fake {
    fn run<'a>(&'a self, _job: &'a Job) -> Pin<Box<dyn Future<Output = Result<Done>> + Send + 'a>> {
        Box::pin(async { Ok(Done::Weight { grams: 4_500 }) })
    }
}

static WIRED: OnceLock<()> = OnceLock::new();

#[tokio::test]
async fn the_till_reads_its_scale_through_the_local_bridge() -> Result<()> {
    WIRED.get_or_init(|| devices::wire(&FAKE));
    assert_eq!(xlarge_module_pos::read_scale("scale").await?, 4_500);
    Ok(())
}
