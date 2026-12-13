use xlarge_platform::phone;

#[test]
fn a_turkish_trunk_number_and_an_international_one_become_e164() {
    assert_eq!(
        phone::kept(Some("0212 555 00 00".into()))
            .unwrap()
            .as_deref(),
        Some("+902125550000")
    );
    assert_eq!(
        phone::kept(Some("+90 (212) 555-00-00".into()))
            .unwrap()
            .as_deref(),
        Some("+902125550000")
    );
    assert_eq!(
        phone::kept(Some("0090 212 555 00 00".into()))
            .unwrap()
            .as_deref(),
        Some("+902125550000")
    );
    assert_eq!(
        phone::kept(Some("+1 631-555-1234".into()))
            .unwrap()
            .as_deref(),
        Some("+16315551234"),
        "a country already named is not rewritten as Turkey"
    );
    assert_eq!(
        phone::kept(Some("0044 20 7946 0958".into()))
            .unwrap()
            .as_deref(),
        Some("+442079460958")
    );
    assert_eq!(
        phone::kept(Some("16315551234".into())).unwrap().as_deref(),
        Some("+16315551234")
    );
    assert_eq!(phone::kept(None).unwrap(), None);
    assert_eq!(phone::kept(Some("   ".into())).unwrap(), None);
}

#[test]
fn a_short_number_letters_and_a_plus_zero_are_refused() {
    for raw in ["123", "0212", "abc", "+0123456789", "0212 555 00 00 x12"] {
        let err = phone::kept(Some(raw.into())).expect_err(raw);
        assert_eq!(err.code, "phone.not_a_number", "{raw}");
        assert_eq!(err.field.as_deref(), Some("phone"), "{raw}");
    }
}
