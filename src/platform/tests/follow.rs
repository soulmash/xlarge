//! What a module may declare as followable (spec 032), checked once: a name
//! written into a live query is a plain name, and a follower is checked by a
//! read this build has.

use xlarge_platform::follow;
use xlarge_platform::manifest::ModuleManifest;
use xlarge_platform::registry::Registry;

fn registry() -> Registry {
    let mut registry = Registry::new();
    registry
        .add(xlarge_platform::actions::definitions())
        .expect("the platform's actions");
    registry
}

fn declaring(follows: &str) -> ModuleManifest {
    ModuleManifest::parse(&format!(
        "key = \"tables\"\nname = \"Tables\"\ngroup = \"tables\"\n\
         edition = \"community\"\nschema_version = 1\n\n{follows}"
    ))
    .expect("a manifest")
}

#[test]
fn a_followable_record_is_found_through_a_read_declared_for_it() {
    let manifest = declaring(
        "[[follows]]\ntable = \"table_session\"\nreads = [\"notify.list\"]\n\
         changed_by = [{ table = \"table_line\", link = \"session\" }]",
    );
    let catalog = follow::catalog(&[manifest], &registry()).expect("a catalog");
    let found = follow::find(&catalog, "table_session:4F", "notify.list").expect("found");
    assert_eq!(
        found.changed_by,
        [("table_line".to_string(), "session".to_string())]
    );
    assert!(follow::find(&catalog, "table_session:4F", "notify.all").is_none());
    assert!(follow::find(&catalog, "table_line:9", "notify.list").is_none());
    assert!(follow::find(&catalog, "table_session:", "notify.list").is_none());
    assert!(follow::find(&catalog, "table_session", "notify.list").is_none());
}

#[test]
fn a_declaration_that_could_be_more_than_a_name_or_names_no_read_is_refused() {
    for (follows, code) in [
        (
            "[[follows]]\ntable = \"table_session; REMOVE TABLE x\"\nreads = [\"notify.list\"]",
            "follow.not_a_name",
        ),
        (
            "[[follows]]\ntable = \"table_session\"\nreads = [\"notify.list\"]\n\
             changed_by = [{ table = \"table_line\", link = \"session WHERE true\" }]",
            "follow.not_a_name",
        ),
        (
            "[[follows]]\ntable = \"table_session\"\nreads = []",
            "follow.no_read",
        ),
        (
            "[[follows]]\ntable = \"table_session\"\nreads = [\"notify.read\"]",
            "follow.not_a_read",
        ),
        (
            "[[follows]]\ntable = \"table_session\"\nreads = [\"tables.nothing\"]",
            "action.unknown",
        ),
    ] {
        let refused = follow::catalog(&[declaring(follows)], &registry()).expect_err("refused");
        assert_eq!(refused.code, code, "{follows}");
    }
}
