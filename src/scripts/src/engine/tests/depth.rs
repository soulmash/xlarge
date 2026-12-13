use super::*;

fn assert_too_deep(source: &str) {
    let out = eval(source).expect("the process stays up");
    assert_eq!(
        out.ended,
        Ended::Depth,
        "{source}\n{:?} {:?}",
        out.ended,
        out.answer
    );
    assert_eq!(out.answer["code"], "scripts.too_deep");
}

/// `==` and `!=` on a deep array or map used to abort the process
/// (`thread 'script' has overflowed its stack`). Measured on rhai 1.27.0:
/// 2048 levels already overflow the 2 MiB script stack inside Rhai's own
/// `==`, and 6000 is the depth from the report. A literal and an index or
/// property write cannot be hooked. The run is refused and the process
/// stays up.
#[test]
fn a_deep_compare_is_refused_and_the_process_stays_up() {
    for source in [
        r#"let a = []; for i in 0..6000 { a = [a]; } try { a == a } catch (err) { "caught" }"#,
        r#"let a = []; for i in 0..6000 { a = [a]; } a != a"#,
        r#"let m = #{}; for i in 0..2048 { m = #{ k: m }; } m == m"#,
        r#"let m = #{}; for i in 0..2048 { m = #{ k: m }; } m != m"#,
        r#"let a = []; for i in 0..2048 { if i % 2 == 0 { a = #{ k: a }; } else { a = [a]; } } a == a"#,
        r#"let a = [0]; for i in 0..2048 { let b = [0]; b[0] = a; a = b; } a == a"#,
        r#"let a = [0]; for i in 0..2048 { let b = [0]; b[0] = a; a = b; } a != a"#,
        r#"let m = #{}; for i in 0..2048 { m = #{ k: m }; } let n = #{ a: 0 }; n.a = m; n == n"#,
    ] {
        assert_too_deep(source);
    }
}

/// The script that uses the most stack the caps allow: a function that calls
/// itself to [`CALL_DEPTH`], each call inside an expression nested as deep as
/// the parser takes, under one more such expression. Nothing is called, so the
/// stack is the interpreter's own. On the 2 MiB the thread once had this ended
/// the process, in a release build on Linux too.
///
/// It runs on half of [`SCRIPT_STACK`]: what is left is the margin.
#[test]
fn a_script_nested_to_every_cap_has_twice_the_stack_it_needs() {
    let nested = |top: usize, body: usize, calls: usize| {
        format!(
            "fn f(n) {{ if n <= 0 {{ return 0; }} if {}f(n - 1) == 1 {{ 1 }} }} {}f({calls})",
            "!".repeat(body),
            "!".repeat(top),
        )
    };
    let parses = |top, body| match eval(&nested(top, body, 0)) {
        Ok(_) => true,
        // `!` of a number is an error too. The parser's own is the one meant.
        Err(err) => !err
            .params
            .get("because")
            .is_some_and(|why| why.contains("maximum complexity")),
    };
    let body = (1..200).take_while(|n| parses(0, *n)).count();
    let top = (1..200).take_while(|n| parses(*n, body)).count();
    assert!((4..199).contains(&body), "{body} levels in a function");
    assert!((4..199).contains(&top), "{top} levels in the script");

    let out = run_on(
        SCRIPT_STACK / 2,
        Limits::default(),
        stopped_clock,
        &nested(top, body, CALL_DEPTH + 1),
        serde_json::json!({}),
        Arc::new(Silent),
    )
    .expect("the process stays up");
    // Every call was made, and the one past the cap was refused.
    assert_eq!(out.ended, Ended::Depth, "{:?} {:?}", out.ended, out.answer);
}

/// Within the cap, compare still means what it says. Thirty-two levels is
/// the deepest a write may build, and that value still compares.
#[test]
fn arrays_and_maps_compare_within_the_cap() {
    let out = eval(
        r#"
            let numbers = 1 == 1 && 1 != 2;
            let same = [1, [2]] == [1, [2]];
            let different = [1, [2]] == [1, [3]];
            let not_same = [1] != [1];
            let not_different = [1] != [2];
            let maps = #{ b: [2], a: 1 } == #{ a: 1, b: [2] };
            let map_ne = #{ a: 1 } != #{ a: 2 };
            let nested = [#{ a: 1 }] == [#{ a: 1 }];
            let a = [];
            for i in 0..32 { let b = []; b.push(a); a = b; }
            #{
                numbers: numbers,
                same: same,
                different: different,
                not_same: not_same,
                not_different: not_different,
                maps: maps,
                map_ne: map_ne,
                nested: nested,
                at_cap: a == a
            }
            "#,
    )
    .expect("the process stays up");
    assert_eq!(out.ended, Ended::Ok, "{:?}", out.answer);
    assert_eq!(out.answer["numbers"], true);
    assert_eq!(out.answer["same"], true);
    assert_eq!(out.answer["different"], false);
    assert_eq!(out.answer["not_same"], false);
    assert_eq!(out.answer["not_different"], true);
    assert_eq!(out.answer["maps"], true);
    assert_eq!(out.answer["map_ne"], true);
    assert_eq!(out.answer["nested"], true);
    assert_eq!(out.answer["at_cap"], true);
}

/// `push`, `insert`, `set`, `+=` and the map writes add a level. Past the
/// cap the write is refused, before a later compare could walk it.
#[test]
fn a_deep_write_is_refused() {
    for source in [
        r#"let a = []; for i in 0..6000 { let b = []; b.push(a); a = b; } 1"#,
        r#"let a = []; for i in 0..6000 { let b = []; b.insert(0, a); a = b; } 1"#,
        r#"let a = []; for i in 0..6000 { let b = []; b += [a]; a = b; } 1"#,
        r#"let a = []; for i in 0..6000 { let b = [0]; b.set(0, a); a = b; } 1"#,
        r#"let a = []; for i in 0..6000 { let b = []; b.pad(1, a); a = b; } 1"#,
        r#"let m = #{}; for i in 0..6000 { let n = #{}; n.set("k", m); m = n; } 1"#,
        r#"let m = #{}; for i in 0..6000 { let n = #{}; n += #{ k: m }; m = n; } 1"#,
        r#"let m = #{}; for i in 0..6000 { let n = #{}; n.fill_with(#{ k: m }); m = n; } 1"#,
    ] {
        assert_too_deep(source);
    }
}

/// A nest built by a literal and left in a variable, never read again, is
/// refused at the end of the run: the read guard never saw it.
#[test]
fn a_deep_value_left_in_a_variable_is_refused() {
    assert_too_deep(r#"let a = []; for i in 0..6000 { a = [a]; } 1"#);
    assert_too_deep(r#"let m = #{}; for i in 0..6000 { m = #{ k: m }; } 1"#);
}

/// `f = |x| f` used to capture `f` and cycle through a shared value.
/// Capturing closures are off, so this is an ordinary function and the
/// process stays up. No grant is still a refusal. A grant returns the value.
#[test]
fn a_cyclic_function_does_not_abort_the_process() {
    let refused = run(
        Limits::default(),
        r#"let f = 0; f = |x| f; call("x.y", #{ a: f })"#,
        serde_json::json!({}),
        Arc::new(Silent),
    )
    .expect("the process stays up");
    assert_eq!(
        refused.ended,
        Ended::Refused,
        "{:?} {:?}",
        refused.ended,
        refused.log
    );
    let granted = run(
        Limits::default(),
        r#"let f = 0; f = |x| f; call("products.get", #{ a: f })"#,
        serde_json::json!({}),
        Arc::new(Echo),
    )
    .expect("the process stays up");
    assert_eq!(
        granted.ended,
        Ended::Ok,
        "{:?} {:?}",
        granted.ended,
        granted.log
    );
}

/// Sixty copies of one curried million-element array were about a gigabyte.
/// `curry` is not a script word, so the copies never start. Measured on
/// rhai 1.27.0: `calc_data_sizes` counts none of a function's captures.
fn assert_curry_is_not_a_script_word(source: &str) {
    // A disabled keyword is not a property name. Measured on rhai 1.27.0:
    // `Fn("x").curry(b)` is "Syntax error: Expecting name of a property",
    // and the pad never runs.
    let err = eval(source).expect_err("curry is not a script word");
    assert_eq!(err.code, "scripts.error", "{err:?}");
    let because = err.params.get("because").map(String::as_str).unwrap_or("");
    assert!(because.contains("Syntax error"), "{err:?}");
}

#[test]
fn a_curried_capture_is_not_copied_by_push() {
    assert_curry_is_not_a_script_word(
        r#"let b = []; b.pad(1000000, 0); let f = Fn("x").curry(b); let a = []; for i in 0..60 { a.push(f); } a.len()"#,
    );
}

#[test]
fn a_curried_capture_is_not_copied_by_an_array_literal() {
    let slots = (0..60).map(|_| "f").collect::<Vec<_>>().join(", ");
    assert_curry_is_not_a_script_word(&format!(
        r#"let b = []; b.pad(1000000, 0); let f = Fn("x").curry(b); let a = [{slots}]; a.len()"#
    ));
}

#[test]
fn a_curried_capture_is_not_copied_by_a_map_insert() {
    let keys = (0..60)
        .map(|i| format!("\"k{i}\""))
        .collect::<Vec<_>>()
        .join(", ");
    assert_curry_is_not_a_script_word(&format!(
        "let b = []; b.pad(1000000, 0); let f = Fn(\"x\").curry(b); let keys = [{keys}]; let m = #{{}}; for k in keys {{ m[k] = f; }} m.len()"
    ));
}

/// The same shape, with a closure instead of `curry`. The closure does not
/// hold the array, so sixty copies stay one array and the length comes back.
fn assert_closure_does_not_copy_its_capture(source: &str) {
    let out = eval(source).expect("a closure does not copy a capture");
    assert_eq!(out.ended, Ended::Ok, "{out:?}");
    assert_eq!(out.answer, serde_json::json!(60), "{out:?}");
}

#[test]
fn a_closure_does_not_capture_an_outer_value() {
    let err =
        eval(r#"let b = [1, 2, 3]; [0].map(|x| b)"#).expect_err("a closure does not capture b");
    assert_eq!(err.code, "scripts.error", "{err:?}");
}

#[test]
fn a_closure_capture_is_not_copied_by_push() {
    assert_closure_does_not_copy_its_capture(
        r#"let b = []; b.pad(1000000, 0); let f = |x| b; let a = []; for i in 0..60 { a.push(f); } a.len()"#,
    );
}

#[test]
fn a_closure_capture_is_not_copied_by_an_array_literal() {
    let slots = (0..60).map(|_| "f").collect::<Vec<_>>().join(", ");
    assert_closure_does_not_copy_its_capture(&format!(
        r#"let b = []; b.pad(1000000, 0); let f = |x| b; let a = [{slots}]; a.len()"#
    ));
}

#[test]
fn a_closure_capture_is_not_copied_by_a_map_insert() {
    let keys = (0..60)
        .map(|i| format!("\"k{i}\""))
        .collect::<Vec<_>>()
        .join(", ");
    assert_closure_does_not_copy_its_capture(&format!(
        "let b = []; b.pad(1000000, 0); let f = |x| b; let keys = [{keys}]; let m = #{{}}; for k in keys {{ m[k] = f; }} m.len()"
    ));
}
