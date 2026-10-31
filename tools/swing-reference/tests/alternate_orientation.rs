use swing_reference::{seed_orientation, QUATERNION_EPSILON};

#[test]
fn compare_original_alternate_pose_orientation() {
    let fixture = include_bytes!("alternate_orientation.bin");
    assert_eq!(fixture.len(), 256 * 96);
    for (case, bytes) in fixture.chunks_exact(96).enumerate() {
        let x: [f32; 24] = std::array::from_fn(|i| {
            f32::from_le_bytes(bytes[i * 4..i * 4 + 4].try_into().unwrap())
        });
        let axes = std::array::from_fn(|c| std::array::from_fn(|r| x[c * 4 + r]));
        assert_eq!(seed_orientation(axes, QUATERNION_EPSILON).unwrap().map(f32::to_bits),
            [x[16], x[17], x[18], x[19]].map(f32::to_bits), "case {case}");
        assert_eq!(x[12..16].iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
            x[20..24].iter().map(|v| v.to_bits()).collect::<Vec<_>>(), "translation {case}");
    }
}
