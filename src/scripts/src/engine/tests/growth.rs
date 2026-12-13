use super::*;

fn tight() -> Limits {
    Limits {
        string: 32,
        array: 4,
        ..Limits::default()
    }
}

#[test]
fn growth_replace_of_a_string_with_itself_is_refused() {
    // Eight bytes, each replaced by those same eight: 64 bytes, over the 32 cap.
    let out = at(
        tight(),
        r#"
            let s = "xxxxxxxx";
            s.replace("x", s);
            s
            "#,
    );
    assert_eq!(out.ended, Ended::Memory, "{:?} {:?}", out.ended, out.answer);
}

#[test]
fn growth_replace_char_with_a_string_is_refused() {
    let out = at(
        tight(),
        r#"
            let s = "xxxxxxxx";
            s.replace('x', s);
            s
            "#,
    );
    assert_eq!(out.ended, Ended::Memory, "{:?} {:?}", out.ended, out.answer);
}

#[test]
fn growth_replace_of_an_empty_needle_is_refused() {
    // An empty needle is inserted at every character boundary.
    let out = at(
        tight(),
        r#"
            let s = "abcdefgh";
            s.replace("", "yyyyyyyy");
            s
            "#,
    );
    assert_eq!(out.ended, Ended::Memory, "{:?} {:?}", out.ended, out.answer);
}

#[test]
fn growth_replace_of_a_short_string_still_works() {
    let out = at(
        tight(),
        r#"
            let s = "hello";
            s.replace("l", "L");
            s
            "#,
    );
    assert_eq!(out.ended, Ended::Ok, "{:?} {:?}", out.ended, out.answer);
    assert_eq!(out.answer, serde_json::json!("heLLo"));
}

#[test]
fn growth_split_on_empty_is_refused() {
    // "abcd".split("") is one piece per character, plus the two ends: 6, over 4.
    let out = at(
        tight(),
        r#"
            let s = "abcd";
            s.split("")
            "#,
    );
    assert_eq!(out.ended, Ended::Memory, "{:?} {:?}", out.ended, out.answer);
}

#[test]
fn growth_split_on_a_character_is_refused() {
    let out = at(
        tight(),
        r#"
            let s = "xxxx";
            s.split('x')
            "#,
    );
    assert_eq!(out.ended, Ended::Memory, "{:?} {:?}", out.ended, out.answer);
}

#[test]
fn growth_split_rev_on_empty_is_refused() {
    let out = at(
        tight(),
        r#"
            let s = "abcd";
            s.split_rev("")
            "#,
    );
    assert_eq!(out.ended, Ended::Memory, "{:?} {:?}", out.ended, out.answer);
}

#[test]
fn growth_splitn_is_refused_when_the_pieces_do_not_fit() {
    let out = at(
        tight(),
        r#"
            let s = "a-b-c-d-e";
            s.split("-", 100)
            "#,
    );
    assert_eq!(out.ended, Ended::Memory, "{:?} {:?}", out.ended, out.answer);
}

#[test]
fn growth_a_short_split_still_works() {
    let out = at(
        Limits {
            array: 8,
            ..tight()
        },
        r#"
            let s = "a-b";
            s.split("-")
            "#,
    );
    assert_eq!(out.ended, Ended::Ok, "{:?} {:?}", out.ended, out.answer);
    assert_eq!(out.answer, serde_json::json!(["a", "b"]));
}

#[test]
fn growth_pad_with_a_wide_character_is_refused() {
    // '€' is three bytes. Twelve characters would be 1 + 11 * 3 = 34, over 32.
    let out = at(
        tight(),
        r#"
            let s = "h";
            s.pad(12, '€');
            s
            "#,
    );
    assert_eq!(out.ended, Ended::Memory, "{:?} {:?}", out.ended, out.answer);
}

#[test]
fn growth_pad_with_a_string_is_refused() {
    // Twenty characters of a two-character, six-byte pad is well past 32 bytes.
    let out = at(
        tight(),
        r#"
            let s = "h";
            s.pad(20, "€€");
            s
            "#,
    );
    assert_eq!(out.ended, Ended::Memory, "{:?} {:?}", out.ended, out.answer);
}

#[test]
fn growth_pad_with_nothing_does_not_hang() {
    let out = at(
        tight(),
        r#"
            let s = "h";
            s.pad(100, "");
            s
            "#,
    );
    assert_eq!(out.ended, Ended::Ok, "{:?} {:?}", out.ended, out.answer);
    assert_eq!(out.answer, serde_json::json!("h"));
}

#[test]
fn growth_a_short_pad_still_works() {
    let out = at(
        tight(),
        r#"
            let s = "hi";
            s.pad(4, '!');
            s
            "#,
    );
    assert_eq!(out.ended, Ended::Ok, "{:?} {:?}", out.ended, out.answer);
    assert_eq!(out.answer, serde_json::json!("hi!!"));
}

#[test]
fn growth_to_chars_is_refused() {
    let out = at(
        tight(),
        r#"
            let s = "abcdef";
            s.to_chars()
            "#,
    );
    assert_eq!(out.ended, Ended::Memory, "{:?} {:?}", out.ended, out.answer);
}

#[test]
fn growth_append_past_the_cap_is_refused() {
    let out = at(
        tight(),
        r#"
            let a = [1, 2];
            a.append([3, 4, 5]);
            a
            "#,
    );
    assert_eq!(out.ended, Ended::Memory, "{:?} {:?}", out.ended, out.answer);
}

#[test]
fn growth_splice_past_the_cap_is_refused() {
    let out = at(
        tight(),
        r#"
            let a = [1, 2];
            a.splice(0, 0, [3, 4, 5]);
            a
            "#,
    );
    assert_eq!(out.ended, Ended::Memory, "{:?} {:?}", out.ended, out.answer);
}

#[test]
fn growth_splice_range_past_the_cap_is_refused() {
    let out = at(
        tight(),
        r#"
            let a = [1, 2];
            a.splice(0..0, [3, 4, 5]);
            a
            "#,
    );
    assert_eq!(out.ended, Ended::Memory, "{:?} {:?}", out.ended, out.answer);
}

#[test]
fn growth_splice_inclusive_range_past_the_cap_is_refused() {
    let out = at(
        tight(),
        r#"
            let a = [1, 2];
            a.splice(0..=0, [3, 4, 5, 6]);
            a
            "#,
    );
    assert_eq!(out.ended, Ended::Memory, "{:?} {:?}", out.ended, out.answer);
}

#[test]
fn growth_plus_of_arrays_is_refused() {
    let out = at(
        tight(),
        r#"
            let a = [1, 2] + [3, 4, 5];
            a
            "#,
    );
    assert_eq!(out.ended, Ended::Memory, "{:?} {:?}", out.ended, out.answer);
}

#[test]
fn growth_plus_assign_past_the_cap_is_refused() {
    // The built-in array `+=` keeps this array when fast operators are on.
    let out = at(
        tight(),
        r#"
            let a = [1, 2];
            a += [3, 4, 5];
            a
            "#,
    );
    assert_eq!(out.ended, Ended::Memory, "{:?} {:?}", out.ended, out.answer);
}

/// Padding with a curried function used to copy its captured array without
/// counting it. `curry` is not a script word, so that pad never runs.
#[test]
fn growth_pad_of_a_curried_function_is_refused() {
    let err = eval(
        r#"
            let b = [1, 2, 3, 4];
            let a = [];
            a.pad(4, Fn("x").curry(b));
            a
            "#,
    )
    .expect_err("curry is not a script word");
    assert_eq!(err.code, "scripts.error", "{err:?}");
}

/// A map's keys are strings. Two copies of a sixteen-byte key are past a
/// sixteen-byte cap even though the map holds no string values.
#[test]
fn growth_pad_of_a_map_counts_its_keys() {
    let out = at(
        Limits {
            array: 8,
            map: 8,
            string: 16,
            ..Limits::default()
        },
        r#"
            let m = #{};
            m["0123456789abcdef"] = 1;
            let a = [];
            a.pad(2, m);
            a
            "#,
    );
    assert_eq!(out.ended, Ended::Memory, "{:?} {:?}", out.ended, out.answer);
}

/// Printing an array or a map, and building one into a string, measures
/// first. The text of twenty eights is past a thirty-two byte cap.
#[test]
fn growth_printing_an_array_or_a_map_is_refused() {
    let limits = Limits {
        string: 32,
        array: 64,
        map: 8,
        ..Limits::default()
    };
    for source in [
        r#"let a = []; let i = 0; while i < 20 { a.push(i); i += 1; } a.to_string()"#,
        r#"let a = []; let i = 0; while i < 20 { a.push(i); i += 1; } print(a); 1"#,
        r#"let a = []; let i = 0; while i < 20 { a.push(i); i += 1; } debug(a); 1"#,
        r#"let a = []; let i = 0; while i < 20 { a.push(i); i += 1; } `${a}`"#,
        r#"let m = #{}; m["0123456789abcdef0123456789abcdef"] = 1; m.to_string()"#,
        r#"let m = #{}; m["0123456789abcdef0123456789abcdef"] = 1; `${m}`"#,
    ] {
        let out = at(limits, source);
        assert_eq!(
            out.ended,
            Ended::Memory,
            "{source}\n{:?} {:?}",
            out.ended,
            out.answer
        );
    }
}

/// A function pointer is not turned into text. The answer names the
/// function. `curry` is not a script word, so there is no capture to dump.
#[test]
fn a_returned_function_is_not_dumped_as_text() {
    let out = eval(r#"Fn("hello")"#).expect("it runs");
    assert_eq!(out.ended, Ended::Ok, "{:?}", out.answer);
    assert_eq!(out.answer["fn"], "hello", "{:?}", out.answer);
    assert!(
        !out.answer.to_string().contains("Fn("),
        "display form leaked: {}",
        out.answer
    );
}

#[test]
fn growth_array_pad_past_the_cap_is_refused() {
    let out = at(
        tight(),
        r#"
            let a = [1];
            a.pad(8, 1);
            a
            "#,
    );
    assert_eq!(out.ended, Ended::Memory, "{:?} {:?}", out.ended, out.answer);
}

#[test]
fn growth_lengths_match_what_would_be_built() {
    let samples = [
        ("hello", "l", "L"),
        ("ab", "", "-"),
        ("aaaa", "aa", "b"),
        ("", "x", "y"),
        ("abc", "z", "qq"),
        ("xxxxxxxx", "x", "xxxxxxxx"),
    ];
    for (text, find, sub) in samples {
        assert_eq!(
            replaced_len(text, find, sub),
            text.replace(find, sub).len(),
            "{text:?} {find:?} {sub:?}"
        );
    }
    assert_eq!(padded_len("hi", 4, "!"), Some(4));
    assert_eq!(padded_len("h", 12, "€"), Some(1 + 11 * 3));
    assert_eq!(padded_len("h", 100, ""), None);
}

#[test]
fn growth_a_short_append_still_works() {
    let out = at(
        tight(),
        r#"
            let a = [1];
            a.append([2]);
            a.len()
            "#,
    );
    assert_eq!(out.ended, Ended::Ok, "{:?} {:?}", out.ended, out.answer);
    assert_eq!(out.answer, serde_json::json!(2));
}
