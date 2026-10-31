use swing_reference::{
    StepHistory, attenuate_displacement, integrate_position, reconstruct_velocity,
};

// Synthetic data, not executable code. Original ARM64 blocks provide expected
// outputs. No constraints/collisions/pose transforms: this is not a chain test.
#[test]
fn replay_unconstrained_integration() {
    let fixture = include_bytes!("integration_trajectory.bin");
    assert_eq!(fixture.len(), 128 * 18 * 4);
    let mut time = StepHistory::default();
    let mut position = [0.2, 1.0, 0.4];
    let mut velocity = [0.5, -0.2, 0.1];
    for (frame, bytes) in fixture.chunks_exact(72).enumerate() {
        let x: [f32; 18] = std::array::from_fn(|i| {
            f32::from_le_bytes(bytes[i * 4..i * 4 + 4].try_into().unwrap())
        });
        let step = time.advance(x[0]);
        assert_eq!(step.to_bits(), x[11].to_bits(), "step frame {frame}");
        let previous = position;
        let displacement = attenuate_displacement(velocity, step, 1.0, 1.0, 0.3, 0.2, false);
        position = integrate_position(
            position,
            displacement,
            [x[1], x[2], x[3]],
            [x[4], x[5], x[6]],
            step,
            [x[7], x[8], x[9]],
            x[10],
        );
        velocity = reconstruct_velocity(position, previous, velocity, x[0], step, false, 0.0);
        assert_eq!(
            position.map(f32::to_bits),
            [x[12], x[13], x[14]].map(f32::to_bits),
            "position frame {frame}"
        );
        assert_eq!(
            velocity.map(f32::to_bits),
            [x[15], x[16], x[17]].map(f32::to_bits),
            "velocity frame {frame}"
        );
    }
}
