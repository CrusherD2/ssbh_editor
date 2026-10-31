use swing_reference::alternate_relative_rotation;
#[test]
fn compare_original_relative_rotation() {
    let fixture = include_bytes!("relative_rotation.bin");
    assert_eq!(fixture.len(),512*48);
    for (case,bytes) in fixture.chunks_exact(48).enumerate() {
        let x: [f32;12] = std::array::from_fn(|i| f32::from_le_bytes(bytes[i*4..i*4+4].try_into().unwrap()));
        let actual = alternate_relative_rotation(x[..4].try_into().unwrap(),x[4..8].try_into().unwrap()).unwrap();
        assert_eq!(actual.map(f32::to_bits),std::array::from_fn(|i| x[8+i].to_bits()),"case {case}");
    }
}
