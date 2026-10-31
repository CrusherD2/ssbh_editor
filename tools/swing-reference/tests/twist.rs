use swing_reference::x_twist_quaternion;

#[test]
fn compare_original_x_twist() {
    let fixture = include_bytes!("twist.bin");
    assert_eq!(fixture.len(), 256 * 20);
    for (case, bytes) in fixture.chunks_exact(20).enumerate() {
        let x: [f32; 5] = std::array::from_fn(|i| {
            f32::from_le_bytes(bytes[i * 4..i * 4 + 4].try_into().unwrap())
        });
        assert_eq!(
            x_twist_quaternion(x[0]).unwrap().map(f32::to_bits),
            [x[1], x[2], x[3], x[4]].map(f32::to_bits),
            "case {case}"
        );
    }
}
