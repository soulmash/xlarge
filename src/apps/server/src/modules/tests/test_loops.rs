#![cfg(test)]
//! No test loops without a ceiling.

/// No test in this repository loops without a ceiling.
///
/// A test that walks a cursor until it ends is asserting that it ends. The
/// day the cursor stops advancing, a bare `loop` grows a list until the
/// computer running it has no memory left — and it does so quietly, for
/// hours, while somebody wonders why their machine is slow.
///
/// That is not hypothetical. `a_list_pages_by_key_and_never_repeats_a_row`
/// was written with one, and during an audit three copies of it ran for ten
/// hours at sixty, fifty and thirty-eight gigabytes and stopped the laptop
/// they were on. A bounded `for` that panics says the same thing about the
/// cursor and says it in a second.
///
/// Product code may loop — a job runner does, a retry does. This is about
/// tests, where a loop is somebody's laptop.
#[test]
fn no_test_in_this_repository_loops_without_a_ceiling() {
    use std::path::Path;
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let mut looked = 0;
    let mut unbounded: Vec<String> = Vec::new();
    let mut stack = vec![root.clone()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if path.is_dir() {
                if !matches!(
                    name,
                    "target" | "node_modules" | ".git" | ".references" | ".archive" | "enterprise"
                ) {
                    stack.push(path);
                }
                continue;
            }
            // Test files only: a `tests/` folder, or a file whose contents
            // are a test module.
            let is_test =
                path.components().any(|c| c.as_os_str() == "tests") || name.ends_with("_test.rs");
            if !is_test || !name.ends_with(".rs") {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(&path) else {
                continue;
            };
            looked += 1;
            let lines: Vec<&str> = text.lines().collect();
            for (n, line) in lines.iter().enumerate() {
                if line.trim() != "loop {" {
                    continue;
                }
                // A loop that is bounded by something the scan cannot see —
                // a counter, a string that shrinks — says so on the line
                // above, with the reason. A waiver that has to be written is
                // one somebody has to think about, which is the whole point
                // of it; a check that cries wolf is one nobody reads.
                let waived = n > 0 && lines[n - 1].trim_start().starts_with("// bounded:");
                if !waived {
                    unbounded.push(format!("{}:{}", path.display(), n + 1));
                }
            }
        }
    }
    assert!(
        looked > 10,
        "only {looked} test files read; this scan is looking at nothing"
    );
    assert!(
        unbounded.is_empty(),
        "{} test(s) loop with no ceiling:\n{:#?}\n\
             Write `for _ in 0..N` and panic at the end. A test that walks until \
             something ends is asserting that it ends, and it should say so in a \
             second rather than in a day. A loop bounded by something this scan \
             cannot see says so on the line above: `// bounded: <why>`.",
        unbounded.len(),
        unbounded
    );
}
