use swing_reference::reciprocal_arm;

#[test]
fn compare_original_determinant_reciprocal() {
    let fixture = include_bytes!("reciprocal.bin");
    assert_eq!(fixture.len(), 1024 * 12);
    for (case, bytes) in fixture.chunks_exact(12).enumerate() {
        let words: [u32; 3] = std::array::from_fn(|i| {
            u32::from_le_bytes(bytes[i * 4..i * 4 + 4].try_into().unwrap())
        });
        assert_eq!(reciprocal_arm(f32::from_bits(words[0])).unwrap().to_bits(),
            words[2], "case {case}");
    }
}
