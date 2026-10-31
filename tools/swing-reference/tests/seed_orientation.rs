use swing_reference::{seed_orientation, QUATERNION_EPSILON};

#[test]
fn compare_original_seed_orientation() {
    let fixture = include_bytes!("seed_orientation.bin");
    assert_eq!(fixture.len(), 512 * 80);
    for (case, bytes) in fixture.chunks_exact(80).enumerate() {
        let x: [f32; 20] = std::array::from_fn(|i| {
            f32::from_le_bytes(bytes[i * 4..i * 4 + 4].try_into().unwrap())
        });
        let axes = std::array::from_fn(|c| std::array::from_fn(|r| x[c * 4 + r]));
        let actual = seed_orientation(axes, QUATERNION_EPSILON).unwrap();
        assert_eq!(actual.map(f32::to_bits),
            [x[16], x[17], x[18], x[19]].map(f32::to_bits), "case {case}");
    }
}
