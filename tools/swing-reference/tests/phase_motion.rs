use swing_reference::{alternate_phase_motion, AlternatePhaseMotion};
#[test]
fn compare_original_phase_motion_branches() {
    let fixture = include_bytes!("phase_motion.bin");
    assert_eq!(fixture.len(), 768 * 64);
    let mut counts = [0; 2];
    for (case, bytes) in fixture.chunks_exact(64).enumerate() {
        let x: [f32; 16] = std::array::from_fn(|i| f32::from_le_bytes(bytes[i*4..i*4+4].try_into().unwrap()));
        let actual = alternate_phase_motion(x[..3].try_into().unwrap(),x[3..6].try_into().unwrap(),x[6],x[7],x[8],x[9]).unwrap();
        let expected_branch = x[10].to_bits();
        match actual {
            AlternatePhaseMotion::Advanced { phase, rate } => {
                assert_eq!(expected_branch,1,"branch {case}"); counts[0]+=1;
                assert_eq!([phase,rate].map(f32::to_bits),[x[11],x[12]].map(f32::to_bits),"advance {case}");
            }
            AlternatePhaseMotion::Stretched { decayed_rate, direction } => {
                assert_eq!(expected_branch,0,"branch {case}"); counts[1]+=1;
                assert_eq!(decayed_rate.to_bits(),x[12].to_bits(),"rate {case}");
                assert_eq!(direction.map(f32::to_bits),[x[13],x[14],x[15]].map(f32::to_bits),"direction {case}");
            }
        }
    }
    assert!(counts.iter().all(|n| *n >= 256));
}
