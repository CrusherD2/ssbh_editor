use swing_reference::alternate_rotation_blend;
#[test]
fn compare_original_rotation_blend() {
    let fixture = include_bytes!("rotation_blend.bin");
    assert_eq!(fixture.len(), 1024 * 52);
    for (case, bytes) in fixture.chunks_exact(52).enumerate() {
        let x: [f32; 13] = std::array::from_fn(|i| f32::from_le_bytes(bytes[i*4..i*4+4].try_into().unwrap()));
        let actual = alternate_rotation_blend(x[..4].try_into().unwrap(), x[4..8].try_into().unwrap(), x[8]).unwrap();
        assert_eq!(actual.map(f32::to_bits), std::array::from_fn(|i| x[9+i].to_bits()), "case {case}");
    }
}
