use super::*;

#[test]
fn a_call_that_was_not_granted_is_refused() {
    let out = run(
        Limits::default(),
        r#"call("partners.create", #{ "name": "x" })"#,
        serde_json::json!({}),
        Arc::new(Echo),
    )
    .expect("stopped");
    assert_eq!(out.ended, Ended::Refused, "{:?} {:?}", out.ended, out.log);
}

/// A script's own `throw` is an error even when the text is a code we use.
/// The refusal is the door's error kind, not a phrase in the message.
#[test]
fn a_thrown_not_granted_is_an_error() {
    let err = eval(r#"throw "not_granted""#).expect_err("a thrown string is not a refusal");
    assert_eq!(err.code, "scripts.error", "{err:?}");
}

/// Rhai wraps an error from inside a script function. The refusal is the
/// inner kind, two calls deep, not a plain runtime error.
#[test]
fn classified_refusal_inside_a_function() {
    let out = run(
        Limits::default(),
        r#"fn inner() { call("partners.create", #{ "name": "x" }); }
               fn outer() { inner(); }
               outer()"#,
        serde_json::json!({}),
        Arc::new(Echo),
    )
    .expect("stopped");
    assert_eq!(out.ended, Ended::Refused, "{:?} {:?}", out.ended, out.log);
    assert_eq!(out.answer["code"], "scripts.not_granted");
}

/// A closure is a script function too, and wraps the same way.
#[test]
fn classified_refusal_inside_a_closure() {
    let out = run(
        Limits::default(),
        r#"[1].map(|v| call("partners.create", #{ "name": "x" }))"#,
        serde_json::json!({}),
        Arc::new(Echo),
    )
    .expect("stopped");
    assert_eq!(out.ended, Ended::Refused, "{:?} {:?}", out.ended, out.log);
}

/// An index past the end is a script mistake, not the memory ceiling.
#[test]
fn classified_index_past_the_end() {
    let err = eval("let a = [1]; a[5];").expect_err("an index is not memory");
    assert_eq!(err.code, "scripts.error", "{err:?}");
}

struct Confirm;

impl Call for Confirm {
    fn allowed(&self, action: &str) -> std::result::Result<(), String> {
        if action == "products.archive" {
            Err("scripts.needs_the_person".into())
        } else {
            Err("scripts.not_granted".into())
        }
    }

    fn call(
        &self,
        action: &str,
        _input: serde_json::Value,
    ) -> std::result::Result<serde_json::Value, String> {
        if action == "products.archive" {
            Err("scripts.needs_the_person".into())
        } else {
            Err("scripts.not_granted".into())
        }
    }
}

/// A confirm the person must do is a refusal, including from inside a
/// function, and the code stays `scripts.needs_the_person`.
#[test]
fn classified_confirm_needs_the_person() {
    let out = run(
        Limits::default(),
        r#"fn step() { call("products.archive", #{ "id": "p1" }); } step()"#,
        serde_json::json!({}),
        Arc::new(Confirm),
    )
    .expect("stopped");
    assert_eq!(out.ended, Ended::Refused, "{:?} {:?}", out.ended, out.log);
    assert_eq!(out.answer["code"], "scripts.needs_the_person");
}

/// Catching that refusal still shows the code. A thrown copy of the words
/// is an error, not a refusal.
#[test]
fn classified_caught_confirm_keeps_its_code() {
    let out = run(
        Limits::default(),
        r#"let mark = ""; try { call("products.archive", #{}); } catch (err) { mark = "caught " + err; } mark"#,
        serde_json::json!({}),
        Arc::new(Confirm),
    )
    .expect("it runs");
    assert_eq!(out.ended, Ended::Ok, "{:?} {:?}", out.ended, out.answer);
    let text = out.answer.as_str().unwrap_or("");
    assert!(
        text.contains("scripts.needs_the_person"),
        "{text} {:?}",
        out.answer
    );
}

#[test]
fn classified_thrown_needs_the_person_is_an_error() {
    let err =
        eval(r#"throw "scripts.needs_the_person""#).expect_err("a thrown string is not a refusal");
    assert_eq!(err.code, "scripts.error", "{err:?}");
}

#[test]
fn a_granted_call_returns_its_answer() {
    let out = run(
        Limits::default(),
        r#"call("products.get", #{ "id": "p1" })"#,
        serde_json::json!({}),
        Arc::new(Echo),
    )
    .expect("it runs");
    assert_eq!(out.ended, Ended::Ok);
    assert_eq!(out.answer["id"], "p1");
}

/// A value nested past the call-depth cap, handed to `call` with no grant,
/// used to walk `dynamic_to_json` before the grant and abort the process.
/// The nest is now refused while it is built, before the call is reached
/// and before the grant is read. The process stays up.
#[test]
fn a_deep_call_with_no_grant_is_refused() {
    let out = run(
        Limits::default(),
        r#"let a = []; for i in 0..6000 { a = [a]; } call("x.y", #{ a: a })"#,
        serde_json::json!({}),
        Arc::new(Silent),
    )
    .expect("the process stays up");
    assert_eq!(out.ended, Ended::Depth, "{:?} {:?}", out.ended, out.log);
    assert_eq!(out.answer["code"], "scripts.too_deep");
}

/// The same nest, on a call the door would accept. Refused for depth
/// while it is built, before it is turned into JSON.
#[test]
fn a_deep_call_input_is_refused_for_depth() {
    let out = run(
        Limits::default(),
        r#"let a = []; for i in 0..6000 { a = [a]; } call("products.get", #{ a: a })"#,
        serde_json::json!({}),
        Arc::new(Echo),
    )
    .expect("the process stays up");
    assert_eq!(out.ended, Ended::Depth, "{:?} {:?}", out.ended, out.log);
    assert_eq!(out.answer["code"], "scripts.too_deep");
}

#[test]
fn too_many_registry_calls_are_stopped() {
    let out = run(
        Limits {
            calls: 2,
            ..Limits::default()
        },
        r#"call("products.get", #{}); call("products.get", #{}); call("products.get", #{})"#,
        serde_json::json!({}),
        Arc::new(Echo),
    )
    .expect("stopped");
    assert_eq!(out.ended, Ended::Calls, "{:?} {:?}", out.ended, out.log);
}
