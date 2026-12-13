use super::strip_cards;

#[test]
fn a_card_number_does_not_leave_in_a_webhook_body() {
    let body = strip_cards(crate::registry::redact(serde_json::json!({
        "summary": "Hook",
        "card_number": "4111111111111111",
        "cvv": "123",
        "secret": "keep-me",
    })));
    let text = body.to_string();
    assert!(!text.contains("4111"), "{text}");
    assert!(!text.contains("123"), "{text}");
    assert!(!text.contains("keep-me"), "{text}");
    assert!(text.contains("Hook"), "{text}");
}
