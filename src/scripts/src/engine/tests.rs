use super::*;

mod basics;
mod calls;
mod depth;
mod growth;
mod limits;

struct Silent;

impl Call for Silent {
    fn allowed(&self, _action: &str) -> std::result::Result<(), String> {
        Err("scripts.not_granted".into())
    }

    fn call(
        &self,
        _action: &str,
        _input: serde_json::Value,
    ) -> std::result::Result<serde_json::Value, String> {
        Err("scripts.not_granted".into())
    }
}

/// The engine with its clock stopped: what these tests measure is what a run
/// did, and a busy machine must not end one as `scripts.too_long`. A test
/// about the wall passes `ticking` to `super::run` itself.
fn run(
    limits: Limits,
    source: &str,
    input: serde_json::Value,
    call: Arc<dyn Call>,
) -> Result<Outcome> {
    super::run(limits, stopped_clock, source, input, call)
}

/// A clock that moves one millisecond each time it is read. Every run has a
/// thread of its own, so every run starts at the same moment.
fn ticking() -> Instant {
    thread_local! {
        static READS: Cell<u64> = const { Cell::new(0) };
    }
    let read = READS.with(|reads| reads.replace(reads.get() + 1));
    stopped_clock() + Duration::from_millis(read)
}

fn eval(source: &str) -> Result<Outcome> {
    run(
        Limits::default(),
        source,
        serde_json::json!({}),
        Arc::new(Silent),
    )
}

fn at(limits: Limits, source: &str) -> Outcome {
    run(limits, source, serde_json::json!({}), Arc::new(Silent)).expect("stopped, not crashed")
}

struct Echo;

impl Call for Echo {
    fn allowed(&self, action: &str) -> std::result::Result<(), String> {
        if action == "products.get" {
            Ok(())
        } else {
            Err("scripts.not_granted".into())
        }
    }

    fn call(
        &self,
        action: &str,
        input: serde_json::Value,
    ) -> std::result::Result<serde_json::Value, String> {
        if action == "products.get" {
            Ok(input)
        } else {
            Err("scripts.not_granted".into())
        }
    }
}
