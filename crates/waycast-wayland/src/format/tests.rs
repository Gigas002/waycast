use super::*;

#[test]
fn every_format_round_trips_through_wl_shm() {
    for format in format::ALL {
        assert_eq!(from_shm(to_shm(format)), Some(format), "{format:?}");
    }
}

#[test]
fn the_two_odd_wl_shm_codes_map_to_their_fourccs() {
    assert_eq!(
        from_shm(wl_shm::Format::Xrgb8888),
        Some(PixelFormat::Xrgb8888)
    );
    assert_eq!(
        from_shm(wl_shm::Format::Argb8888),
        Some(PixelFormat::Argb8888)
    );
    assert_eq!(from_shm(wl_shm::Format::Nv12), None);
}

#[test]
fn modifiers_are_native_endian_u64s_and_a_short_tail_is_dropped() {
    let mut bytes = Vec::new();
    bytes.extend_from_slice(&0u64.to_ne_bytes());
    bytes.extend_from_slice(&0x0100_0000_0000_0001u64.to_ne_bytes());
    bytes.extend_from_slice(&[1, 2, 3]);
    assert_eq!(modifiers(&bytes), [0, 0x0100_0000_0000_0001]);
}
