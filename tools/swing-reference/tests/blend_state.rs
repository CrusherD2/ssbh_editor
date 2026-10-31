use swing_reference::AlternateBlendState;

#[test]
fn replay_original_blend_setting_transitions() {
    let mut state = AlternateBlendState {
        initial: 0., held: 0., final_value: 0.25, enter_duration: 0., exit_duration: 0.,
    };
    let fixture = include_bytes!("blend_state.bin");
    assert_eq!(fixture.len(), 128 * 48);
    for (case, bytes) in fixture.chunks_exact(48).enumerate() {
        let x: [f32; 12] = std::array::from_fn(|i| {
            f32::from_le_bytes(bytes[i * 4..i * 4 + 4].try_into().unwrap())
        });
        state.update(x[0],x[1],x[2],x[3]);
        let fields = [state.held,state.final_value,state.enter_duration,state.exit_duration,state.initial];
        assert_eq!(fields.map(f32::to_bits),[x[6],x[7],x[8],x[9],x[10]].map(f32::to_bits), "state {case}");
        assert_eq!(state.weight(x[4],x[5]).unwrap().to_bits(), x[11].to_bits(), "weight {case}");
    }
}
