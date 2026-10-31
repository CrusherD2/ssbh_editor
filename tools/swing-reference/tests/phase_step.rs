use swing_reference::advance_alternate_phase;
#[test]
fn compare_original_phase_step() {
    let fixture = include_bytes!("phase_step.bin");
    assert_eq!(fixture.len(), 512 * 20);
    for (case, bytes) in fixture.chunks_exact(20).enumerate() {
        let x: [f32; 5] = std::array::from_fn(|i| f32::from_le_bytes(bytes[i*4..i*4+4].try_into().unwrap()));
        let (phase, rate) = advance_alternate_phase(x[0],x[1],x[2]).unwrap();
        assert_eq!([phase,rate].map(f32::to_bits), [x[3],x[4]].map(f32::to_bits), "case {case}");
    }
}
