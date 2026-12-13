use super::predicted_score;

#[test]
fn the_score_is_the_source_s_win_rate_or_the_workspace_s() {
    assert_eq!(predicted_score("manual", &[]), None);
    // 1 won and 2 lost of this source is 33. Another source does not move it.
    let rows = vec![
        ("won".to_string(), "manual".to_string(), 1),
        ("lost".to_string(), "manual".to_string(), 2),
        ("won".to_string(), "website".to_string(), 9),
    ];
    assert_eq!(predicted_score("manual", &rows), Some(33));
    // 3 won and 1 lost is 75.
    let rows = vec![
        ("won".to_string(), "website".to_string(), 3),
        ("lost".to_string(), "website".to_string(), 1),
    ];
    assert_eq!(predicted_score("website", &rows), Some(75));
    // None of this source decided, and the workspace has only losses: 0.
    let rows = vec![("lost".to_string(), "manual".to_string(), 2)];
    assert_eq!(predicted_score("website", &rows), Some(0));
    // None of this source decided: 3 won and 1 lost across the workspace is 75.
    let rows = vec![
        ("won".to_string(), "manual".to_string(), 3),
        ("lost".to_string(), "event".to_string(), 1),
    ];
    assert_eq!(predicted_score("website", &rows), Some(75));
}
