use super::*;

fn offer(names: &[&str]) -> Offer {
    Offer {
        names: names.iter().map(|name| (*name).to_owned()).collect(),
        more: 0,
    }
}

#[test]
fn nothing_is_read_before_the_list_had_time_to_open() {
    let start = Instant::now();
    let mut watch = OfferWatch::start(start);

    let early = watch.refusal("Narnia", start + READ_EVERY / 2, || {
        panic!("the list is still opening")
    });

    assert!(early.is_none());
}

#[test]
fn an_option_is_refused_after_two_equal_readings_and_the_answer_names_the_others() {
    let start = Instant::now();
    let mut watch = OfferWatch::start(start);
    let read = || offer(&["Chile", "Perú"]);

    let first = watch.refusal("Narnia", start + READ_EVERY, read);
    let refusal = watch
        .refusal("Narnia", start + READ_EVERY * 2, read)
        .expect("the same options twice");

    assert!(first.is_none());
    assert_eq!(refusal.code, ErrorCode::ActionFailed);
    assert_eq!(
        refusal.details,
        Some(serde_json::json!({
            "kind": "option_not_offered",
            "requested_chars": 6,
            "option_names": ["Chile", "Perú"],
            "option_count": 2,
        }))
    );
}

#[test]
fn a_list_that_is_still_being_filled_is_read_again() {
    let start = Instant::now();
    let mut watch = OfferWatch::start(start);
    let growing = Offer {
        more: 40,
        ..offer(&["Chile", "Perú"])
    };
    let readings = [
        offer(&["Loading…"]),
        offer(&["Chile"]),
        offer(&["Chile", "Perú"]),
        growing.clone(),
        growing,
    ];
    let answers: Vec<bool> = (1..)
        .zip(readings)
        .map(|(turn, reading)| {
            watch
                .refusal("Narnia", start + READ_EVERY * turn, || reading)
                .is_some()
        })
        .collect();

    assert_eq!(answers, [false, false, false, false, true]);
}

#[test]
fn a_list_without_readable_options_is_never_refused() {
    let start = Instant::now();
    let mut watch = OfferWatch::start(start);

    for turn in 1..5 {
        let answer = watch.refusal("Perú", start + READ_EVERY * turn, Offer::default);
        assert!(answer.is_none());
    }
}

#[test]
fn the_items_behind_the_names_read_are_counted() {
    let long = Offer {
        more: 140,
        ..offer(&["Chile", "Perú"])
    };

    let details = refusal_details("Narnia", &long);

    assert_eq!(details["option_names"].as_array().unwrap().len(), 2);
    assert_eq!(details["option_count"], 142);
}
