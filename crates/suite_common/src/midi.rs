//! What the instruments share of MIDI

/// Where the pitch-bend wheel is, -1.0 to 1.0, from nih-plug's 0.0 to 1.0: the 14 bits of MIDI
/// back, so that the wheel's centre (8192 of 16383) is exactly 0 and each end exactly 1
pub fn wheel_position(value: f32) -> f32 {
    const RANGE: f32 = ((1 << 14) - 1) as f32;
    const CENTRE: f32 = (1 << 13) as f32;
    let from_centre = (value * RANGE).round().clamp(0.0, RANGE) - CENTRE;
    if from_centre < 0.0 {
        from_centre / CENTRE
    } else {
        from_centre / (RANGE - CENTRE)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_the_wheel_is_exactly_centred_and_reaches_its_ends() {
        let raw = |value: u16| value as f32 / 16383.0;
        assert_eq!(wheel_position(raw(8192)), 0.0);
        assert_eq!(wheel_position(raw(0)), -1.0);
        assert_eq!(wheel_position(raw(16383)), 1.0);
        assert_eq!(wheel_position(0.5), 0.0);
        assert!((wheel_position(raw(4096)) + 0.5).abs() < 1e-6);
    }
}
