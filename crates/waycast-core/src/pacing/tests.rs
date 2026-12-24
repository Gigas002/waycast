use super::*;

fn fps(n: u32) -> NonZeroU32 {
    NonZeroU32::new(n).unwrap()
}

#[test]
fn the_first_frame_is_due_at_the_start() {
    let t0 = Instant::now();
    let mut pacer = Pacer::new(fps(60), t0);
    assert_eq!(pacer.next(), t0);
    assert_eq!(pacer.due(t0), 1);
    assert_eq!(pacer.due(t0), 0, "counted once");
}

#[test]
fn frames_are_due_at_a_constant_rate() {
    let t0 = Instant::now();
    let mut pacer = Pacer::new(fps(4), t0);
    pacer.due(t0);
    assert_eq!(pacer.next(), t0 + Duration::from_millis(250));
    assert_eq!(pacer.due(t0 + Duration::from_millis(249)), 0);
    assert_eq!(pacer.due(t0 + Duration::from_millis(250)), 1);
}

#[test]
fn falling_behind_makes_several_frames_due() {
    let t0 = Instant::now();
    let mut pacer = Pacer::new(fps(10), t0);
    assert_eq!(
        pacer.due(t0 + Duration::from_millis(350)),
        4,
        "0, 100, 200, 300 ms"
    );
    assert_eq!(pacer.next(), t0 + Duration::from_millis(400));
}

#[test]
fn rounding_never_drifts() {
    // 1/60 s is not a whole number of nanoseconds; frame 600 is still exactly 10 s in.
    let t0 = Instant::now();
    let mut pacer = Pacer::new(fps(60), t0);
    assert_eq!(pacer.due(t0 + Duration::from_secs(10)), 601);
    assert_eq!(pacer.due(t0 + Duration::from_secs(10)), 0);
}

#[test]
fn the_limit_lets_one_frame_through_per_interval() {
    let t0 = Instant::now();
    let mut limit = RateLimit::new(fps(10));
    assert_eq!(limit.next(), None);
    assert!(limit.allow(t0));
    assert!(!limit.allow(t0 + Duration::from_millis(99)));
    assert_eq!(limit.next(), Some(t0 + Duration::from_millis(100)));
    assert!(limit.allow(t0 + Duration::from_millis(100)));
}

#[test]
fn a_held_back_frame_does_not_count() {
    let t0 = Instant::now();
    let mut limit = RateLimit::new(fps(10));
    limit.allow(t0);
    limit.allow(t0 + Duration::from_millis(50));
    assert!(limit.allow(t0 + Duration::from_millis(100)));
}

#[test]
fn a_new_rate_counts_from_the_last_frame() {
    let t0 = Instant::now();
    let mut limit = RateLimit::new(fps(10));
    limit.allow(t0);
    limit.set_fps(fps(4));
    assert!(!limit.allow(t0 + Duration::from_millis(249)));
    assert!(limit.allow(t0 + Duration::from_millis(250)));
}
