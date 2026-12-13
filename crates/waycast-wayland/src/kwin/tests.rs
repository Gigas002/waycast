use super::*;
use zkde_screencast_stream_unstable_v1::Event;

#[test]
fn the_cursor_is_embedded_or_hidden() {
    assert_eq!(pointer(true), Pointer::Embedded);
    assert_eq!(pointer(false), Pointer::Hidden);
}

#[test]
fn a_stream_s_events_are_recorded() {
    let mut events = Events::default();
    events.record(Event::Created { node: 42 });
    events.record(Event::Failed {
        error: "no".to_string(),
    });
    events.record(Event::Closed);
    assert_eq!(
        events,
        Events {
            node: Some(42),
            failed: Some("no".to_string()),
            closed: true
        }
    );
}
