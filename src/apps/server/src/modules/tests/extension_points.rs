#![cfg(test)]
//! Extension points, hooks, inputs and fields a module adds.

use super::*;

#[test]
fn the_contract_has_as_many_rules_as_contributing_says() {
    use std::path::Path;
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let contract =
        std::fs::read_to_string(root.join("docs/module-contract.md")).expect("the contract");
    let contributing =
        std::fs::read_to_string(root.join("CONTRIBUTING.md")).expect("CONTRIBUTING.md");

    let rules = contract
        .lines()
        .filter(|line| {
            let Some((number, rest)) = line.split_once(". **") else {
                return false;
            };
            !rest.is_empty() && number.chars().all(|c| c.is_ascii_digit()) && !number.is_empty()
        })
        .count();
    assert!(
        rules > 10,
        "only {rules} rules found; the count is misreading the file"
    );

    const WORDS: [&str; 12] = [
        "nine",
        "ten",
        "eleven",
        "twelve",
        "thirteen",
        "fourteen",
        "fifteen",
        "sixteen",
        "seventeen",
        "eighteen",
        "nineteen",
        "twenty",
    ];
    let said = WORDS[rules - 9];
    assert!(
        contributing.contains(&format!("all {said} rules")),
        "the contract has {rules} rules, so CONTRIBUTING.md should say \"all {said} rules\""
    );
}

/// Every extension point a module declares names something that is there.
///
/// Nine points are typed on the manifest and six of them are read by
/// nothing at all, so a module can declare a hook, an event, a seed or a
/// field on somebody else's table and get silence — no error, no warning,
/// and a green build. `uom` did exactly that: `seeds = ["uom.defaults"]`,
/// with a `seed` function nothing calls and no check that noticed. A
/// declaration nobody reads is worse than no declaration, because the next
/// person reads it and believes it.
///
/// So each point is either checked against what the module ships, or
/// refused outright until the mechanism behind it exists. Delete an arm of
/// this when you build the thing it stands in for.
#[test]
fn every_extension_point_a_module_declares_names_something_that_is_there() {
    use std::path::Path;
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    // The fixture is in the walk, and that is not politeness towards an
    // example. Every module's `extends.surql` is comments and an empty
    // `schema = []`, so both directions of the schema rule were comparing
    // an empty set with an empty set: the two rules that file says are
    // "both checked" had never been checked against a non-empty one.
    // `module-hello` is the only module in the repository that really
    // extends another module's table, which makes it the only place those
    // rules can fire at all.
    //
    // The fixture is read for what its *files* say and not for what the
    // registry holds, because `module-hello` is deliberately not in
    // `modules_in_this_build!` — it is the contract's worked example, and a
    // build that carried it would be shipping a greeting table to customers.
    // So `in_this_build` says which half of the checks below apply.
    let mut folders: Vec<(std::path::PathBuf, bool)> = vec![
        (root.join("src/platform"), true),
        (root.join("docs/examples/module-hello"), false),
    ];
    for entry in std::fs::read_dir(root.join("src/modules")).expect("src/modules") {
        let path = entry.expect("a module folder").path();
        if path.is_dir() && !path.file_name().is_some_and(|n| n == "_template") {
            folders.push((path, true));
        }
    }
    assert!(
        folders.len() >= 3,
        "only {} manifests found; this test would pass by looking at nothing",
        folders.len()
    );

    let mut wrong: Vec<String> = Vec::new();
    for (folder, in_this_build) in &folders {
        let in_this_build = *in_this_build;
        let text = std::fs::read_to_string(folder.join("module.toml"))
            .unwrap_or_else(|err| panic!("{}: {err}", folder.display()));
        let manifest = xlarge_platform::ModuleManifest::parse(&text)
            .unwrap_or_else(|err| panic!("{}: {err:?}", folder.display()));
        let key = &manifest.key;
        let extends = &manifest.extends;
        let built = registry().expect("the registry");
        let mine = format!("{key}.");

        // What this module adds to other modules' tables: the file and the
        // declaration say the same thing, and none of it is its own.
        // No file means nothing added, which is a real answer — the
        // platform is not a module made from the template and owns every
        // table it touches. It still has to say so: an empty declaration
        // below is what makes "no file" mean "adds nothing" rather than
        // "nobody looked".
        let additions = std::fs::read_to_string(folder.join("extends.surql")).unwrap_or_default();
        let touched = tables_touched(&additions);
        let named: std::collections::BTreeSet<String> = extends.schema.iter().cloned().collect();
        for gone in touched.difference(&named) {
            wrong.push(format!(
                "{key}/extends.surql touches the table {gone:?}, which module.toml does not \
                     declare under [extends] schema — a reader should see the reach without \
                     reading the file"
            ));
        }
        for unused in named.difference(&touched) {
            wrong.push(format!(
                "{key} declares it extends the table {unused:?}, and extends.surql touches \
                     no such table"
            ));
        }
        // A module adding to its own table writes in schema.surql, where
        // the version that re-applies it is the version of the thing it is
        // part of.
        let own = std::fs::read_to_string(folder.join("schema.surql")).unwrap_or_default();
        for table in &touched {
            if own.contains(&format!("DEFINE TABLE OVERWRITE {table} ")) {
                wrong.push(format!(
                    "{key}/extends.surql adds to {table:?}, which {key} owns. That belongs in \
                         schema.surql"
                ));
            }
        }

        if !in_this_build {
            // Everything below this line asks the registry, and the
            // registry is what this build has. The file-based rules above —
            // the ones this fixture is here to exercise — have already run.
            continue;
        }

        // A hook is dispatched, so the declaration is checked against the
        // code the way `actions` is: the manifest and `hooks::definitions()`
        // say the same thing, or one of them is a lie.
        let written: std::collections::BTreeSet<&str> = built
            .hooks()
            .filter(|def| def.name.starts_with(&mine))
            .map(|def| def.name)
            .collect();
        let listed: std::collections::BTreeSet<&str> =
            extends.hooks.iter().map(String::as_str).collect();
        for gone in listed.difference(&written) {
            wrong.push(format!(
                "{key} declares the hook {gone:?}, which hooks::definitions() does not return"
            ));
        }
        for unlisted in written.difference(&listed) {
            wrong.push(format!(
                "{key} publishes the hook {unlisted:?}, which module.toml does not declare"
            ));
        }

        // An effect runs inside somebody else's transaction, so a
        // declaration that does not match the code is worse than a missing
        // one: `approval::decide` refuses a request naming work nothing
        // knows how to do, and a module that listed an effect it does not
        // publish would have raised requests nobody can ever approve.
        let published: std::collections::BTreeSet<&str> = effects()
            .iter()
            .filter(|def| def.action.starts_with(&mine))
            .map(|def| def.action)
            .collect();
        let promised: std::collections::BTreeSet<&str> =
            extends.approvals.iter().map(String::as_str).collect();
        for gone in promised.difference(&published) {
            wrong.push(format!(
                "{key} declares the approved action {gone:?}, which \
                     approvals::definitions() does not return"
            ));
        }
        for unlisted in published.difference(&promised) {
            wrong.push(format!(
                "{key} publishes an effect for {unlisted:?}, which module.toml \
                     does not declare"
            ));
        }
        // And the action it runs must be one this build has, or the effect
        // is work nobody can ask for.
        for def in effects() {
            if !def.action.starts_with(&mine) {
                continue;
            }
            assert!(
                built.get(def.action).is_ok(),
                "{key} declares an effect for {:?}, which is not an action in this build",
                def.action
            );
        }

        // Subscribers, both directions, the same way.
        let heard: std::collections::BTreeSet<&str> = subscribers()
            .into_iter()
            .filter(|def| def.name.starts_with(&mine))
            .map(|def| def.name)
            .collect();
        let said: std::collections::BTreeSet<&str> =
            extends.events.iter().map(String::as_str).collect();
        for gone in said.difference(&heard) {
            wrong.push(format!(
                    "{key} declares the subscriber {gone:?}, which events::definitions() does not return"
                ));
        }
        for unlisted in heard.difference(&said) {
            wrong.push(format!(
                "{key} publishes the subscriber {unlisted:?}, which module.toml does not declare"
            ));
        }

        // A seed has to be one this build actually sows, both ways.
        //
        // What `enable` calls is `$module::seed` in **src/lib.rs**, and
        // every module has one of those whether or not it sows anything:
        // the stub returns `Ok(None)` and says so. So the presence of the
        // function proves nothing, and the arm used to read src/actions.rs
        // and look for it there — a file nothing dispatches from. It
        // refused a module that followed the contract, and it passed a
        // module that wrote a real seed in actions.rs, left the lib.rs stub
        // alone and declared it: green build, nothing sown. That is `uom`'s
        // original bug, which this extension point was built to make
        // impossible.
        //
        // `seed::once(` separates an ordinary seed from a stub. Currency
        // deliberately calls `actions::seed` on every boot instead, so a code
        // added to its ISO list later is sown too.
        //
        // The platform is in the manifests but is not a module: it is not
        // in `modules_in_this_build!`, nothing grants it and `enable` never
        // reaches it, so it has no `seed` to call and this rule is not
        // about it.
        let lib = if key == "platform" {
            String::new()
        } else {
            let lib = std::fs::read_to_string(folder.join("src/lib.rs")).unwrap_or_default();
            assert!(
                lib.contains("pub async fn seed"),
                "{key}/src/lib.rs has no `seed` function at all, which `enable` calls by name"
            );
            lib
        };
        // The code, not the prose: `_template`'s own doc comment shows
        // both halves of `seed` with a worked `seed::once(...)` example,
        // and a module copied from it declared no seeds and was told it
        // sowed some — by its own documentation.
        let code = xlarge_platform::scan::code_only(&lib);
        let sows = code.contains("seed::once(") || code.contains("actions::seed(");
        if !extends.seeds.is_empty() && !sows {
            wrong.push(format!(
                "{key} declares seeds = {:?}, but src/lib.rs only returns the empty seed stub",
                extends.seeds
            ));
        }
        if extends.seeds.is_empty() && sows {
            wrong.push(format!(
                "{key}/src/lib.rs sows starting data with `seed::once`, which module.toml \
                     does not declare in `seeds`"
            ));
        }

        // Every screen a module ships, and every screen its navigation
        // points at, is one this build has. Declared and dispatched like
        // the rest: `nav` was the one extension point the contract said was
        // checked in both directions and that this test never read.
        let shipped: std::collections::BTreeSet<&str> = super::surfaces()
            .into_iter()
            .map(|(name, _)| name)
            .filter(|name| name.starts_with(&mine))
            .collect();
        let navigated: std::collections::BTreeSet<&str> = extends
            .nav
            .iter()
            .map(|entry| entry.surface.as_str())
            .collect();
        for gone in navigated.difference(&shipped) {
            wrong.push(format!(
                "{key} puts {gone:?} in its menu, and this build has no such screen"
            ));
        }

        // A language has to have a dictionary.
        for language in &extends.i18n {
            let file = folder.join("i18n").join(format!("{language}.toml"));
            if !file.exists() {
                wrong.push(format!(
                    "{key} declares the language {language:?} with no {}",
                    file.display()
                ));
            }
        }

        // A permission has to be one an action of this module asks for, and
        // an action's permission has to be one the manifest declares.
        let declared: std::collections::BTreeSet<&str> =
            extends.permissions.iter().map(String::as_str).collect();
        let asked: std::collections::BTreeSet<&str> = built
            .iter()
            .filter(|def| def.name.starts_with(&mine))
            .map(|def| def.permission)
            .collect();
        // The platform's own actions are not a module's, and it declares no
        // permissions of its own.
        if key != "platform" {
            for gone in declared.difference(&asked) {
                wrong.push(format!(
                    "{key} declares the permission {gone:?}, which no action asks for"
                ));
            }
            for undeclared in asked.difference(&declared) {
                wrong.push(format!(
                        "an action of {key} asks for the permission {undeclared:?}, which the manifest does not declare"
                    ));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Every hook and every subscriber is named after a module in this build.
///
/// `HookDef`'s own doc says the name is `<module>.<what_it_does>` "so a
/// refusal and a log line can name which module stopped something", and
/// nothing checked the module half: `add_hooks` is handed a list and is not
/// told who is handing it over, so it could check that a name is unique and
/// that the action exists, and not that the name is true. A hook called
/// `stock.no_writes` registered by `products` would name the wrong module
/// in `params.hook`, and one called `stok.no_writes` would name a module
/// that does not exist — in a refusal a person reads, and in the
/// entitlement check that now decides whether the hook runs at all.
///
/// That last part is why this stopped being cosmetic: `may_use` reads the
/// module out of the name, so a misspelt prefix is a hook that silently
/// never runs.
#[test]
fn every_hook_and_subscriber_is_named_after_a_module_in_this_build() {
    let built = registry().expect("the registry");
    let modules: std::collections::BTreeSet<String> = manifests()
        .expect("the manifests")
        .into_iter()
        .map(|manifest| manifest.key)
        .collect();
    assert!(
        modules.len() >= 3,
        "only {} modules; this check would pass by looking at nothing",
        modules.len()
    );

    let mut wrong: Vec<String> = Vec::new();
    let named_after = |name: &str| -> Option<String> {
        name.split_once('.').map(|(module, _)| module.to_string())
    };
    // A platform area (`imports`, `files`) runs for every workspace, which
    // is what `may_use` answers for it: the server's own guards are named
    // after the area they guard.
    let known = |module: &str| {
        modules.contains(module) || xlarge_platform::entitlement::is_platform(module)
    };
    for hook in built.hooks() {
        match named_after(hook.name) {
            Some(module) if known(&module) => {}
            Some(module) => wrong.push(format!(
                "the hook {:?} names the module {module:?}, which this build does not have",
                hook.name
            )),
            None => wrong.push(format!(
                "the hook {:?} is not `<module>.<what_it_does>`",
                hook.name
            )),
        }
    }
    for def in subscribers() {
        match named_after(def.name) {
            // The platform's own: erasure's sweep (spec 030).
            Some(module) if known(&module) => {}
            Some(module) => wrong.push(format!(
                "the subscriber {:?} names the module {module:?}, which this build does not \
                     have",
                def.name
            )),
            None => wrong.push(format!(
                "the subscriber {:?} is not `<module>.<what_it_does>`",
                def.name
            )),
        }
    }
    assert!(
        wrong.is_empty(),
        "{}\n\nA hook's and a subscriber's module is read out of its name — by the refusal \
             a person reads, by the log line, and by the entitlement gate that decides whether \
             it runs at all. A name that is not true is a hook that runs for the wrong \
             workspace, or never runs and never says so.",
        wrong.join("\n")
    );
}

/// Nothing reads a caller's input by throwing away what it could not parse.
///
/// `from_value(input).unwrap_or_default()` reads like a kindness and is not
/// one. A `Page` carries the cursor, the limit and the search word in one
/// struct, so any one of them being unreadable discarded all three and the
/// call became "first page, no search, default limit". A client sending its
/// limit from a text box paged over row one for ever and was never told
/// why; a search box whose request carried a bad limit quietly listed
/// everything; the careful `page.bad_cursor` refusal could not be reached
/// at all. Every module had the two lines because `_template` had them, so
/// every module opened after this would have had them too.
///
/// `wire::read` is the one way in, and it names the field the reader named.
#[test]
fn no_action_reads_a_callers_input_by_discarding_what_it_could_not_parse() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let mut swallowing: Vec<String> = Vec::new();
    let mut looked_at = 0usize;
    let mut stack = vec![root.join("src"), root.join("docs/examples")];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries {
            let path = entry.expect("an entry").path();
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if path.is_dir() {
                // `enterprise` is the private checkout (spec 097), not this build.
                if !matches!(name, "target" | "node_modules" | "tests" | "enterprise") {
                    stack.push(path);
                }
                continue;
            }
            if !name.ends_with(".rs") {
                continue;
            }
            let whole = std::fs::read_to_string(&path).expect("a source file");
            // Without its own tests, and without its prose. A check that
            // reads raw text finds what it forbids in the paragraph
            // explaining why it forbids it — this one found its own line —
            // and a test may hold the shape the rule refuses in order to
            // show what it does.
            let text =
                xlarge_platform::scan::code_only(&xlarge_platform::scan::without_its_tests(&whole));
            looked_at += 1;
            for (n, line) in text.lines().enumerate() {
                if line.contains("from_value(") && line.contains("unwrap_or_default()") {
                    swallowing.push(format!("{}:{}", path.display(), n + 1));
                }
            }
        }
    }
    assert!(
        looked_at > 20,
        "only {looked_at} source files read; this check would pass by looking at nothing"
    );
    assert!(
        swallowing.is_empty(),
        "these read a caller's input and keep the default when they cannot:\n{}\n\n\
             Use `xlarge_platform::wire::read(input)?`, which refuses with `action.bad_input` \
             on the field the reader named. A caller who sent something unreadable should be \
             told, not quietly given page one.",
        swallowing.join("\n")
    );
}

/// Two modules do not put the same field on the same table.
///
/// The extension pass applies each module's `extends.surql` in build order
/// with nothing looking for a collision, and `DEFINE FIELD OVERWRITE` over
/// a field that already exists raises no error: the last definition wins.
/// Two modules adding `note` to `partner`, one as `option<string>` and one
/// as `option<int>`, is a green build in which rows written before the
/// clash can no longer be updated **at all** — any edit, even to an
/// unrelated field, is refused with an internal coercion message carrying
/// no code and no field name. The same mechanism lets a later module
/// quietly weaken an earlier module's `ASSERT`.
///
/// `[extends] schema` lists table names only, so two modules naming one
/// table is invisible there. This reads the files.
#[test]
fn two_modules_do_not_add_the_same_field_to_one_table() {
    let additions: Vec<(String, String)> = module_folders()
        .into_iter()
        .map(|folder| {
            let key = folder
                .file_name()
                .and_then(|n| n.to_str())
                .expect("a folder name")
                .to_string();
            let text = std::fs::read_to_string(folder.join("extends.surql")).unwrap_or_default();
            (key, text)
        })
        .collect();
    let clashes = clashing_fields(&additions);
    assert!(clashes.is_empty(), "{}", clashes.join("\n"));
}

/// Every field two modules both add to one table, each named with both
/// modules. Whichever is applied last wins and nothing says so.
fn clashing_fields(additions: &[(String, String)]) -> Vec<String> {
    let mut owner: std::collections::BTreeMap<(String, String), String> =
        std::collections::BTreeMap::new();
    let mut clashes: Vec<String> = Vec::new();
    for (key, text) in additions {
        for addition in fields_added(text) {
            let at = (addition.table.clone(), addition.field.clone());
            if let Some(first) = owner.get(&at) {
                clashes.push(format!(
                    "{first} and {key} both define the field {:?} on the table {:?}. \
                         Whichever is applied last wins and nothing says so; prefix it with the \
                         module's own key, as `{key}_{}`",
                    addition.field, addition.table, addition.field
                ));
            } else {
                owner.insert(at, key.clone());
            }
        }
    }
    clashes
}

/// The check above, shown a clash. Run over the real modules alone it
/// proves only that there is none today, which is also what a check that
/// could never fire would say.
#[test]
fn two_modules_claiming_the_same_field_name_is_refused_with_both_named() {
    let clashes = clashing_fields(&[
        (
            "lab".to_string(),
            "DEFINE FIELD OVERWRITE note ON partner TYPE option<string>;".to_string(),
        ),
        (
            "quality".to_string(),
            "DEFINE FIELD OVERWRITE note ON partner TYPE option<int>;".to_string(),
        ),
        (
            "stock".to_string(),
            "DEFINE FIELD OVERWRITE stock_note ON partner TYPE option<string>;".to_string(),
        ),
    ]);
    assert_eq!(clashes.len(), 1, "{clashes:?}");
    assert!(
        clashes[0].contains("lab") && clashes[0].contains("quality"),
        "{}",
        clashes[0]
    );
}
