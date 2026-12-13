use super::*;

#[test]
fn an_answer_past_64_kib_is_replaced() {
    let small = eval("\"ok\"").expect("it runs");
    assert_eq!(small.answer, serde_json::json!("ok"));
    let big = "x".repeat(70_000);
    let out = eval(&format!("\"{big}\"")).expect("it runs");
    assert_eq!(out.ended, Ended::Ok, "{:?}", out.answer);
    assert_eq!(
        out.answer,
        serde_json::json!({ "value": "answer too large" }),
        "len {}",
        out.answer.to_string().len()
    );
}

#[test]
fn a_one_plus_one_is_two() {
    let out = eval("1 + 1").expect("it runs");
    assert_eq!(out.ended, Ended::Ok);
    assert_eq!(out.answer, serde_json::json!(2));
}

#[test]
fn print_goes_to_the_run_log() {
    let out = eval("print(\"hello\"); 1").expect("it runs");
    assert!(
        out.log.iter().any(|line| line.contains("hello")),
        "{:?}",
        out.log
    );
}

#[test]
fn eval_is_not_a_function() {
    let err = eval("eval(\"1\")").expect_err("eval is off");
    assert_eq!(err.code, "scripts.error", "{err:?}");
}

#[test]
fn import_is_not_a_statement() {
    let err = eval("import \"std\"; 1").expect_err("import is off");
    assert_eq!(err.code, "scripts.error", "{err:?}");
}

#[test]
fn timestamp_is_not_there() {
    let err = eval("timestamp()").expect_err("no clock");
    assert_eq!(err.code, "scripts.error", "{err:?}");
}

#[test]
fn rand_is_not_there() {
    let err = eval("rand()").expect_err("no randomness");
    assert_eq!(err.code, "scripts.error", "{err:?}");
}

#[test]
fn digest_is_hex_of_the_text() {
    let a = digest("let x = 1;");
    let b = digest("let x = 1;");
    let c = digest("let x = 2;");
    assert_eq!(a, b);
    assert_ne!(a, c);
    assert_eq!(a.len(), 64);
}
