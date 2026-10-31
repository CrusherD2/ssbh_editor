use swing_reference::chain_pose_indices;

#[test]
fn compare_original_constructor_index_conversion() {
    let fixture = include_bytes!("chain_indices.bin");
    assert_eq!(fixture.len(), 128 * 64);
    for (case, bytes) in fixture.chunks_exact(64).enumerate() {
        let x: [u32; 16] = std::array::from_fn(|i| {
            u32::from_le_bytes(bytes[i * 4..i * 4 + 4].try_into().unwrap())
        });
        assert_eq!(chain_pose_indices(&x[..4], &x[4..12]), x[12..], "case {case}");
    }
}
