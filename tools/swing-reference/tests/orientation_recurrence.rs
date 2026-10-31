use swing_reference::compose_stored_quaternion;

#[test]
fn compare_original_working_orientation_recurrence() {
    let fixture = include_bytes!("orientation_recurrence.bin");
    assert_eq!(fixture.len(), 256 * 84);
    for (case, bytes) in fixture.chunks_exact(84).enumerate() {
        let words: [u32; 21] = std::array::from_fn(|i| {
            u32::from_le_bytes(bytes[i * 4..i * 4 + 4].try_into().unwrap())
        });
        assert_eq!(words[0], (case % 2) as u32);
        let working = std::array::from_fn(|i| f32::from_bits(words[1 + i]));
        let solved = std::array::from_fn(|i| f32::from_bits(words[5 + i]));
        assert_eq!(compose_stored_quaternion(solved, working).map(f32::to_bits),
            words[13..17], "case {case}");
        assert_eq!(words[17..21], [words[9], words[10], words[11], 0], "tip {case}");
    }
}
