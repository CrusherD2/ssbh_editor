use swing_reference::twist_angle_inputs;

#[test]
fn compare_original_twist_inputs() {
    let fixture = include_bytes!("twist_inputs.bin");
    assert_eq!(fixture.len(), 256 * 56);
    for (case, bytes) in fixture.chunks_exact(56).enumerate() {
        let x: [f32; 14] = std::array::from_fn(|i| {
            f32::from_le_bytes(bytes[i * 4..i * 4 + 4].try_into().unwrap())
        });
        let actual = twist_angle_inputs(
            [x[0], x[1], x[2], x[3]],
            [[x[4], x[5], x[6], x[7]], [x[8], x[9], x[10], x[11]]],
        );
        assert_eq!(
            actual.map(f32::to_bits),
            [x[12], x[13]].map(f32::to_bits),
            "case {case}"
        );
    }
}
