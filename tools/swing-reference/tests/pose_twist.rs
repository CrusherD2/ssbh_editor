use swing_reference::pose_twist_angle_inputs;

#[test]
fn compare_original_pose_selection_and_twist_inputs() {
    let fixture = include_bytes!("pose_twist.bin");
    assert_eq!(fixture.len(), 64 * 576);
    for (case, bytes) in fixture.chunks_exact(576).enumerate() {
        let words: [u32; 144] = std::array::from_fn(|i| {
            u32::from_le_bytes(bytes[i * 4..i * 4 + 4].try_into().unwrap())
        });
        let q = std::array::from_fn(|i| f32::from_bits(words[4 + i]));
        let poses: [[[f32; 4]; 4]; 8] = std::array::from_fn(|m| {
            std::array::from_fn(|c| {
                std::array::from_fn(|r| f32::from_bits(words[8 + m * 16 + c * 4 + r]))
            })
        });
        for segment in 0..4 {
            let actual = pose_twist_angle_inputs(q, &poses, words[segment]).unwrap();
            assert_eq!(actual.map(f32::to_bits),
                [words[136 + segment * 2], words[137 + segment * 2]],
                "case {case}, segment {segment}");
        }
    }
}
