use super::{Opening, first_offered, not_offered};
use crate::actions::select::offer_watch::Offer;
use agent_desktop_core::{AdapterError, DeliverySemantics, ErrorCode};

fn run(
    applies: impl Fn(Opening) -> bool,
    offered_after: Option<Opening>,
) -> (Option<Opening>, Vec<Opening>) {
    let mut opened = Vec::new();
    let found = first_offered(
        |opening| {
            if applies(opening) {
                opened.push(opening);
            }
            Ok(applies(opening))
        },
        |opening| Ok((Some(opening) == offered_after).then_some(opening)),
    )
    .expect("no step fails");
    (found, opened)
}

#[test]
fn an_open_list_is_used_as_it_is() {
    let (found, opened) = run(|_| true, Some(Opening::AlreadyOpen));

    assert_eq!(found, Some(Opening::AlreadyOpen));
    assert_eq!(opened, [Opening::AlreadyOpen]);
}

#[test]
fn a_list_that_opens_on_focus_is_never_pressed() {
    let closed = |opening| opening != Opening::AlreadyOpen;
    let (found, opened) = run(closed, Some(Opening::Focus));

    assert_eq!(found, Some(Opening::Focus));
    assert_eq!(opened, [Opening::Focus]);
}

#[test]
fn text_is_entered_only_when_neither_focus_nor_a_press_offers_the_option() {
    let closed = |opening| opening != Opening::AlreadyOpen;
    let (found, opened) = run(closed, Some(Opening::Text));

    assert_eq!(found, Some(Opening::Text));
    assert_eq!(
        opened,
        [
            Opening::Focus,
            Opening::Press,
            Opening::FocusAwake,
            Opening::Text
        ]
    );
}

#[test]
fn an_opening_that_does_not_apply_is_not_waited_for() {
    let (found, opened) = run(|opening| opening == Opening::Focus, Some(Opening::Press));

    assert_eq!(found, None);
    assert_eq!(opened, [Opening::Focus]);
}

#[test]
fn an_error_after_a_delivered_opening_is_not_reported_as_undelivered() {
    let failure = || {
        AdapterError::new(ErrorCode::ActionFailed, "read failed")
            .with_disposition(DeliverySemantics::not_delivered())
    };
    let before = first_offered::<()>(|_| Err(failure()), |_| Ok(None)).expect_err("opening fails");
    let after = first_offered::<()>(|opening| Ok(opening == Opening::Focus), |_| Err(failure()))
        .expect_err("the read fails");

    assert_eq!(before.disposition, DeliverySemantics::not_delivered());
    assert_eq!(after.disposition, DeliverySemantics::delivered_unverified());
}

#[test]
fn an_option_the_page_never_offers_is_an_error_that_does_not_repeat_the_request() {
    let error = not_offered("Atlantis", &Offer::default());

    assert_eq!(error.code, ErrorCode::ActionFailed);
    assert_eq!(error.disposition, DeliverySemantics::delivered_unverified());
    assert_eq!(
        error.details,
        Some(serde_json::json!({"kind": "option_not_offered", "requested_chars": 8}))
    );
    assert!(!error.message.contains("Atlantis"));
}
