use swing_reference::alternate_position;

#[test]
fn compare_original_combined_matrix_position() {
    let fixture = include_bytes!("matrix_position.bin");
    assert_eq!(fixture.len(), 512 * 108);
    for (case, bytes) in fixture.chunks_exact(108).enumerate() {
        let x: [f32; 27] = std::array::from_fn(|i| f32::from_le_bytes(bytes[i*4..i*4+4].try_into().unwrap()));
        let matrix = std::array::from_fn(|c| std::array::from_fn(|r| x[c*4+r]));
        let actual = alternate_position(matrix, [x[16],x[17],x[18]], [x[19],x[20],x[21]], x[22]).unwrap();
        assert_eq!(actual.map(f32::to_bits), [x[23],x[24],x[25]].map(f32::to_bits), "case {case}");
        assert_eq!(x[26].to_bits(), 0);
    }
}
