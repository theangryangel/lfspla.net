use super::*;

#[test]
fn event_filters_require_positive_ids_and_explicit_date_offsets() {
    let now = time::macros::datetime!(2030-01-01 12:00 UTC);
    let empty: EventQuery = serde_urlencoded::from_str("").unwrap();
    assert_eq!(empty.filter(now).unwrap().starts_from, now);
    for query in [
        "league_id=0",
        "season_id=-1",
        "starts_from=2030-01-01",
        "starts_from=2030-01-01T12:00:00",
        "starts_before=2029-01-01T00:00:00Z",
        "starts_from=2030-01-01T12:00:00Z&starts_before=2030-01-01T12:00:00Z",
    ] {
        assert!(
            serde_urlencoded::from_str::<EventQuery>(query)
                .unwrap()
                .filter(now)
                .is_err(),
            "accepted {query}"
        );
    }
    let query: EventQuery = serde_urlencoded::from_str(
        "starts_from=2030-01-01T13:00:00%2B01:00&starts_before=2030-01-02T00:00:00Z",
    )
    .unwrap();
    assert_eq!(query.filter(now).unwrap().starts_from, now);
}
