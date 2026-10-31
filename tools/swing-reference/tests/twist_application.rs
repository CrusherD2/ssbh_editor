use swing_reference::apply_x_twist;

#[test]
fn compare_original_twist_application() {
    let fixture = include_bytes!("twist_application.bin");
    assert_eq!(fixture.len(), 256 * 40);
    for (case, bytes) in fixture.chunks_exact(40).enumerate() {
        let x: [f32; 10] = std::array::from_fn(|i| {
            f32::from_le_bytes(bytes[i * 4..i * 4 + 4].try_into().unwrap())
        });
        let actual = apply_x_twist([x[2], x[3], x[4], x[5]], x[0], x[1] != 0.0).unwrap();
        assert_eq!(
            actual.map(f32::to_bits),
            [x[6], x[7], x[8], x[9]].map(f32::to_bits),
            "case {case}"
        );
    }
}
