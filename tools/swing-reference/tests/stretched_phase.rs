use swing_reference::update_alternate_phase;
#[test]
fn compare_original_stretched_phase() {
    let fixture = include_bytes!("stretched_phase.bin");
    assert_eq!(fixture.len(), 512 * 120);
    for (case, bytes) in fixture.chunks_exact(120).enumerate() {
        let x: [f32; 30] = std::array::from_fn(|i| f32::from_le_bytes(bytes[i*4..i*4+4].try_into().unwrap()));
        let frame = std::array::from_fn(|c| std::array::from_fn(|r| x[c*4+r]));
        let (phase,rate) = update_alternate_phase(frame,x[16..19].try_into().unwrap(),x[19..22].try_into().unwrap(),x[22..25].try_into().unwrap(),0.0,x[25],x[26],x[27]).unwrap();
        assert_eq!([phase,rate].map(f32::to_bits),[x[28],x[29]].map(f32::to_bits),"case {case}");
    }
}

