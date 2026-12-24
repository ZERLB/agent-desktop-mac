use super::*;

fn response_with(rows: u64, changes: u64) -> Value {
    let mut response = json!({ "match": { "role": "button" } });
    FindGaps { rows, changes }.attach(&mut response);
    response
}

#[test]
fn an_answer_over_the_whole_window_says_nothing_more() {
    assert_eq!(
        response_with(0, 0),
        json!({ "match": { "role": "button" } })
    );
}

#[test]
fn each_gap_carries_its_size_and_what_to_do_about_it() {
    let response = response_with(1496, 7);

    assert_eq!(response["rows_not_searched"]["rows"], 1496);
    assert_eq!(response["changed_while_reading"]["changes"], 7);
    let rows_note = response["rows_not_searched"]["note"].as_str().unwrap();
    assert!(rows_note.contains("--timeout-ms"), "{rows_note}");
    let changes_note = response["changed_while_reading"]["note"].as_str().unwrap();
    assert!(changes_note.contains("Run find again"), "{changes_note}");
}
