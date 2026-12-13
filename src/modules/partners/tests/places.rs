//! Places (spec 192): a partner's coordinates come through the port from a
//! fake server; a suggestion list uses the same port; the map page's tile
//! address is a setting and no tile is loaded.

use std::future::Future;
use std::pin::Pin;
use std::sync::LazyLock;

use rust_decimal::Decimal;
use xlarge_module_partners::model::{Kind, NewPartner};
use xlarge_module_partners::places::{self, Geocoder, Place};
use xlarge_platform::error::Result;

struct Fake;

static FAKE: Fake = Fake;

impl Geocoder for Fake {
    fn lookup<'a>(
        &'a self,
        query: &'a str,
    ) -> Pin<Box<dyn Future<Output = Result<Option<Place>>> + Send + 'a>> {
        Box::pin(async move {
            if query.contains("Ankara") {
                Ok(Some(Place {
                    display_name: "Atatürk Bulvarı 1, Ankara".into(),
                    latitude: Decimal::from_str_exact("39.9208").expect("a latitude"),
                    longitude: Decimal::from_str_exact("32.8541").expect("a longitude"),
                }))
            } else {
                Ok(None)
            }
        })
    }

    fn suggest<'a>(
        &'a self,
        query: &'a str,
        _limit: usize,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<Place>>> + Send + 'a>> {
        Box::pin(async move {
            Ok(vec![Place {
                display_name: format!("{query}, Ankara"),
                latitude: Decimal::from_str_exact("39.9208").expect("a latitude"),
                longitude: Decimal::from_str_exact("32.8541").expect("a longitude"),
            }])
        })
    }
}

static WIRED: LazyLock<()> = LazyLock::new(|| places::wire(&FAKE));

#[tokio::test]
async fn a_partners_coordinates_come_through_the_port() -> Result<()> {
    LazyLock::force(&WIRED);
    let handle = crate::rules::ready().await?;
    let partner = xlarge_module_partners::actions::create(
        &handle,
        NewPartner {
            name: "Ankara customer".into(),
            kind: Kind::Customer,
            address: Some("Atatürk Bulvarı 1".into()),
            city: Some("Ankara".into()),
            ..NewPartner::default()
        },
    )
    .await?;
    let filled = places::geocode(&handle, &partner.id, partner.version).await?;
    assert_eq!(filled.latitude.expect("a latitude").to_string(), "39.9208");
    assert_eq!(
        filled.longitude.expect("a longitude").to_string(),
        "32.8541"
    );

    let map = places::map(&handle).await?;
    assert_eq!(map["count"], 1);
    assert_eq!(map["items"][0]["id"], partner.id);
    assert!(
        map["tilesUrl"]
            .as_str()
            .expect("a tile address")
            .contains("openstreetmap"),
        "{map:?}"
    );

    let suggested = places::suggest("Atatürk", 5).await?;
    assert_eq!(suggested.len(), 1);
    assert!(suggested[0].display_name.contains("Atatürk"));
    Ok(())
}

#[tokio::test]
async fn an_address_the_port_does_not_know_leaves_the_coordinates_empty() -> Result<()> {
    LazyLock::force(&WIRED);
    let handle = crate::rules::ready().await?;
    let partner = xlarge_module_partners::actions::create(
        &handle,
        NewPartner {
            name: "Nowhere".into(),
            kind: Kind::Customer,
            address: Some("A street nobody has".into()),
            city: Some("Nowhere".into()),
            ..NewPartner::default()
        },
    )
    .await?;
    let refused = places::geocode(&handle, &partner.id, partner.version).await;
    assert_eq!(
        refused.expect_err("no place").code,
        "partners.no_such_place"
    );
    let again = xlarge_module_partners::actions::get(&handle, &partner.id).await?;
    assert!(again.latitude.is_none());
    Ok(())
}
