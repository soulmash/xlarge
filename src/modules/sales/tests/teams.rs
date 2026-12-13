//! A sales team on a quote, an opportunity and an order (spec 178).

use rust_decimal::Decimal;
use serde_json::json;
use xlarge_module_sales::actions;
use xlarge_module_sales::model::{At, ById, NewLine, NewQuote};
use xlarge_module_sales::orders;
use xlarge_module_sales::teams::{self, AssignTeam, NewTeam, TeamChange, TeamMembers};
use xlarge_platform::error::Result;
use xlarge_platform::identity::{self, NewUser, Role};
use xlarge_platform::page::Page;

use super::rules::ready;

#[tokio::test]
async fn a_sales_team_is_named_on_a_quote_an_opportunity_and_an_order() -> Result<()> {
    let world = ready().await?;
    identity::create_user(
        &world.handle,
        NewUser {
            email: "seller@example.com".into(),
            name: "Seller".into(),
            role: Role::Manager,
            password: Some("a long enough password".into()),
        },
    )
    .await?;

    let team = teams::add(
        &world.handle,
        NewTeam {
            name: " North ".into(),
            leader: Some("manager@example.com".into()),
        },
    )
    .await?;
    assert_eq!(team.name, "North");
    assert_eq!(team.leader.as_deref(), Some("manager@example.com"));

    let taken = teams::add(
        &world.handle,
        NewTeam {
            name: "north".into(),
            leader: None,
        },
    )
    .await
    .unwrap_err();
    assert_eq!(taken.code, "sales.team_taken", "{taken:?}");

    let unknown = teams::set_members(
        &world.handle,
        TeamMembers {
            id: team.id.clone(),
            version: team.version,
            members: vec!["nobody@example.com".into()],
        },
    )
    .await
    .unwrap_err();
    assert_eq!(unknown.code, "sales.no_such_person");

    let team = teams::set_members(
        &world.handle,
        TeamMembers {
            id: team.id.clone(),
            version: team.version,
            members: vec![
                "seller@example.com".into(),
                "manager@example.com".into(),
                "seller@example.com".into(),
            ],
        },
    )
    .await?;
    assert_eq!(
        team.members,
        vec![
            "manager@example.com".to_string(),
            "seller@example.com".to_string()
        ]
    );
    assert_eq!(team.people, "manager@example.com, seller@example.com");

    let stale = teams::update(
        &world.handle,
        TeamChange {
            id: team.id.clone(),
            version: 1,
            name: None,
            leader: None,
            archived: Some(true),
        },
    )
    .await
    .unwrap_err();
    assert_eq!(stale.code, "sales.stale");

    let quote = actions::create(
        &world.ctx,
        NewQuote {
            partner: world.customer.clone(),
            currency: None,
            valid_until: Some("2026-12-31".into()),
            note: None,
            prepayment_percent: None,
        },
    )
    .await?;
    actions::add_line(
        &world.ctx,
        NewLine {
            id: quote.row.id.clone(),
            version: None,
            panel: None,
            product: Some("VISIT".into()),
            variant: None,
            description: None,
            qty: Decimal::ONE,
            unit: None,
            unit_price: None,
            discount: None,
            vat_code: None,
        },
    )
    .await?;
    let on_quote = teams::assign(
        &world.handle,
        AssignTeam {
            kind: "quote".into(),
            id: quote.row.id.clone(),
            team: Some(Some(team.id.clone())),
        },
    )
    .await?;
    assert_eq!(on_quote.team_name.as_deref(), Some("North"));

    let quote = actions::get(&world.handle, &quote.row.id).await?;
    let sent = actions::send(
        &world.ctx,
        At {
            id: quote.row.id.clone(),
            version: quote.row.version,
        },
    )
    .await?;
    let accepted = actions::accept(
        &world.ctx,
        At {
            id: sent.row.id.clone(),
            version: sent.row.version,
        },
    )
    .await?;
    let order = orders::from_quote(
        &world.ctx,
        ById {
            id: accepted.row.id.clone(),
        },
    )
    .await?;
    let on_order = teams::of(&world.handle, "order", &order.row.id).await?;
    assert_eq!(on_order.team_name.as_deref(), Some("North"));
    assert_eq!(on_order.team.as_deref(), Some(team.id.as_str()));

    xlarge_module_crm::migrate(&world.handle).await?;
    xlarge_module_crm::seed(&world.handle).await?;
    let lead = xlarge_module_crm::pipeline::create(
        &world.ctx,
        serde_json::from_value(json!({ "title": "A lead" })).unwrap(),
    )
    .await?;
    let on_lead = teams::assign(
        &world.handle,
        AssignTeam {
            kind: "lead".into(),
            id: lead.id.clone(),
            team: Some(Some(team.id.clone())),
        },
    )
    .await?;
    assert_eq!(on_lead.team_name.as_deref(), Some("North"));

    let deal = xlarge_module_crm::deals::open_deal(
        &world.ctx,
        serde_json::from_value(json!({ "title": "A deal", "partner": world.customer })).unwrap(),
    )
    .await?;
    let on_deal = teams::assign(
        &world.handle,
        AssignTeam {
            kind: "deal".into(),
            id: deal.id.clone(),
            team: Some(Some(team.id.clone())),
        },
    )
    .await?;
    assert_eq!(on_deal.team.as_deref(), Some(team.id.as_str()));

    let kind = teams::assign(
        &world.handle,
        AssignTeam {
            kind: "invoice".into(),
            id: quote.row.id.clone(),
            team: Some(Some(team.id.clone())),
        },
    )
    .await
    .unwrap_err();
    assert_eq!(kind.code, "sales.team_kind");

    let archived = teams::update(
        &world.handle,
        TeamChange {
            id: team.id.clone(),
            version: team.version,
            name: None,
            leader: None,
            archived: Some(true),
        },
    )
    .await?;
    assert!(archived.archived);
    let refused = teams::assign(
        &world.handle,
        AssignTeam {
            kind: "order".into(),
            id: order.row.id.clone(),
            team: Some(Some(team.id.clone())),
        },
    )
    .await
    .unwrap_err();
    assert_eq!(refused.code, "sales.team_archived");

    let cleared = teams::assign(
        &world.handle,
        AssignTeam {
            kind: "deal".into(),
            id: deal.id,
            team: Some(None),
        },
    )
    .await?;
    assert!(cleared.team.is_none());
    assert!(cleared.team_name.is_none());

    let listed = teams::list(
        &world.handle,
        Page {
            cursor: None,
            limit: Some(20),
            query: None,
        },
    )
    .await?;
    assert_eq!(listed.rows.len(), 1);
    assert_eq!(listed.rows[0].name, "North");
    Ok(())
}
