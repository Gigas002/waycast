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

fn output(x: i32, y: i32, width: u32, height: u32) -> OutputInfo {
    OutputInfo {
        logical_region: LogicalRegion {
            inner: region(x, y, width, height),
        },
        ..OutputInfo::default()
    }
}

fn region(x: i32, y: i32, width: u32, height: u32) -> Region {
    Region {
        position: waycast_core::Position { x, y },
        size: waycast_core::Size { width, height },
    }
}

/// Regression: KWin streamed a region on no output as transparent frames, where other
/// compositors fail; one partly off the outputs is clipped to them.
#[test]
fn regions_are_clipped_to_the_outputs_and_fail_on_none() {
    let outputs = [output(0, 0, 1920, 1080), output(1920, 0, 1280, 720)];
    assert_eq!(
        clip(region(100, 200, 640, 360), &outputs).unwrap(),
        region(100, 200, 640, 360)
    );
    // Across both outputs: one stream, as KWin makes it.
    assert_eq!(
        clip(region(1800, 100, 400, 400), &outputs).unwrap(),
        region(1800, 100, 400, 400)
    );
    assert_eq!(
        clip(region(1800, 1000, 400, 400), &outputs).unwrap(),
        region(1800, 1000, 400, 80)
    );
    let off = clip(region(5000, 5000, 100, 100), &outputs).unwrap_err();
    assert_eq!(off.to_string(), "the region misses every output");
    // In the bounding box, below the smaller output.
    assert!(matches!(
        clip(region(2000, 800, 100, 100), &outputs),
        Err(Error::RegionMisses)
    ));
    assert!(matches!(
        clip(region(0, 0, 10, 10), &[]),
        Err(Error::NoOutput(_))
    ));
}
