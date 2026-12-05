use super::choose;
use agent_desktop_core::{AdapterError, ErrorCode};

fn cannot_complete() -> AdapterError {
    AdapterError::new(ErrorCode::Timeout, "Could not read focused application")
}

#[test]
fn a_system_wide_answer_is_kept_without_asking_the_window_server() {
    let chosen = choose(Ok(Some(41)), || panic!("window server must not be asked"));
    assert_eq!(chosen.unwrap(), Some(41));
}

#[test]
fn a_failed_system_wide_read_takes_the_window_server_front_process() {
    let chosen = choose(Err(cannot_complete()), || Some(93));
    assert_eq!(chosen.unwrap(), Some(93));
}

#[test]
fn a_missing_system_wide_answer_takes_the_window_server_front_process() {
    let chosen = choose(Ok(None), || Some(93));
    assert_eq!(chosen.unwrap(), Some(93));
}

#[test]
fn a_failed_read_the_window_server_cannot_replace_stays_failed() {
    let error = choose(Err(cannot_complete()), || None).unwrap_err();
    assert_eq!(error.code, ErrorCode::Timeout);
}

#[test]
fn no_answer_from_either_source_is_no_focused_application() {
    assert_eq!(choose(Ok(None), || None).unwrap(), None);
}

#[test]
fn a_denied_permission_is_not_replaced_by_the_window_server() {
    let denied = AdapterError::new(ErrorCode::PermDenied, "Accessibility denied");
    let error = choose(Err(denied), || panic!("window server must not be asked")).unwrap_err();
    assert_eq!(error.code, ErrorCode::PermDenied);
}
