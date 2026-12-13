//! Every rule this module promises, with a test that tries to break it.
//!
//! Contract rule 2: a test that only walks the happy path proves nothing about
//! a rule, so each of these attempts the illegal write and expects the refusal.

use rust_decimal::Decimal;
use xlarge_module_uom::actions;
use xlarge_module_uom::model::{Conversion, NewRecord};
use xlarge_platform::db::{Db, Handle, TenantId};
use xlarge_platform::error::Result;
use xlarge_platform::page::Page;

/// A tenant with this module's schema applied. One per test, in memory.
async fn ready() -> Result<Handle> {
    let db = Db::in_memory().await?;
    let handle = db.tenant(&TenantId::parse("acme")?).await?;
    xlarge_module_uom::migrate(&handle).await?;
    Ok(handle)
}

fn unit(code: &str, name: &str, category: &str, factor: &str) -> NewRecord {
    NewRecord {
        code: code.into(),
        name: name.into(),
        category: category.into(),
        factor: Decimal::from_str_exact(factor).expect("a factor"),
        symbol: None,
    }
}

fn exactly(text: &str) -> Decimal {
    Decimal::from_str_exact(text).expect("a decimal")
}

#[tokio::test]
async fn a_unit_round_trips_and_its_code_is_upper_case_whatever_was_typed() -> Result<()> {
    let handle = ready().await?;
    let made = actions::create(&handle, unit("kg", "Kilogram", "mass", "1")).await?;
    assert_eq!(made.code, "KG");
    assert_eq!(made.category, "mass");
    assert_eq!(made.factor, Decimal::ONE);
    assert_eq!(made.version, 1);

    assert_eq!(actions::by_code(&handle, "Kg").await?.id, made.id);
    assert_eq!(actions::list(&handle, Page::default()).await?.rows.len(), 1);
    Ok(())
}

#[tokio::test]
async fn a_second_unit_with_the_same_code_is_refused_by_the_database() -> Result<()> {
    let handle = ready().await?;
    actions::create(&handle, unit("KG", "Kilogram", "mass", "1")).await?;
    // Same code in another case: the same unit as far as anybody typing is
    // concerned, and the reason the code is stored upper case rather than
    // matched case-insensitively at every call site.
    let err = actions::create(&handle, unit("kg", "Kilo", "mass", "1"))
        .await
        .expect_err("a second KG must be refused");
    assert_eq!(err.code, "db.duplicate");
    Ok(())
}

#[tokio::test]
async fn a_factor_of_zero_or_less_is_refused_by_the_database() -> Result<()> {
    let handle = ready().await?;
    // Zero would make every quantity in that unit zero; a negative factor would
    // turn stock into debt. Neither is a unit anybody meant to define.
    for bad in ["0", "-1", "-0.001"] {
        let err = actions::create(&handle, unit("BAD", "Bad", "mass", bad))
            .await
            .expect_err("a factor must be positive");
        assert_eq!(err.code, "db.invalid_value", "factor {bad} was accepted");
        assert_eq!(err.field.as_deref(), Some("factor"));
    }
    Ok(())
}

#[tokio::test]
async fn a_category_the_platform_does_not_know_is_refused_by_the_database() -> Result<()> {
    let handle = ready().await?;
    let err = actions::create(&handle, unit("LM", "Lumen", "luminosity", "1"))
        .await
        .expect_err("an unknown category must be refused");
    assert_eq!(err.code, "db.invalid_value");
    assert_eq!(err.field.as_deref(), Some("category"));
    Ok(())
}

#[tokio::test]
async fn a_category_cannot_have_two_base_units() -> Result<()> {
    // Idiom 10 (ADR 0014): at most one active row of a kind, as a computed key
    // plus an ordinary unique index. Two bases would make "2 TON in KG" have
    // two answers depending on which row was read.
    let handle = ready().await?;
    actions::create(&handle, unit("KG", "Kilogram", "mass", "1")).await?;
    let err = actions::create(&handle, unit("LB", "Pound", "mass", "1"))
        .await
        .expect_err("mass already has a base unit");
    assert_eq!(err.code, "db.duplicate");

    // A base in another category is fine, and so is any number of non-base
    // units in the same one — history and variety are both free.
    actions::create(&handle, unit("L", "Litre", "volume", "1")).await?;
    actions::create(&handle, unit("G", "Gram", "mass", "0.001")).await?;
    actions::create(&handle, unit("TON", "Tonne", "mass", "1000")).await?;
    Ok(())
}

// invariant 205
#[tokio::test]
async fn two_units_of_one_category_convert_through_their_factors_and_nothing_is_stored()
-> Result<()> {
    let handle = ready().await?;
    actions::create(&handle, unit("KG", "Kilogram", "mass", "1")).await?;
    actions::create(&handle, unit("TON", "Tonne", "mass", "1000")).await?;
    actions::create(&handle, unit("G", "Gram", "mass", "0.001")).await?;

    // The rule as the previous system stated it: 2 TON = 2000 KG.
    let converted = actions::convert(
        &handle,
        Conversion {
            amount: Decimal::from(2),
            from: "TON".into(),
            to: "KG".into(),
        },
    )
    .await?;
    assert_eq!(converted.amount, Decimal::from(2000));
    assert_eq!(converted.unit, "KG");

    // And back, and through a unit smaller than the base, so the arithmetic is
    // not passing by multiplying by one.
    for (amount, from, to, expected) in [
        ("2000", "KG", "TON", "2"),
        ("1", "KG", "G", "1000"),
        ("500", "G", "KG", "0.5"),
        ("0.5", "TON", "G", "500000"),
    ] {
        let answer = actions::convert(
            &handle,
            Conversion {
                amount: exactly(amount),
                from: from.into(),
                to: to.into(),
            },
        )
        .await?;
        assert_eq!(
            answer.amount,
            exactly(expected),
            "{amount} {from} should be {expected} {to}"
        );
    }

    // Exact, because none of it is a float: 0.7 kg is 700 g, where float
    // arithmetic answers 699.9999999999999. (The case here was 0.001 TON to KG,
    // which a float gets right too — a reviewer measured it, so it proved
    // nothing about floats.)
    let seven_tenths = actions::convert(
        &handle,
        Conversion {
            amount: exactly("0.7"),
            from: "KG".into(),
            to: "G".into(),
        },
    )
    .await?;
    assert_eq!(
        seven_tenths.amount,
        exactly("700"),
        "0.7 KG is exactly 700 G"
    );

    // "never stored on the unit" is the other half of the rule. Nothing the
    // conversion did may have touched a row: the factors are what they were and
    // no column anywhere holds an answer.
    let after = actions::by_code(&handle, "TON").await?;
    assert_eq!(after.factor, Decimal::from(1000));
    assert_eq!(after.version, 1, "a conversion must not write to a unit");
    let shape: Vec<serde_json::Value> = handle
        .conn()
        .query("INFO FOR TABLE uom")
        .await
        .map_err(xlarge_platform::error::AppError::from)?
        .take(0)
        .map_err(xlarge_platform::error::AppError::from)?;
    let fields = serde_json::to_string(&shape).unwrap_or_default();
    for forbidden in ["converted", "in_base", "equivalent"] {
        assert!(
            !fields.contains(forbidden),
            "a converted quantity has nowhere to be stored, and the table defines {forbidden}"
        );
    }
    Ok(())
}

#[tokio::test]
async fn two_categories_never_convert_however_the_factors_look() -> Result<()> {
    // A kilogram and a litre both have factor 1, so the arithmetic would
    // happily answer. The refusal is about kind, not about numbers.
    let handle = ready().await?;
    actions::create(&handle, unit("KG", "Kilogram", "mass", "1")).await?;
    actions::create(&handle, unit("L", "Litre", "volume", "1")).await?;
    let err = actions::convert(
        &handle,
        Conversion {
            amount: Decimal::from(12),
            from: "KG".into(),
            to: "L".into(),
        },
    )
    .await
    .expect_err("mass does not become volume");
    assert_eq!(err.code, "uom.category_mismatch");
    assert_eq!(
        err.params.get("from").map(String::as_str),
        Some("KG (mass)")
    );
    assert_eq!(err.params.get("to").map(String::as_str), Some("L (volume)"));
    Ok(())
}

#[tokio::test]
async fn temperature_and_acidity_are_fixed_units_that_never_convert() -> Result<()> {
    let handle = ready().await?;
    actions::create(&handle, unit("C", "Celsius", "temperature", "1")).await?;
    actions::create(&handle, unit("F", "Fahrenheit", "temperature", "1.8")).await?;
    actions::create(&handle, unit("PH", "pH", "acidity", "1")).await?;
    for (from, to) in [("C", "F"), ("F", "C"), ("C", "C"), ("PH", "PH")] {
        let err = actions::convert(
            &handle,
            Conversion {
                amount: Decimal::from(10),
                from: from.into(),
                to: to.into(),
            },
        )
        .await
        .expect_err("a fixed unit has no conversion");
        assert_eq!(err.code, "uom.not_convertible");
    }
    Ok(())
}

#[tokio::test]
async fn converting_from_a_unit_nobody_has_defined_says_which_one() -> Result<()> {
    let handle = ready().await?;
    actions::create(&handle, unit("KG", "Kilogram", "mass", "1")).await?;
    let err = actions::convert(
        &handle,
        Conversion {
            amount: Decimal::from(1),
            from: "FURLONG".into(),
            to: "KG".into(),
        },
    )
    .await
    .expect_err("there is no such unit");
    assert_eq!(err.code, "uom.not_found");
    assert_eq!(err.params.get("code").map(String::as_str), Some("FURLONG"));
    Ok(())
}

#[tokio::test]
async fn a_missing_id_is_not_reported_as_a_missing_code() -> Result<()> {
    let handle = ready().await?;
    let err = actions::get(&handle, "no-such-id")
        .await
        .expect_err("there is no such unit");
    assert_eq!(err.code, "uom.not_found");
    assert!(
        !err.params.contains_key("code"),
        "a missing id is not a missing code: {err:?}"
    );
    assert_eq!(err.params.get("id").map(String::as_str), Some("no-such-id"));
    // One sentence covers both doors: a code (`by_code`) and an id (`get`).
    assert!(xlarge_module_uom::EN.contains("There is no such unit."));
    // turkish-on-purpose: this checks the Turkish dictionary entry.
    assert!(xlarge_module_uom::TR.contains("Böyle bir birim yok."));
    assert!(xlarge_module_uom::DE.contains("Eine solche Einheit gibt es nicht."));
    assert!(!xlarge_module_uom::EN.contains("There is no unit with that code."));
    Ok(())
}

// invariant 206
#[tokio::test]
async fn a_workspace_can_be_seeded_with_the_default_units_and_seeding_twice_adds_nothing()
-> Result<()> {
    let handle = ready().await?;
    assert_eq!(actions::seed(&handle).await?, 9, "nine default units");

    // The two the rule names, and the conversion between them.
    let kg = actions::by_code(&handle, "KG").await?;
    assert_eq!(kg.category, "mass");
    assert_eq!(kg.factor, Decimal::ONE, "KG is the base of mass");
    let two_tonnes = actions::convert(
        &handle,
        Conversion {
            amount: Decimal::from(2),
            from: "TON".into(),
            to: "KG".into(),
        },
    )
    .await?;
    assert_eq!(two_tonnes.amount, Decimal::from(2000), "2 TON = 2000 KG");

    // Granted, then granted again. A seed that only works the first time is one
    // nobody can repair, so the second run adds nothing and refuses nothing.
    assert_eq!(
        actions::seed(&handle).await?,
        0,
        "the second seed adds none"
    );
    let all = actions::list(&handle, Page::default()).await?;
    assert_eq!(all.rows.len(), 9, "and leaves nine, not eighteen");
    Ok(())
}

#[tokio::test]
async fn a_seed_that_meets_an_existing_base_skips_only_that_code() -> Result<()> {
    // KG is the mass base. A workspace that already has another mass base
    // cannot take KG, and that must not stop G, TON and the rest.
    let handle = ready().await?;
    actions::create(&handle, unit("KILO", "Kilo", "mass", "1")).await?;
    assert_eq!(actions::seed(&handle).await?, 8);
    assert!(actions::by_code(&handle, "G").await.is_ok());
    assert!(actions::by_code(&handle, "TON").await.is_ok());
    assert!(actions::by_code(&handle, "L").await.is_ok());
    let missing = actions::by_code(&handle, "KG")
        .await
        .expect_err("KG cannot be a second mass base");
    assert_eq!(missing.code, "uom.not_found");
    assert_eq!(actions::seed(&handle).await?, 0, "a second seed adds none");
    let all = actions::list(&handle, Page::default()).await?;
    assert_eq!(all.rows.len(), 9, "KILO plus the eight that fit");
    Ok(())
}

#[tokio::test]
async fn a_unit_category_is_one_the_platform_knows() -> Result<()> {
    // The schema repeats the platform's list, because a rule is kept in the
    // database. Repeated is not the same as drifted: if somebody adds a
    // category to `xlarge_platform::quantity::Category` and not to
    // `schema.surql`, this is what says so.
    let handle = ready().await?;
    // Read from the platform's own list, not typed out again here: a list
    // typed twice is the drift this test exists to catch.
    for category in xlarge_platform::quantity::Category::ALL {
        let category = category.to_string();
        // The whole word, cut to what a code may hold: `con` is two of them.
        let code: String = format!("U{}", category.to_uppercase())
            .chars()
            .take(12)
            .collect();
        actions::create(&handle, unit(&code, "A unit", &category, "0.5"))
            .await
            .unwrap_or_else(|err| {
                panic!("the schema refuses {category}, which the platform knows: {err:?}")
            });
    }
    Ok(())
}

/// An amount too large or too small to hold is refused by name. The
/// conversion used the plain operators, which panic, and a panic in a handler
/// drops the connection with no answer at all.
#[tokio::test]
async fn a_conversion_too_large_or_too_small_to_hold_is_refused_by_name() -> Result<()> {
    let handle = ready().await?;
    actions::seed(&handle).await?;
    let too_large = actions::convert(
        &handle,
        Conversion {
            amount: exactly("79228162514264337593543950335"),
            from: "TON".into(),
            to: "KG".into(),
        },
    )
    .await
    .expect_err("more kilograms than a decimal holds");
    assert_eq!(too_large.code, "formula.overflow");
    let too_small = actions::convert(
        &handle,
        Conversion {
            amount: exactly("0.0000000000000000000000000001"),
            from: "G".into(),
            to: "TON".into(),
        },
    )
    .await
    .expect_err("less than a decimal holds");
    assert_eq!(too_small.code, "formula.too_small");
    // And the division half, which the two above never reach: multiplying by a
    // factor of 1 is exact, and it is dividing by the target's factor that
    // overflows or comes to nothing. A plain `/` there panicked.
    for (amount, from, to, code) in [
        (
            "79228162514264337593543950335",
            "KG",
            "G",
            "formula.overflow",
        ),
        (
            "0.0000000000000000000000000001",
            "KG",
            "TON",
            "formula.too_small",
        ),
    ] {
        let err = actions::convert(
            &handle,
            Conversion {
                amount: exactly(amount),
                from: from.into(),
                to: to.into(),
            },
        )
        .await
        .expect_err(code);
        assert_eq!(err.code, code, "{amount} {from} in {to}");
    }
    Ok(())
}

/// The code and the factor are what later conversions read. The door already
/// leaves them alone; a statement that names them is refused by the database,
/// the way a change of kind already is.
#[tokio::test]
async fn a_unit_s_code_and_factor_cannot_be_changed() -> Result<()> {
    let handle = ready().await?;
    actions::create(&handle, unit("TON", "Tonne", "mass", "1000")).await?;
    actions::create(&handle, unit("KG", "Kilogram", "mass", "1")).await?;
    // Not 1: a second base would be refused by the one-base index, and that
    // refusal would hide a factor the schema still allowed. 2 is only the factor.
    let factor = handle
        .conn()
        .query("UPDATE uom SET factor = 2dec, version += 1 WHERE code = 'TON'")
        .await
        .map_err(xlarge_platform::error::AppError::from)?
        .check();
    assert!(factor.is_err(), "a tonne's factor was rewritten");
    assert_eq!(
        actions::by_code(&handle, "TON").await?.factor,
        Decimal::from(1000)
    );
    let code = handle
        .conn()
        .query("UPDATE uom SET code = 'KILO', version += 1 WHERE code = 'KG'")
        .await
        .map_err(xlarge_platform::error::AppError::from)?
        .check();
    assert!(code.is_err(), "a kilogram was renamed");
    assert_eq!(actions::by_code(&handle, "KG").await?.code, "KG");
    assert!(actions::by_code(&handle, "KILO").await.is_err());
    Ok(())
}

/// A name has a maximum. Eighty characters is the length other names in the
/// product use; eighty-one is refused by the door and by the database.
#[tokio::test]
async fn a_name_longer_than_eighty_characters_is_refused() -> Result<()> {
    let handle = ready().await?;
    let long = "n".repeat(81);
    let err = actions::create(&handle, unit("BOX", &long, "count", "1"))
        .await
        .expect_err("eighty-one characters");
    assert_eq!(err.code, "uom.name_too_long");
    assert_eq!(err.field.as_deref(), Some("name"));
    let made = actions::create(&handle, unit("BOX", &"n".repeat(80), "count", "1")).await?;
    assert_eq!(made.name.chars().count(), 80);
    let edited = actions::update(
        &handle,
        serde_json::from_value(serde_json::json!({
            "id": made.id,
            "version": made.version,
            "name": long,
        }))
        .expect("an edit"),
    )
    .await
    .expect_err("a later name past eighty");
    assert_eq!(edited.code, "uom.name_too_long");
    assert_eq!(
        actions::by_code(&handle, "BOX").await?.name.chars().count(),
        80
    );
    let direct = handle
        .conn()
        .query("UPDATE uom SET name = $name, version += 1 WHERE code = 'BOX'")
        .bind(("name", "m".repeat(81)))
        .await
        .map_err(xlarge_platform::error::AppError::from)?
        .check();
    assert!(
        direct.is_err(),
        "a direct update stored eighty-one characters"
    );
    Ok(())
}

/// A unit is what it was made as: its kind cannot be changed underneath the
/// products that name it.
#[tokio::test]
async fn a_unit_s_kind_cannot_be_changed() -> Result<()> {
    let handle = ready().await?;
    actions::seed(&handle).await?;
    let refused = handle
        .conn()
        // A gram, with the version moved: the version rule is satisfied, and a
        // gram is no kind's base unit, so the one-base rule has nothing to say
        // either. The only thing left to refuse it is the kind being read-only.
        // Asked of the kilogram without the version, this passed with READONLY
        // removed — two other rules were refusing it.
        .query("UPDATE uom SET category = 'volume', version += 1 WHERE code = 'G'")
        .await
        .map_err(xlarge_platform::error::AppError::from)?
        .check();
    assert!(refused.is_err(), "a gram became a volume");
    assert_eq!(actions::by_code(&handle, "G").await?.category, "mass");
    Ok(())
}

/// A unit is written with its symbol where it has one, and a symbol can be
/// given, changed and taken away at the version that was read (spec 010).
#[tokio::test]
async fn a_unit_is_written_with_its_symbol_and_the_symbol_can_change() -> Result<()> {
    let handle = ready().await?;
    let made = xlarge_module_uom::actions::create(
        &handle,
        NewRecord {
            symbol: Some("  \u{b5}S/cm ".into()),
            ..unit("us/cm", "Microsiemens per centimetre", "conductivity", "1")
        },
    )
    .await?;
    assert_eq!(made.code, "US/CM");
    assert_eq!(made.symbol.as_deref(), Some("\u{b5}S/cm"), "trimmed");

    let edit = |body: serde_json::Value| -> xlarge_module_uom::model::UnitEdit {
        serde_json::from_value(body).expect("an edit")
    };
    // The name alone: the symbol stays.
    let renamed = xlarge_module_uom::actions::update(
        &handle,
        edit(serde_json::json!({ "id": made.id, "version": made.version, "name": "Conductivity" })),
    )
    .await?;
    assert_eq!(renamed.name, "Conductivity");
    assert_eq!(renamed.symbol.as_deref(), Some("\u{b5}S/cm"));
    // Taken away: the code is what is written again.
    let bare = xlarge_module_uom::actions::update(
        &handle,
        edit(serde_json::json!({ "id": made.id, "version": renamed.version, "symbol": null })),
    )
    .await?;
    assert_eq!(bare.symbol, None);
    // At a version somebody else has moved past: refused, nothing written.
    let stale = xlarge_module_uom::actions::update(
        &handle,
        edit(serde_json::json!({ "id": made.id, "version": made.version, "symbol": "mS/cm" })),
    )
    .await
    .expect_err("stale");
    assert_eq!(stale.code, "uom.stale");
    // A symbol longer than a symbol is refused by the database.
    let long = xlarge_module_uom::actions::update(
        &handle,
        edit(
            serde_json::json!({ "id": made.id, "version": bare.version, "symbol": "x".repeat(17) }),
        ),
    )
    .await;
    assert!(long.is_err(), "a seventeen-letter symbol was kept");
    Ok(())
}

/// A workspace made before units had symbols gets the known ones once, on
/// the way past that version; one somebody changed afterwards is not written
/// over by the boot after that.
#[tokio::test]
async fn the_known_units_get_their_symbols_once_and_a_chosen_one_stays() -> Result<()> {
    let handle = ready().await?;
    for (code, name, category) in [
        ("US/CM", "Microsiemens per centimetre", "conductivity"),
        ("MG/L", "Milligram per litre", "concentration"),
        ("NTU", "Nephelometric turbidity unit", "turbidity"),
    ] {
        xlarge_module_uom::actions::create(&handle, unit(code, name, category, "1")).await?;
    }
    // A workspace made at the version before symbols: its next boot migrates.
    handle
        .conn()
        .query("UPDATE _schema_version:uom SET version = 2")
        .await?
        .check()?;
    xlarge_module_uom::migrate(&handle).await?;
    let conductivity = xlarge_module_uom::actions::by_code(&handle, "US/CM").await?;
    assert_eq!(conductivity.symbol.as_deref(), Some("\u{b5}S/cm"));
    let mg = xlarge_module_uom::actions::by_code(&handle, "MG/L").await?;
    assert_eq!(mg.symbol.as_deref(), Some("mg/L"));
    // Written as its code, so it is given nothing.
    let ntu = xlarge_module_uom::actions::by_code(&handle, "NTU").await?;
    assert_eq!(ntu.symbol, None);

    // Somebody writes it their own way; the boot after that leaves it.
    let edit: xlarge_module_uom::model::UnitEdit = serde_json::from_value(serde_json::json!({
        "id": mg.id, "version": mg.version, "symbol": "mg/l"
    }))
    .expect("an edit");
    xlarge_module_uom::actions::update(&handle, edit).await?;
    xlarge_module_uom::migrate(&handle).await?;
    xlarge_module_uom::seed(&handle).await?;
    let mg = xlarge_module_uom::actions::by_code(&handle, "MG/L").await?;
    assert_eq!(mg.symbol.as_deref(), Some("mg/l"));
    Ok(())
}

/// The schema version is stored before the symbol pass. A pass that dies
/// there is still owed, and the next boot finishes it. A symbol somebody
/// cleared after their code was already visited is not put back.
#[tokio::test]
async fn a_symbol_pass_left_owed_finishes_and_a_cleared_symbol_is_not_put_back() -> Result<()> {
    let handle = ready().await?;
    for (code, name, category) in [
        ("US/CM", "Microsiemens per centimetre", "conductivity"),
        ("MG/L", "Milligram per litre", "concentration"),
    ] {
        xlarge_module_uom::actions::create(&handle, unit(code, name, category, "1")).await?;
    }
    // The version row is already current: `apply` wrote it, and the pass
    // did not finish. That is the only trace the next boot has.
    handle
        .conn()
        .query("UPSERT uom_symbol_pass:symbols SET state = 'owed'")
        .await?
        .check()?;
    xlarge_module_uom::migrate(&handle).await?;
    assert_eq!(
        xlarge_module_uom::actions::by_code(&handle, "US/CM")
            .await?
            .symbol
            .as_deref(),
        Some("\u{b5}S/cm")
    );
    let mg = xlarge_module_uom::actions::by_code(&handle, "MG/L").await?;
    assert_eq!(mg.symbol.as_deref(), Some("mg/L"));

    let edit: xlarge_module_uom::model::UnitEdit = serde_json::from_value(serde_json::json!({
        "id": mg.id, "version": mg.version, "symbol": null
    }))
    .expect("an edit");
    xlarge_module_uom::actions::update(&handle, edit).await?;
    handle
        .conn()
        .query("UPSERT uom_symbol_pass:symbols SET state = 'owed'")
        .await?
        .check()?;
    xlarge_module_uom::migrate(&handle).await?;
    assert_eq!(
        xlarge_module_uom::actions::by_code(&handle, "MG/L")
            .await?
            .symbol,
        None,
        "a symbol somebody took away was written back"
    );
    assert_eq!(
        xlarge_module_uom::actions::by_code(&handle, "US/CM")
            .await?
            .symbol
            .as_deref(),
        Some("\u{b5}S/cm")
    );
    Ok(())
}
