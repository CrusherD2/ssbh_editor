use swing_reference::direction_quaternion;

#[test]
fn compare_original_direction_quaternion() {
    let fixture = include_bytes!("direction_quaternion.bin");
    assert_eq!(fixture.len(), 389 * 40);
    for (case, bytes) in fixture.chunks_exact(40).enumerate() {
        let x: [f32; 10] = std::array::from_fn(|i| {
            f32::from_le_bytes(bytes[i * 4..i * 4 + 4].try_into().unwrap())
        });
        let actual = direction_quaternion([x[0], x[1], x[2]], [x[3], x[4], x[5]]);
        assert_eq!(
            actual.map(f32::to_bits),
            [x[6], x[7], x[8], x[9]].map(f32::to_bits),
            "case {case}"
        );
    }
}
