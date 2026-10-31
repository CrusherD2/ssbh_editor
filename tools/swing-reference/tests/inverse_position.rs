use swing_reference::alternate_position_from_cofactors;

#[test]
fn compare_original_inverse_position_and_blend() {
    let fixture = include_bytes!("inverse_position.bin");
    assert_eq!(fixture.len(), 512 * 112);
    for (case, bytes) in fixture.chunks_exact(112).enumerate() {
        let x: [f32; 28] = std::array::from_fn(|i| {
            f32::from_le_bytes(bytes[i * 4..i * 4 + 4].try_into().unwrap())
        });
        let cofactors = std::array::from_fn(|c| std::array::from_fn(|r| x[1+c*4+r]));
        let actual = alternate_position_from_cofactors(cofactors, x[0],
            [x[17],x[18],x[19]], [x[20],x[21],x[22]],x[23]).unwrap();
        assert_eq!(actual.map(f32::to_bits), [x[24],x[25],x[26]].map(f32::to_bits), "case {case}");
        assert_eq!(x[27].to_bits(), 0, "padding {case}");
    }
}
