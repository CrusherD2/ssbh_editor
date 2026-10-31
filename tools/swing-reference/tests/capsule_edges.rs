use swing_reference::capsule_contact;

#[test]
fn compare_original_capsule_edge_cases() {
    let fixture = include_bytes!("capsule_edges.bin");
    assert_eq!(fixture.len(), 512 * 88);
    for (case, bytes) in fixture.chunks_exact(88).enumerate() {
        let x: [f32; 22] = std::array::from_fn(|i| {
            f32::from_le_bytes(bytes[i * 4..i * 4 + 4].try_into().unwrap())
        });
        let v = |i| [x[i], x[i+1], x[i+2]];
        let actual = capsule_contact(v(0),v(3),v(6),v(9),x[12],x[13],x[14],[x[15],x[16]]);
        assert_eq!(actual.correction.is_some(), x[17] != 0., "hit {case}");
        assert_eq!(actual.fraction.to_bits(), x[18].to_bits(), "fraction {case}");
        if let Some(correction) = actual.correction {
            assert_eq!(correction.map(f32::to_bits), v(19).map(f32::to_bits), "correction {case}");
        }
    }
}
