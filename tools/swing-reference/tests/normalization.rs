use swing_reference::normalize_quaternion_arm;

#[test]
fn compare_original_normalization() {
    let fixture = include_bytes!("normalization.bin");
    assert_eq!(fixture.len(), 1024 * 36);
    for (case, bytes) in fixture.chunks_exact(36).enumerate() {
        let x: [f32; 9] = std::array::from_fn(|i| {
            f32::from_le_bytes(bytes[i * 4..i * 4 + 4].try_into().unwrap())
        });
        let actual = normalize_quaternion_arm([x[0], x[1], x[2], x[3]], x[4]).unwrap();
        assert_eq!(
            actual.map(f32::to_bits),
            [x[5], x[6], x[7], x[8]].map(f32::to_bits),
            "case {case}"
        );
    }
}
