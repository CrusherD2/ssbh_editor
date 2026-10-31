use swing_reference::alternate_matrix_cofactors;

#[test]
fn compare_original_matrix_cofactors() {
    let fixture = include_bytes!("matrix_cofactors.bin");
    assert_eq!(fixture.len(), 512 * 132);
    for (case, bytes) in fixture.chunks_exact(132).enumerate() {
        let x: [f32; 33] = std::array::from_fn(|i| f32::from_le_bytes(bytes[i*4..i*4+4].try_into().unwrap()));
        let matrix = std::array::from_fn(|c| std::array::from_fn(|r| x[c*4+r]));
        let (cofactors, determinant) = alternate_matrix_cofactors(matrix);
        for c in 0..4 {
            assert_eq!(cofactors[c].map(f32::to_bits), std::array::from_fn(|r| x[16+c*4+r].to_bits()), "case {case}, column {c}");
        }
        assert_eq!(determinant.to_bits(), x[32].to_bits(), "determinant {case}");
    }
}
