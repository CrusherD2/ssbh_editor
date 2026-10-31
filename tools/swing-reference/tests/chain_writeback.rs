use swing_reference::compose_chain_frames;

#[test]
fn compare_original_four_segment_writeback_loop() {
    // Synthetic numeric outputs of the actual loop, not independently composed
    // single-block outputs. Raw step zero disables velocity reconstruction.
    let fixture = include_bytes!("chain_writeback.bin");
    assert_eq!(fixture.len(), 64 * 100 * 4);
    for (case, bytes) in fixture.chunks_exact(400).enumerate() {
        let x: [f32; 100] = std::array::from_fn(|i| {
            f32::from_le_bytes(bytes[i * 4..i * 4 + 4].try_into().unwrap())
        });
        let seed = std::array::from_fn(|c| std::array::from_fn(|r| x[c * 4 + r]));
        let segments: Vec<_> = (0..4)
            .map(|n| (std::array::from_fn(|i| x[16 + n * 4 + i]), x[32 + n]))
            .collect();
        let actual = compose_chain_frames(seed, &segments);
        for n in 0..4 {
            for c in 0..4 {
                for r in 0..4 {
                    assert_eq!(
                        actual[n][c][r].to_bits(),
                        x[36 + n * 16 + c * 4 + r].to_bits(),
                        "case {case}, segment {n}, column {c}, row {r}"
                    );
                }
            }
        }
    }
}
