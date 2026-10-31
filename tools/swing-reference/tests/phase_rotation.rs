use swing_reference::alternate_phase_rotation;
#[test]
fn compare_original_phase_rotation() {
    let fixture = include_bytes!("phase_rotation.bin");
    assert_eq!(fixture.len(), 512 * 20);
    for (case, bytes) in fixture.chunks_exact(20).enumerate() {
        let x: [f32; 5] = std::array::from_fn(|i| f32::from_le_bytes(bytes[i*4..i*4+4].try_into().unwrap()));
        assert_eq!(alternate_phase_rotation(x[0]).unwrap().map(f32::to_bits), std::array::from_fn(|i| x[i+1].to_bits()), "case {case}");
    }
}
