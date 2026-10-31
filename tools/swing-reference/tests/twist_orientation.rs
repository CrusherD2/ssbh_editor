use swing_reference::compose_stored_quaternion;

#[test]
fn compare_original_preceding_twist_orientation() {
    let fixture = include_bytes!("twist_orientation.bin");
    assert_eq!(fixture.len(), 256 * 48);
    for (case, bytes) in fixture.chunks_exact(48).enumerate() {
        let x: [f32; 12] = std::array::from_fn(|i| {
            f32::from_le_bytes(bytes[i * 4..i * 4 + 4].try_into().unwrap())
        });
        let actual = compose_stored_quaternion(x[4..8].try_into().unwrap(), x[..4].try_into().unwrap());
        assert_eq!(actual.map(f32::to_bits),
            [x[8], x[9], x[10], x[11]].map(f32::to_bits), "case {case}");
    }
}
