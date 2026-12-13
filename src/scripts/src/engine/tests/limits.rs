use super::*;

#[test]
fn a_loop_past_the_operation_limit_is_stopped() {
    let out = at(
        Limits {
            operations: 1_000,
            ..Limits::default()
        },
        "loop { }",
    );
    assert_eq!(
        out.ended,
        Ended::Operations,
        "{:?} {:?}",
        out.ended,
        out.log
    );
    assert!(
        out.log
            .iter()
            .any(|line| line.contains("too_many_operations")),
        "{:?}",
        out.log
    );
}

/// `map` calls the closure from a native. Rhai 1.27.0 counts those
/// operations on a copy of the run's counter and drops the copy, so a
/// closure can run far past the cap and still return. The cap applies
/// there too, and the stop is named operations, not `scripts.error`.
#[test]
fn a_closure_given_to_map_spends_the_operation_cap() {
    let out = at(
        Limits {
            operations: 2_000,
            ..Limits::default()
        },
        "let a = []; a.pad(100000, 0); a.map(|v| v + 1)",
    );
    assert_eq!(
        out.ended,
        Ended::Operations,
        "{:?} {:?}",
        out.ended,
        out.log
    );
    assert_eq!(out.answer["code"], "scripts.too_many_operations");
}

/// One closure that never returns does hit a limit, on the copy of the
/// counter. Rhai wraps that as the `map` call, and the run used to record
/// `scripts.error`. The kind stays operations or time.
#[test]
fn a_limit_inside_a_closure_keeps_its_kind() {
    let source = "let a = [1]; a.map(|v| { loop { } })";
    let out = at(Limits::default(), source);
    assert_eq!(out.ended, Ended::Operations, "{:?}", out.log);
    assert_eq!(out.answer["code"], "scripts.too_many_operations");
    let out = on_a_ticking_clock(source);
    assert_eq!(out.ended, Ended::Time, "{:?}", out.log);
    assert_eq!(out.answer["code"], "scripts.too_long");
}

fn on_a_ticking_clock(source: &str) -> Outcome {
    super::super::run(
        Limits::default(),
        ticking,
        source,
        serde_json::json!({}),
        Arc::new(Silent),
    )
    .expect("stopped, not crashed")
}

#[test]
fn a_huge_string_is_stopped() {
    let out = at(
        Limits {
            string: 64,
            ..Limits::default()
        },
        "let s = \"xxxxxxxx\"; loop { s = s + s; }",
    );
    assert_eq!(out.ended, Ended::Memory, "{:?} {:?}", out.ended, out.log);
}

#[test]
fn a_huge_array_is_stopped() {
    let out = at(
        Limits {
            array: 8,
            ..Limits::default()
        },
        "let a = [1]; loop { a.push(1); }",
    );
    assert_eq!(out.ended, Ended::Memory, "{:?} {:?}", out.ended, out.log);
}

#[test]
fn a_huge_map_is_stopped() {
    let out = at(
        Limits {
            map: 8,
            ..Limits::default()
        },
        "#{ a: 1, b: 2, c: 3, d: 4, e: 5, f: 6, g: 7, h: 8, i: 9 }",
    );
    assert_eq!(out.ended, Ended::Memory, "{:?} {:?}", out.ended, out.log);
}

#[test]
fn deep_recursion_is_stopped() {
    let out = at(
        Limits {
            depth: 4,
            ..Limits::default()
        },
        "fn nest() { nest(); } nest();",
    );
    assert_eq!(out.ended, Ended::Depth, "{:?} {:?}", out.ended, out.log);
}

#[test]
fn a_run_past_the_wall_is_stopped() {
    let out = on_a_ticking_clock("loop { }");
    assert_eq!(out.ended, Ended::Time, "{:?}", out.log);
    assert_eq!(out.answer["code"], "scripts.too_long");
    // The clock is read once more, for how long the run took.
    assert_eq!(out.elapsed, Duration::from_millis(2_001));
}

/// The limits a server runs to. A test's clock is not one of them.
#[test]
fn a_run_has_two_seconds_and_a_caller_cannot_ask_for_more() {
    assert_eq!(Limits::default().wall, Duration::from_secs(2));
    let asked = Limits {
        wall: Duration::from_secs(60),
        ..Limits::default()
    };
    assert_eq!(Limits::default().capped(asked).wall, Duration::from_secs(2));
}

#[test]
fn a_run_log_stops_at_one_mebibyte_and_says_so_once() {
    // 2^18 bytes, printed and debugged eight times each: about four mebibytes
    // if nothing drops a line. The cap is one mebibyte, then one notice.
    let out = eval(
        r#"
            let s = "x";
            let i = 0;
            while i < 18 { s += s; i += 1; }
            let n = 0;
            while n < 8 { print(s); debug(s); n += 1; }
            1
            "#,
    )
    .expect("the script finishes");
    let bytes: usize = out.log.iter().map(|line| line.len()).sum();
    assert!(
        bytes <= 1024 * 1024 + "log truncated".len(),
        "log is {bytes} bytes: {:?}",
        out.log.last()
    );
    assert_eq!(
        out.log
            .iter()
            .filter(|line| line.as_str() == "log truncated")
            .count(),
        1,
        "{:?}",
        out.log.last()
    );
}

#[test]
fn a_run_log_stops_after_too_many_lines() {
    // Just past the line cap, and inside the operation cap, so the log's
    // last line is the notice and not a limit the run then hit.
    let out = eval(&format!(
        "let n = 0; while n < {} {{ print(\"x\"); n += 1; }} 1",
        LOG_MAX_LINES + 20
    ))
    .expect("the script finishes");
    assert_eq!(out.ended, Ended::Ok, "{:?}", out.log.last());
    assert_eq!(out.log.len(), LOG_MAX_LINES + 1, "{:?}", out.log.last());
    assert_eq!(out.log.last().map(String::as_str), Some(LOG_TRUNCATED));
}

/// `debug` stays in the run log, and it stops at 64 KiB of its own text.
/// Twelve lines of 8 KiB are under the one-mebibyte log, so without that
/// cap every one of them is kept. A `print` after the cap still lands.
#[test]
fn a_debug_log_stops_at_64_kib_and_a_print_after_it_still_lands() {
    let out = eval(
        r#"
            let s = "x";
            let i = 0;
            while i < 13 { s += s; i += 1; }
            debug("ok");
            let n = 0;
            while n < 12 { debug(s); n += 1; }
            print("still");
            1
            "#,
    )
    .expect("the script finishes");
    assert_eq!(out.ended, Ended::Ok, "{:?}", out.log.last());
    assert!(
        out.log.iter().any(|line| line.contains("ok")),
        "a short debug is kept: {:?}",
        out.log
    );
    assert!(
        out.log.iter().any(|line| line == "still"),
        "a print after the cap still lands: {:?}",
        out.log
    );
    let debug_bytes: usize = out
        .log
        .iter()
        .filter(|line| line.starts_with('"'))
        .map(|line| line.len())
        .sum();
    assert!(
        debug_bytes <= DEBUG_MAX_BYTES,
        "debug text is {debug_bytes} bytes"
    );
    assert_eq!(
        out.log
            .iter()
            .filter(|line| line.as_str() == DEBUG_TRUNCATED)
            .count(),
        1,
        "{:?}",
        out.log
    );
}
