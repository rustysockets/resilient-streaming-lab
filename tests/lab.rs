use resilient_lab::*;

fn sent(count: u64) -> Vec<Frame> {
    (0..count).map(Frame::new).collect()
}

#[test]
fn clean_channel_is_lossless_and_ordered() {
    let input = sent(32);
    let received = transmit(&input, Impairment::CLEAN, 1);
    let delivery = playout(&input, &received, 8);
    assert_eq!(delivery.frames, input);
    assert!(missing(32, &delivery.frames).is_empty());
}

#[test]
fn drops_are_deterministic_for_a_seed() {
    let input = sent(80);
    let impairment = Impairment {
        drop_percent: 30,
        reorder_percent: 0,
        reorder_depth: 0,
    };
    let first = playout(&input, &transmit(&input, impairment, 42), 8);
    let second = playout(&input, &transmit(&input, impairment, 42), 8);
    assert_eq!(first, second);
    assert!(!missing(80, &first.frames).is_empty());
}

#[test]
fn reordering_within_the_window_is_recovered() {
    let input = sent(64);
    let impairment = Impairment {
        drop_percent: 0,
        reorder_percent: 100,
        reorder_depth: 3,
    };
    let delivery = playout(&input, &transmit(&input, impairment, 9), 8);
    assert_eq!(delivery.frames, input);
    assert!(delivery.stats.received_out_of_order > 0);
}

#[test]
fn reordering_beyond_the_window_is_reported() {
    let input = sent(64);
    let impairment = Impairment {
        drop_percent: 0,
        reorder_percent: 100,
        reorder_depth: 3,
    };
    let delivery = playout(&input, &transmit(&input, impairment, 9), 0);
    assert!(delivery.stats.late_dropped > 0);
    assert!(delivery.frames.len() < input.len());
}

#[test]
fn duplicate_events_are_suppressed() {
    let mut log = EventLog::default();
    log.publish(Event::new("evt-1", 1, "observation"))
        .expect("first publication");
    assert_eq!(
        log.publish(Event::new("evt-1", 2, "observation")),
        Err(PublishError::DuplicateId)
    );
    assert_eq!(log.len(), 1);
}

#[test]
fn out_of_order_events_are_rejected() {
    let mut log = EventLog::default();
    log.publish(Event::new("evt-1", 2, "observation"))
        .expect("first publication");
    assert_eq!(
        log.publish(Event::new("evt-2", 1, "observation")),
        Err(PublishError::OutOfOrder { expected_after: 2 })
    );
    assert_eq!(log.len(), 1);
}

#[test]
fn replay_preserves_published_order() {
    let mut log = EventLog::default();
    for sequence in 0..4u64 {
        log.publish(Event::new(
            format!("evt-{sequence}"),
            sequence,
            "observation",
        ))
        .expect("ordered unique event");
    }
    let ids: Vec<&str> = log.replay().iter().map(|event| event.id.as_str()).collect();
    assert_eq!(ids, ["evt-0", "evt-1", "evt-2", "evt-3"]);
}
