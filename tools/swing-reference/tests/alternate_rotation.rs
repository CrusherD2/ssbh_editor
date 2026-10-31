use swing_reference::alternate_rotation;
#[test]
fn compare_original_connected_alternate_rotation() {
    let fixture = include_bytes!("alternate_rotation.bin");
    assert_eq!(fixture.len(),512*56);
    for (case,bytes) in fixture.chunks_exact(56).enumerate() {
        let x: [f32;14] = std::array::from_fn(|i| f32::from_le_bytes(bytes[i*4..i*4+4].try_into().unwrap()));
        let actual = alternate_rotation(x[..4].try_into().unwrap(),x[4..8].try_into().unwrap(),x[8],x[9]).unwrap();
        assert_eq!(actual.map(f32::to_bits),std::array::from_fn(|i| x[10+i].to_bits()),"case {case}");
    }
}
