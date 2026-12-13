//! The engine a run gets, and the `call` word that reaches the registry.

use super::*;

use std::time::Instant;

use rhai::packages::{
    ArithmeticPackage, BasicArrayPackage, BasicFnPackage, BasicIteratorPackage, BasicMapPackage,
    BasicMathPackage, BasicStringPackage, LogicPackage, Package,
};
use rhai::{Dynamic, Engine, EvalAltResult, ImmutableString, Map, Position};

pub(super) fn sandboxed(limits: Limits, now: Now, start: Instant) -> Engine {
    let mut engine = Engine::new_raw();
    engine.register_global_module(ArithmeticPackage::new().as_shared_module());
    engine.register_global_module(LogicPackage::new().as_shared_module());
    engine.register_global_module(BasicIteratorPackage::new().as_shared_module());
    engine.register_global_module(BasicArrayPackage::new().as_shared_module());
    engine.register_global_module(BasicMapPackage::new().as_shared_module());
    engine.register_global_module(BasicStringPackage::new().as_shared_module());
    engine.register_global_module(BasicFnPackage::new().as_shared_module());
    engine.register_global_module(BasicMathPackage::new().as_shared_module());

    engine.disable_symbol("eval");
    engine.disable_symbol("import");
    // `call` is Rhai's keyword for calling a function pointer. Disabled so
    // the registry door can be `call(action, input)` as spec 135 names it.
    engine.disable_symbol("call");
    // `no_closure` stops a closure from capturing a value. It does not remove
    // `Fn("x").curry(...)` (measured on rhai 1.27.0, `func/call.rs`). A curried
    // value is copied with the pointer, and Rhai's size check ignores it.
    engine.disable_symbol("curry");
    // A caught halt is still the code, so `catch (err) { "caught " + err }`
    // shows what the door refused. The kind is the value, not these words.
    // `+` does not fall through to `to_string` for a custom type.
    engine.register_fn("to_string", halt_text);
    engine.register_fn("+", add_halt);
    engine
        .register_custom_syntax(
            ["call", "(", "$expr$", ",", "$expr$", ")"],
            false,
            |context, inputs| {
                let action = context.eval_expression_tree(&inputs[0])?;
                let input = context.eval_expression_tree(&inputs[1])?;
                let action = action.into_immutable_string().map_err(|got| {
                    EvalAltResult::ErrorMismatchDataType(
                        "string".into(),
                        got.into(),
                        Position::NONE,
                    )
                })?;
                let map = input.try_cast::<Map>().ok_or_else(|| {
                    EvalAltResult::ErrorMismatchDataType(
                        "map".into(),
                        "value".into(),
                        Position::NONE,
                    )
                })?;
                native_call(action, map)
            },
        )
        .expect("call syntax");
    engine.set_max_operations(limits.operations);
    engine.set_max_call_levels(limits.depth);
    engine.set_max_string_size(limits.string);
    engine.set_max_array_size(limits.array);
    engine.set_max_map_size(limits.map);
    // The argument is Rhai's counter. For a closure given to a native that
    // counter is a copy (`_call_fn_raw` clones the run state) and, without
    // `atomic_ops_count`, the copy is dropped. Progress still fires once per
    // operation on this same engine, so the count kept here is the run's.
    // Measured on rhai 1.27.0.
    engine.on_progress(move |_| {
        if OVER_STRING.with(|n| n.get()) {
            return Some(Dynamic::UNIT);
        }
        let used = OPS.with(|n| {
            let next = n.get().saturating_add(1);
            n.set(next);
            next
        });
        if used > limits.operations {
            return Some(Dynamic::from("scripts.too_many_operations"));
        }
        if now().saturating_duration_since(start) >= limits.wall {
            Some(Dynamic::from("scripts.too_long"))
        } else {
            None
        }
    });
    // Rhai 1.27.0 has no hook on a variable write and none on an array or map
    // literal, so `a = [a]` and `b[0] = a` cannot be refused at the call. It
    // does call this before every variable read, and a value can only grow by
    // being read: a literal or an index write is fed from one. The walk stops
    // at the cap, so the check costs at most `depth` steps. A nest one level
    // past the cap is therefore refused at the read that feeds the next one,
    // and no value far past the cap is ever built. Measured on rhai 1.27.0:
    // each step of `a = [a]` deep-cloned the value (`Dynamic` holds an array
    // as a `Box`, `types/dynamic.rs`) and re-walked it for the size limits
    // (`calc_data_sizes`, `eval/expr.rs`), so a 6000-deep nest took seconds.
    #[allow(deprecated)]
    engine.on_var(|name, _index, context| {
        if let Some(value) = context.scope().get(name)
            && let Some(stop) = exceeds(value, 0, depth_cap())
        {
            return Err(too_deep(stop));
        }
        Ok(None)
    });
    engine.on_print(|s| LOG.with(|log| log.borrow_mut().push(s)));
    engine.on_debug(|s, _, _| LOG.with(|log| log.borrow_mut().push_debug(s)));
    // `new_raw` leaves fast operators on. That path runs the built-in array
    // `+=`, which appends and returns before any check of the grown array, and
    // then skips the check the slow path would do. Off, so the guarded `+=`
    // above is the one a script reaches.
    engine.set_fast_operators(false);
    guard_growth(&mut engine);
    engine
}

fn native_call(
    action: ImmutableString,
    input: Map,
) -> std::result::Result<Dynamic, Box<EvalAltResult>> {
    let used = CALLS.with(|n| {
        let next = n.get().saturating_add(1);
        n.set(next);
        next
    });
    let most = MOST.with(|n| n.get());
    if used > most {
        return Err(halt(Halt::Calls));
    }
    let call = CALL.with(|slot| slot.borrow().clone());
    let Some(call) = call else {
        return Err(Box::new(EvalAltResult::ErrorRuntime(
            Dynamic::from("scripts.no_door"),
            Position::NONE,
        )));
    };
    // The grant, before any walk. An ungranted call does not measure a value
    // a script built to overflow the stack.
    match call.allowed(action.as_str()) {
        Ok(()) => {}
        Err(err) if err == "scripts.not_granted" => return Err(halt(Halt::Refused)),
        Err(err) if err == "scripts.needs_the_person" => return Err(halt(Halt::NeedsPerson)),
        Err(err) => {
            return Err(Box::new(EvalAltResult::ErrorRuntime(
                Dynamic::from(err),
                Position::NONE,
            )));
        }
    }
    let limits = run_limits();
    let value = Dynamic::from(input);
    if let Some(stop) = exceeds(&value, 0, limits.depth) {
        return Err(too_deep(stop));
    }
    let (arrays, maps, bytes) = measure(&value);
    if arrays > limits.array || maps > limits.map || bytes > limits.string {
        return Err(too_large("Size of value"));
    }
    let input = match dynamic_to_json(&value) {
        Ok(input) => input,
        Err(stop) => return Err(too_deep(stop)),
    };
    match call.call(action.as_str(), input) {
        Ok(value) => Ok(json_to_dynamic(&value)),
        // The door's refusal is its own value. A script that throws the same
        // words is a string, and stays an error.
        Err(err) if err == "scripts.not_granted" => Err(halt(Halt::Refused)),
        Err(err) if err == "scripts.needs_the_person" => Err(halt(Halt::NeedsPerson)),
        Err(err) => Err(Box::new(EvalAltResult::ErrorRuntime(
            Dynamic::from(err),
            Position::NONE,
        ))),
    }
}
