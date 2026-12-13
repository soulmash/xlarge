//! Overtime reaches the payslip as an extra (spec 178, gap list C, task 41):
//! attendance's hours beyond the week, at the person's hourly cost and the
//! rule's multiplier, added to the month's extra once.

use rust_decimal::Decimal;
use xlarge_module_employees::model::{Linking, NewEmployee};
use xlarge_module_payroll::model::{Accepting, At, NewCard, NewParameter, NewRun};
use xlarge_module_payroll::{cards, rates, runs};
use xlarge_platform::clock::Clock;
use xlarge_platform::context::Ctx;
use xlarge_platform::db::{Db, Handle, TenantId};
use xlarge_platform::error::Result;
use xlarge_platform::files::Store;
use xlarge_platform::identity::{self, NewUser, Role};
use xlarge_platform::tenant;

fn d(text: &str) -> Decimal {
    Decimal::from_str_exact(text).expect("a decimal")
}

async fn setup() -> Result<(Db, Handle, Ctx)> {
    let db = Db::in_memory()
        .await?
        .with_clock(Clock::fixed("2026-10-14T09:00:00Z").expect("an instant"));
    tenant::create(
        &db,
        tenant::NewTenant {
            key: "acme".into(),
            name: "Acme".into(),
            timezone: Some("UTC".into()),
            base_currency: None,
            state: None,
        },
    )
    .await?;
    for module in [
        "payroll",
        "employees",
        "attendance",
        "accounting",
        "partners",
    ] {
        xlarge_platform::entitlement::grant(&db, "acme", module, None, None).await?;
    }
    let handle = db.tenant(&TenantId::parse("acme")?).await?;
    identity::migrate(&handle).await?;
    xlarge_module_partners::migrate(&handle).await?;
    xlarge_module_currency::migrate(&handle).await?;
    xlarge_module_currency::actions::seed(&handle).await?;
    xlarge_module_invoice::migrate(&handle).await?;
    xlarge_module_accounting::migrate(&handle).await?;
    xlarge_module_accounting::extend(&handle).await?;
    xlarge_module_accounting::ledger::seed(&handle).await?;
    xlarge_module_accounting::posting::seed(&handle).await?;
    xlarge_module_employees::migrate(&handle).await?;
    xlarge_module_attendance::migrate(&handle).await?;
    xlarge_module_attendance::seed(&handle).await?;
    xlarge_module_payroll::migrate(&handle).await?;
    identity::create_user(
        &handle,
        NewUser {
            email: "owner@acme.test".into(),
            name: "Owner".into(),
            role: Role::Owner,
            password: Some("a long enough password".into()),
        },
    )
    .await?;
    let grant = identity::sign_in(&handle, "owner@acme.test", "a long enough password").await?;
    let ctx = Ctx::open(&db, &Store::in_memory(), "acme", &grant.token).await?;
    Ok((db, handle, ctx))
}

async fn the_year(ctx: &Ctx) -> Result<()> {
    for (key, value) in [
        ("min_wage_monthly", "20000"),
        ("sgk_employee_rate", "0.14"),
        ("unemployment_employee_rate", "0.01"),
        ("sgk_employer_rate", "0.20"),
        ("unemployment_employer_rate", "0.02"),
        ("treasury_discount_rate", "0.02"),
        ("base_ceiling_multiple", "5"),
        ("tax_bracket_1_upto", "100000"),
        ("tax_bracket_1_rate", "0.10"),
        ("tax_bracket_2_upto", "200000"),
        ("tax_bracket_2_rate", "0.20"),
        ("tax_bracket_3_upto", "500000"),
        ("tax_bracket_3_rate", "0.30"),
        ("tax_bracket_4_upto", "1000000"),
        ("tax_bracket_4_rate", "0.35"),
        ("tax_bracket_5_rate", "0.40"),
        ("stamp_tax_rate", "0.01"),
    ] {
        rates::create(
            ctx,
            NewParameter {
                key: key.into(),
                value: d(value),
                first_day: "2026-01-01".into(),
                last_day: Some("2026-12-31".into()),
                kind: None,
                source: None,
                note: None,
            },
        )
        .await?;
    }
    rates::accept(
        ctx,
        Accepting {
            from: "2026-01-01".into(),
            until: "2026-12-31".into(),
        },
    )
    .await?;
    Ok(())
}

async fn day_worked(handle: &Handle, person: &str, day: &str) -> Result<()> {
    for (kind, time) in [("in", "08:00"), ("out", "16:00")] {
        handle
            .conn()
            .query(
                "CREATE clock_line SET person = type::record('app_user', $person),
                     kind = $kind, at = <datetime>$at, day = $day,
                     by = type::record('app_user', $person);",
            )
            .bind(("person", person.to_string()))
            .bind(("kind", kind))
            .bind(("at", format!("{day}T{time}:00Z")))
            .bind(("day", day.to_string()))
            .await
            .map_err(xlarge_platform::error::AppError::from)?;
    }
    Ok(())
}

#[tokio::test]
async fn the_week_s_overtime_is_the_month_s_extra_at_the_hourly_cost() -> Result<()> {
    let (_db, handle, owner) = setup().await?;
    let user = identity::create_user(
        &handle,
        NewUser {
            email: "ben@acme.test".into(),
            name: "Ben".into(),
            role: Role::Staff,
            password: Some("a long enough password".into()),
        },
    )
    .await?;
    let card = xlarge_module_employees::actions::create(
        &handle,
        "system",
        NewEmployee {
            name: "Ben".into(),
            phone: None,
            position: None,
            department: None,
            manager: None,
            hired_at: Some("2020-01-01".into()),
        },
    )
    .await?;
    xlarge_module_employees::actions::link_user(
        &handle,
        Linking {
            id: card.id.clone(),
            version: card.version,
            user: Some(Some(user.id.clone())),
        },
    )
    .await?;
    xlarge_module_employees::actions::set_hour_cost(
        &handle,
        xlarge_module_employees::model::SetHourCost {
            employee: card.id.clone(),
            kurus: 10_000,
            valid_from: "2026-01-01".into(),
        },
    )
    .await?;
    the_year(&owner).await?;
    cards::create(
        &owner,
        NewCard {
            employee: card.id.clone(),
            from_on: "2026-01-01".into(),
            gross: d("30000"),
            meal_daily: None,
            travel_daily: None,
            disability: None,
            note: None,
        },
    )
    .await?;
    // Six eight-hour days: three hours over forty-five, one and a half times
    // a hundred lira an hour is four hundred and fifty.
    for day in [
        "2026-10-05",
        "2026-10-06",
        "2026-10-07",
        "2026-10-08",
        "2026-10-09",
        "2026-10-10",
    ] {
        day_worked(&handle, &user.id, day).await?;
    }
    let run = runs::create(
        &owner,
        NewRun {
            month: "2026-10".into(),
        },
    )
    .await?;
    let worked = runs::work_out(
        &owner,
        At {
            id: run.row.id.clone(),
            version: run.row.version,
        },
    )
    .await?;
    let line = worked
        .lines
        .iter()
        .find(|line| line.employee == card.id)
        .expect("the payslip");
    assert_eq!(line.overtime_hours, d("3"));
    assert_eq!(line.overtime_pay, d("450.00"));
    assert_eq!(line.extra, d("450.00"));
    assert!(line.total_pay > d("30000"));
    Ok(())
}
