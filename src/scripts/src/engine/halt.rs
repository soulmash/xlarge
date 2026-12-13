//! Why a run stopped, and the code a stopped run carries.

use super::*;

use rhai::{Dynamic, EvalAltResult, ImmutableString, Position};

/// Why this engine stopped a run, carried as the runtime value so a thrown
/// string of the same words is not one of these.
#[derive(Clone, Copy)]
pub(super) enum Halt {
    Refused,
    NeedsPerson,
    Calls,
}

fn halt_code(why: Halt) -> &'static str {
    match why {
        Halt::Refused => "scripts.not_granted",
        Halt::NeedsPerson => "scripts.needs_the_person",
        Halt::Calls => "scripts.too_many_calls",
    }
}

pub(super) fn halt_text(why: Halt) -> ImmutableString {
    halt_code(why).into()
}

pub(super) fn add_halt(left: ImmutableString, why: Halt) -> ImmutableString {
    format!("{left}{}", halt_code(why)).into()
}

pub(super) fn halt(why: Halt) -> Box<EvalAltResult> {
    Box::new(EvalAltResult::ErrorRuntime(
        Dynamic::from(why),
        Position::NONE,
    ))
}

/// The error under every function and module wrapper. Rhai wraps a catchable
/// error from a script function or a closure; the limit errors are not wrapped.
fn halt_of(err: &EvalAltResult) -> Option<Halt> {
    match err.unwrap_inner() {
        EvalAltResult::ErrorRuntime(value, _) => value.clone().try_cast::<Halt>(),
        _ => None,
    }
}

pub(super) fn classify(err: &EvalAltResult) -> (Ended, &'static str) {
    // A closure given to `map` wraps a limit in `ErrorInFunctionCall`. The
    // kind is the inner error. An index past the end stays a script error.
    let err = err.unwrap_inner();
    if matches!(err, EvalAltResult::ErrorTooManyOperations(_)) {
        return (Ended::Operations, "scripts.too_many_operations");
    }
    if let EvalAltResult::ErrorTerminated(token, _) = err {
        let text = token.clone().into_string().unwrap_or_default();
        if text == "scripts.too_many_operations" {
            return (Ended::Operations, "scripts.too_many_operations");
        }
        return (Ended::Time, "scripts.too_long");
    }
    if matches!(
        err,
        EvalAltResult::ErrorDataTooLarge(_, _)
            | EvalAltResult::ErrorParsing(rhai::ParseErrorType::LiteralTooLarge(_, _), _)
    ) {
        return (Ended::Memory, "scripts.too_much_memory");
    }
    if matches!(err, EvalAltResult::ErrorStackOverflow(_)) {
        return (Ended::Depth, "scripts.too_deep");
    }
    match halt_of(err) {
        Some(Halt::Refused) => (Ended::Refused, "scripts.not_granted"),
        Some(Halt::NeedsPerson) => (Ended::Refused, "scripts.needs_the_person"),
        Some(Halt::Calls) => (Ended::Calls, "scripts.too_many_calls"),
        None => (Ended::Error, "scripts.error"),
    }
}

pub(super) fn plain_message(err: &EvalAltResult) -> Option<String> {
    let text = err.to_string();
    if text.is_empty() { None } else { Some(text) }
}
