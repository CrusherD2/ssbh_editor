use swing_reference::compose_writeback;

#[test]
fn compare_original_matrix_writeback() {
    // 37 little-endian f32 values: quaternion, incoming columns, length, output.
    // Synthetic numeric fixture from original ARM64; no game code embedded.
    let bytes = include_bytes!("writeback.bin");
    assert_eq!(bytes.len(), 128 * 37 * 4);
    for (case, row) in bytes.chunks_exact(37 * 4).enumerate() {
        let x: [f32; 37] =
            std::array::from_fn(|i| f32::from_le_bytes(row[i * 4..i * 4 + 4].try_into().unwrap()));
        let incoming = std::array::from_fn(|c| std::array::from_fn(|r| x[4 + c * 4 + r]));
        let actual = compose_writeback(incoming, [x[0], x[1], x[2], x[3]], x[20]);
        for c in 0..4 {
            for r in 0..4 {
                assert_eq!(
                    actual[c][r].to_bits(),
                    x[21 + c * 4 + r].to_bits(),
                    "case {case} column {c} row {r}"
                );
            }
        }
    }
}
