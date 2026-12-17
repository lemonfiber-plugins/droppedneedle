use lemonfiber_ports::service::CandidateState;

use super::{album_state, an_mbid, artist_state, year, Release};

fn released(date: Option<&str>) -> Release {
    Release {
        id: String::new(),
        title: String::new(),
        first_release_date: date.map(str::to_owned),
        year: None,
        in_library: false,
        requested: false,
    }
}

#[test]
fn a_musicbrainz_id_is_five_groups_of_hexadecimal_digits() {
    assert!(an_mbid("b1392450-e666-3926-a536-22c65f834433"));
    assert!(an_mbid("B1392450-E666-3926-A536-22C65F834433"));
    for not in [
        "",
        "conformance",
        "b1392450-e666-3926-a536",
        "b1392450-e666-3926-a536-22c65f834433-0",
        "b1392450e666-3926-a536-22c65f834433-",
        "g1392450-e666-3926-a536-22c65f834433",
        "b1392450-e666-3926-a536-22c65f83443",
        "../../../../-e666-3926-a536-22c65f834433",
    ] {
        assert!(!an_mbid(not), "{not}");
    }
}

#[test]
fn an_album_is_out_by_a_day_it_came_out_on_or_before() {
    assert!(released(Some("2026-06-15")).out_by("2026-06-15"));
    assert!(released(Some("1997-05-21")).out_by("2026-06-15"));
    assert!(released(Some("2026")).out_by("2026-06-15"));
    assert!(!released(Some("2026-06-16")).out_by("2026-06-15"));
    assert!(!released(Some("2027")).out_by("2026-06-15"));
    assert!(!released(Some("")).out_by("2026-06-15"));
    assert!(!released(None).out_by("2026-06-15"));
}

#[test]
fn a_year_a_candidate_cannot_hold_is_left_out() {
    assert_eq!(year(Some(1997)), Some(1997));
    assert_eq!(year(Some(-1)), None);
    assert_eq!(year(Some(70_000)), None);
    assert_eq!(year(None), None);
}

#[test]
fn an_album_held_is_here_asked_for_is_asked_and_otherwise_may_be_asked_for() {
    assert_eq!(album_state(true, true), CandidateState::Here);
    assert_eq!(album_state(false, true), CandidateState::Asked);
    assert_eq!(album_state(false, false), CandidateState::MayAsk);
}

#[test]
fn an_artist_any_of_which_is_held_is_partly_here_and_one_followed_asked() {
    assert_eq!(artist_state(true, true), CandidateState::PartlyHere);
    assert_eq!(artist_state(false, true), CandidateState::Asked);
    assert_eq!(artist_state(false, false), CandidateState::MayAsk);
}
