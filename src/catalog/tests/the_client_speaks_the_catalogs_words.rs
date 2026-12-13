//! The browser and the server name the same things the same way.
//!
//! A handful of words cross between them as bare strings: the protocol version
//! stamped on every message, the catalog's id, and where a screen says a list
//! has more rows. Each is written once in `src/catalog/src/lib.rs` and once in
//! `src/apps/web/src/protocol.ts`, because one side is Rust and the other is
//! TypeScript and neither can import the other. Two copies drift; this is what
//! notices.

use std::path::Path;

fn protocol_ts() -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../apps/web/src/protocol.ts");
    std::fs::read_to_string(&path).unwrap_or_else(|err| panic!("{}: {err}", path.display()))
}

/// The value of `export const NAME = "value";` in the client's protocol file.
fn exported(text: &str, name: &str) -> Option<String> {
    let marker = format!("export const {name} = \"");
    let start = text.find(&marker)? + marker.len();
    let end = text[start..].find('"')? + start;
    Some(text[start..end].to_string())
}

#[test]
fn the_client_and_the_catalog_use_the_same_words() {
    let text = protocol_ts();
    for (name, ours) in [
        ("PROTOCOL_VERSION", xlarge_catalog::PROTOCOL_VERSION),
        ("MEDIA_TYPE", xlarge_catalog::MEDIA_TYPE),
        ("CATALOG_ID", xlarge_catalog::CATALOG_ID),
        ("MORE", xlarge_catalog::MORE),
        ("FOLLOW", xlarge_catalog::FOLLOW),
        ("PERIOD", xlarge_catalog::PERIOD),
        ("BACK", xlarge_catalog::BACK),
    ] {
        assert_eq!(
            exported(&text, name).as_deref(),
            Some(ours),
            "protocol.ts says {name} is {:?}; the catalog says {ours:?}",
            exported(&text, name)
        );
    }
}

/// The checks a surface may declare are the checks the client has a rule for.
///
/// `checks` was declared on twenty-one fields and read by none of them. The
/// catalog now refuses a check it does not define; this keeps the client's
/// list the catalog's, and `checks.ts` keys its rules by that list, so a check
/// with no rule does not type-check.
#[test]
fn no_surface_declares_a_check_the_renderer_ignores() {
    let text = protocol_ts();
    let listed = xlarge_catalog::check::ALL
        .iter()
        .map(|check| format!("\"{check}\""))
        .collect::<Vec<_>>()
        .join(", ");
    let expected = format!("export const CHECKS = [{listed}] as const;");
    assert!(
        text.contains(&expected),
        "protocol.ts must say `{expected}`, the catalog's list of checks"
    );
}

/// The icons a manifest or a surface may name are the icons the client draws.
///
/// A menu entry names its icon and the client draws it (spec 007). The list
/// is the catalog's, and `icons.tsx` is typed by the client's copy of it, so
/// an icon the catalog allows and the client cannot draw fails to compile
/// there; this keeps the two copies of the list the same.
#[test]
fn every_icon_the_catalog_allows_is_one_the_client_draws() {
    let text = protocol_ts();
    let listed = xlarge_catalog::icon::ALL
        .iter()
        .map(|icon| format!("\"{icon}\""))
        .collect::<Vec<_>>()
        .join(", ");
    let expected = format!("export const ICONS = [{listed}] as const;");
    assert!(
        text.contains(&expected),
        "protocol.ts must say `{expected}`, the catalog's list of icons"
    );
}

/// The colours a group or a tile may wear and the tones a state may be drawn
/// in are the ones the client has classes for (spec 007).
#[test]
fn every_colour_and_tone_the_catalog_allows_is_one_the_client_draws() {
    let text = protocol_ts();
    for (name, list) in [
        ("ACCENTS", &xlarge_catalog::accent::ALL[..]),
        ("TONES", &xlarge_catalog::tone::ALL[..]),
        // What a chart draws, and which way a change is good (spec 038).
        ("CHARTS", &xlarge_catalog::chart::ALL[..]),
        ("BETTER", &xlarge_catalog::better::ALL[..]),
        // What a password manager may fill a box with.
        ("AUTOFILL", &xlarge_catalog::autofill::ALL[..]),
    ] {
        let listed = list
            .iter()
            .map(|word| format!("\"{word}\""))
            .collect::<Vec<_>>()
            .join(", ");
        let expected = format!("export const {name} = [{listed}] as const;");
        assert!(
            text.contains(&expected),
            "protocol.ts must say `{expected}`, the catalog's list"
        );
    }
}
