use swing_reference::alternate_blend_weight;

#[test]
fn compare_original_alternate_blend_weight() {
    let fixture = include_bytes!("blend_weight.bin");
    assert_eq!(fixture.len(), 512 * 32);
    for (case, bytes) in fixture.chunks_exact(32).enumerate() {
        let x: [f32; 8] = std::array::from_fn(|i| {
            f32::from_le_bytes(bytes[i * 4..i * 4 + 4].try_into().unwrap())
        });
        let actual = alternate_blend_weight(x[0],x[1],x[2],x[3],x[4],x[5],x[6]).unwrap();
        assert_eq!(actual.to_bits(), x[7].to_bits(), "case {case}");
    }
}
