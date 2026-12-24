use super::super::test_support::{evidence, node, tree};
use super::*;
use crate::{
    AdapterError, ErrorCode,
    locator::live_locator::incomplete_locator_error,
    wait::deadline::{VirtualClock, sleep},
};
use support::{ListWindow, request};

#[path = "long_lists_test_support.rs"]
mod support;

const ALL: LocatorSelection = LocatorSelection::All { limit: None };

#[test]
fn a_list_that_fits_in_the_time_is_searched_whole() {
    let _clock = VirtualClock::freeze();
    let window = ListWindow::with(60, 0..10);

    let answer = window.find("row 3", ALL, 5_000).unwrap();

    assert_eq!(answer.meta.total_matches, 1);
    assert!(answer.meta.selection_complete);
    assert_eq!(answer.meta.rows_not_searched, 0);
    assert_eq!(window.reads(), [(true, true), (false, true)]);
}

#[test]
fn a_match_on_screen_answers_at_once_when_the_rest_would_not_fit() {
    let clock = VirtualClock::freeze();
    let window = ListWindow::with(1_500, 0..10);

    let answer = window.find("row 3", ALL, 5_000).unwrap();

    assert_eq!(answer.meta.total_matches, 1);
    assert_eq!(answer.meta.rows_not_searched, 1_490);
    assert!(answer.meta.truncated);
    assert_eq!(window.reads().len(), 1);
    assert!(clock.elapsed() < Duration::from_millis(100));
}

#[test]
fn a_first_match_on_screen_needs_only_the_rows_ahead_of_it() {
    let _clock = VirtualClock::freeze();
    let top = ListWindow::with(1_500, 0..10);
    let answer = top.find("row 3", LocatorSelection::First, 5_000).unwrap();
    assert!(answer.meta.selection_complete);
    assert_eq!(answer.meta.rows_not_searched, 0);
    assert_eq!(top.reads().len(), 1);

    let scrolled = ListWindow::with(1_500, 1_200..1_210);
    let answer = scrolled
        .find("row 1203", LocatorSelection::First, 5_000)
        .unwrap();
    assert_eq!(answer.meta.rows_not_searched, 1_200);
    assert_eq!(scrolled.reads().len(), 1);
}

#[test]
fn a_match_off_screen_is_found_with_the_time_there_is() {
    let _clock = VirtualClock::freeze();
    let window = ListWindow::with(1_500, 0..10);

    let answer = window.find("row 300", ALL, 5_000).unwrap();

    assert_eq!(answer.meta.total_matches, 1);
    assert!(!answer.meta.selection_complete);
    let unread = answer.meta.rows_not_searched;
    assert!((900..1_200).contains(&unread), "{unread} rows");
    assert_eq!(window.reads().len(), 2);
}

#[test]
fn rows_left_unread_without_a_match_are_an_error_that_counts_them() {
    let _clock = VirtualClock::freeze();
    let window = ListWindow::with(1_500, 0..10);

    let error = window.find("row 1400", LocatorSelection::First, 5_000);

    let AppError::Adapter(error) = error.err().unwrap() else {
        panic!("expected an adapter error");
    };
    let details = error.details.unwrap();
    assert_eq!(details["cause"], "unread_rows");
    assert_eq!(details["query_stats"]["reads"]["observation_attempts"], 1);
    let read = details["query_stats"]["traversal"]["limits"]["rows_read"].as_u64();
    let read = read.expect("the rows read");
    assert!((300..600).contains(&read), "{read} rows");
    let unread = 1_500 - read;
    assert!(
        error.message.contains(&format!("{read} rows")),
        "{}",
        error.message
    );
    assert!(
        error.message.contains(&format!("{unread} more")),
        "{}",
        error.message
    );

    let answer = window
        .find("row 1400", LocatorSelection::First, 60_000)
        .unwrap();
    assert!(answer.meta.selection_complete);
}

#[test]
fn a_count_and_a_last_match_go_straight_to_every_row() {
    for selection in [
        LocatorSelection::Count,
        LocatorSelection::Last,
        LocatorSelection::Strict,
    ] {
        let _clock = VirtualClock::freeze();
        let window = ListWindow::with(60, 0..10);
        let answer = window.find("row 40", selection, 5_000).unwrap();
        assert_eq!(answer.meta.total_matches, 1);
        assert!(answer.meta.selection_complete);
        assert_eq!(window.reads(), [(false, true)]);
    }
}

#[test]
fn a_list_rebuilt_once_is_read_again_from_that_moment() {
    let clock = VirtualClock::freeze();
    let window = ListWindow::rebuilding(300, |read| (read == 1).then_some(150));

    let answer = window.find("row 290", ALL, 60_000).unwrap();

    assert!(answer.meta.selection_complete);
    assert_eq!(answer.meta.changed_while_reading, 0);
    assert_eq!(window.reads().len(), 3);
    assert!(clock.elapsed() < Duration::from_millis(4_800));
}

#[test]
fn a_list_rebuilt_faster_than_it_can_be_read_gives_what_was_found() {
    let _clock = VirtualClock::freeze();
    let window = ListWindow::rebuilding(500, |read| (read > 0).then_some(400));

    let answer = window.find("row 200", ALL, 60_000).unwrap();

    assert_eq!(answer.meta.total_matches, 1);
    assert_eq!(answer.meta.changed_while_reading, 1);
    assert_eq!(answer.meta.rows_not_searched, 1);
    assert_eq!(
        window.reads(),
        [(true, true), (false, true), (false, true), (false, false)],
        "the same loss twice makes the next read go on past it"
    );

    let error = window.find("row 999", LocatorSelection::First, 60_000);
    let AppError::Adapter(error) = error.err().unwrap() else {
        panic!("expected an adapter error");
    };
    assert_eq!(error.details.unwrap()["cause"], "window_changed");
}

#[test]
fn a_change_with_no_time_to_read_again_does_not_stop_the_search() {
    let _clock = VirtualClock::freeze();
    let window = ListWindow::rebuilding(420, |read| (read > 0).then_some(20));

    let answer = window.find("row 200", ALL, 5_000).unwrap();

    assert_eq!(answer.meta.total_matches, 1);
    assert_eq!(answer.meta.changed_while_reading, 1);
    assert_eq!(window.reads(), [(true, true), (false, false)]);
}

#[test]
fn a_match_on_screen_outlives_a_further_read_that_loses_it() {
    for (code, stands) in [
        (ErrorCode::StaleRef, true),
        (ErrorCode::Timeout, true),
        (ErrorCode::PermDenied, false),
    ] {
        let _clock = VirtualClock::freeze();
        let window = ListWindow::with(60, 0..10);
        let request = request(ALL, 5_000);
        let answer = resolve_by_rows(&request, |rows| match rows {
            Rows::OnScreen => window.read("row 3", &request, rows),
            _ => Err(AdapterError::new(code.clone(), "the rows moved")
                .with_disposition(crate::DeliverySemantics::not_delivered())
                .into()),
        });
        assert_eq!(
            answer.ok().map(|answer| answer.meta.rows_not_searched),
            stands.then_some(50),
            "{code:?}"
        );
    }
}

#[test]
fn a_match_that_moves_is_searched_again_while_there_is_time() {
    for (moves, reads, found) in [(2, 6, true), (9, 6, false)] {
        let _clock = VirtualClock::freeze();
        let window = ListWindow::with(60, 0..10);
        let request = request(ALL, 5_000);
        let mut passes = 0;
        let mut moved = 0;
        let answer = resolve_by_rows(&request, |rows| {
            passes += 1;
            if !rows.only_on_screen() && moved < moves {
                moved += 1;
                return Err(AdapterError::new(ErrorCode::StaleRef, "the row moved")
                    .with_disposition(crate::DeliverySemantics::not_delivered())
                    .into());
            }
            window.read("row 40", &request, rows)
        });
        assert_eq!(answer.is_ok(), found);
        assert_eq!(passes, reads);
    }
}

#[test]
fn a_moved_match_is_reported_when_another_round_would_not_fit_or_help() {
    for (fails_on_screen, passes_made) in [(true, 1), (false, 2)] {
        let _clock = VirtualClock::freeze();
        let window = ListWindow::with(60, 0..10);
        let request = request(ALL, 5_000);
        let mut passes = 0;
        let answer = resolve_by_rows(&request, |rows| {
            passes += 1;
            if rows.only_on_screen() && !fails_on_screen {
                return window.read("row 40", &request, rows);
            }
            sleep(Duration::from_secs(3));
            Err(AdapterError::new(ErrorCode::StaleRef, "the row moved").into())
        });
        assert_eq!(answer.err().unwrap().code(), "STALE_REF");
        assert_eq!(passes, passes_made);
    }
}

#[test]
fn rows_ahead_of_the_match_are_told_from_the_ones_after_it() {
    let mut nodes = vec![
        node(0, evidence("window", None), vec![1, 5], &[]),
        node(1, evidence("list", None), vec![2, 3, 4], &[0]),
    ];
    for (order, row) in [(2, 5), (3, 6), (4, 9)] {
        nodes.push(node(order, evidence("cell", None), vec![], &[0, row]));
    }
    nodes.push(node(5, evidence("button", None), vec![], &[1]));
    nodes[1].children_count = Some(40);
    let observed = tree(nodes, vec![0], false);

    assert_eq!(unread_rows(&observed, None), 37);
    assert_eq!(unread_rows(&observed, Some(1)), 0);
    assert_eq!(unread_rows(&observed, Some(2)), 5);
    assert_eq!(unread_rows(&observed, Some(4)), 7);
    assert_eq!(unread_rows(&observed, Some(5)), 37);
}

#[test]
fn an_incomplete_count_still_says_why() {
    let _clock = VirtualClock::freeze();
    let window = ListWindow::with(1_500, 0..10);

    let count = window.find("row 3", LocatorSelection::Count, 5_000);

    let details = match count {
        Ok(answer) => incomplete_locator_error(&answer).details,
        Err(AppError::Adapter(error)) => error.details,
        Err(other) => panic!("expected an adapter error, got {other}"),
    };
    assert_ne!(details.unwrap()["cause"], "unreadable_elements");
}
