use swing_reference::alternate_rotation_weight;
#[test]
fn compare_original_rotation_weight() {
    let fixture = include_bytes!("rotation_weight.bin");
    assert_eq!(fixture.len(), 256 * 8);
    for (case, bytes) in fixture.chunks_exact(8).enumerate() {
        let weight = f32::from_le_bytes(bytes[..4].try_into().unwrap());
        let expected = u32::from_le_bytes(bytes[4..].try_into().unwrap());
        assert_eq!(alternate_rotation_weight(weight).unwrap().to_bits(), expected, "case {case}");
    }
}
