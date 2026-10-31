//! Runs the experimental preview on user-supplied assets without a GPU.
use ssbh_data::prelude::*;
use ssbh_wgpu::{
    animation::{AnimationTransforms, animate_skel_looped},
    swing::SwingPrc,
};
fn main() {
    let args: Vec<_> = std::env::args().collect();
    assert_eq!(
        args.len(),
        4,
        "usage: swing_preview_probe model.nusktb swing.prc animation.nuanmb"
    );
    let skel = SkelData::from_file(&args[1]).expect("skeleton");
    let prc = SwingPrc::from_file(&args[2]).expect("swing PRC");
    let anim = AnimData::from_file(&args[3]).expect("animation");
    let mut preview = ssbh_editor::swing_preview::Preview::default();
    let mut moved = 0;
    for frame in 0..300 {
        let mut sampled = AnimationTransforms::from_skel(&skel);
        animate_skel_looped(
            &mut sampled,
            &skel,
            std::iter::once(&anim),
            None,
            frame as f32,
            true,
        );
        let original = sampled.world_transforms;
        preview.apply(&prc, &skel, frame as f32, &mut sampled.world_transforms);
        assert!(
            sampled.world_transforms.iter().all(|m| m.is_finite()),
            "nonfinite pose at frame {frame}"
        );
        if original != sampled.world_transforms {
            moved += 1;
        }
    }
    println!(
        "{} 300 frames evaluated; {moved} frames changed. Experimental behavior only, not a Smash accuracy comparison.",
        preview.status
    );
    assert!(moved > 0, "no visible simulation effect");
}
