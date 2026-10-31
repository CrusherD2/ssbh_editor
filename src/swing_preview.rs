//! Experimental visual integration. Constraint/force policy is provisional;
//! recovered numerical primitives do not make this a game-accurate solver.
use glam::{Mat4, Quat, Vec3};
use ssbh_data::skel_data::SkelData;
use ssbh_wgpu::swing::SwingPrc;

#[derive(Default)]
pub struct Preview {
    key: String,
    frame: Option<f32>,
    segments: Vec<Segment>,
    pub status: String,
}
struct Segment {
    bone: usize,
    tip: usize,
    parameter: ssbh_wgpu::swing::Param,
    position: Vec3,
    velocity: Vec3,
}
impl Preview {
    pub fn apply(&mut self, prc: &SwingPrc, skel: &SkelData, frame: f32, worlds: &mut [Mat4]) {
        let key = format!("{prc:?}{:?}", skel.bones);
        let delta = self.frame.map(|f| frame - f).unwrap_or(0.0);
        let reset = self.key != key || self.frame.is_none() || delta < 0.0 || delta > 2.0;
        if reset {
            self.key = key;
            self.segments.clear();
            let mut skipped = 0;
            for chain in &prc.swingbones {
                if chain.params.iter().any(|p| {
                    ![
                        p.airresistance,
                        p.localgravity,
                        p.goalstrength,
                        p.minanglez,
                        p.maxanglez,
                        p.minangley,
                        p.maxangley,
                    ]
                    .iter()
                    .all(|v| v.is_finite())
                }) {
                    skipped += 1;
                    continue;
                }
                let find = |hash| {
                    skel.bones
                        .iter()
                        .position(|b| prc::hash40::Hash40::new(&b.name.to_lowercase()) == hash)
                };
                let (Some(start), Some(end)) =
                    (find(chain.start_bonename), find(chain.end_bonename))
                else {
                    skipped += 1;
                    continue;
                };
                let mut path = vec![end];
                while *path.last().unwrap() != start && path.len() <= skel.bones.len() {
                    let Some(parent) = skel.bones[*path.last().unwrap()].parent_index else {
                        break;
                    };
                    if parent as usize >= skel.bones.len() {
                        break;
                    }
                    path.push(parent as usize);
                }
                if path.last() != Some(&start) {
                    skipped += 1;
                    continue;
                }
                path.reverse();
                // A parameter rotates its named bone toward a child endpoint.
                let children: Vec<_> = skel
                    .bones
                    .iter()
                    .enumerate()
                    .filter(|(_, b)| b.parent_index == Some(end))
                    .map(|(i, _)| i)
                    .collect();
                if children.len() == 1 {
                    path.push(children[0]);
                }
                if path.len() != chain.params.len() + 1 || path.iter().any(|i| *i >= worlds.len()) {
                    skipped += 1;
                    continue;
                }
                for (pair, param) in path.windows(2).zip(&chain.params) {
                    self.segments.push(Segment {
                        bone: pair[0],
                        tip: pair[1],
                        parameter: param.clone(),
                        position: worlds[pair[1]].w_axis.truncate(),
                        velocity: Vec3::ZERO,
                    });
                }
            }
            self.status = format!(
                "{} segments bound; {skipped} chains skipped (missing or ambiguous endpoints).",
                self.segments.len()
            );
        }
        self.frame = Some(frame);
        let step = if reset { 0.0 } else { delta.max(0.0) / 60.0 };
        for segment in &mut self.segments {
            let root = worlds[segment.bone].w_axis.truncate();
            let animated = worlds[segment.tip].w_axis.truncate();
            let rest = animated - root;
            let length = rest.length();
            if length < 0.0001 || !length.is_finite() {
                continue;
            }
            if step > 0.0 {
                let old = segment.position;
                let p = &segment.parameter;
                let d = swing_reference::attenuate_displacement(
                    segment.velocity.to_array(),
                    step,
                    1.0,
                    1.0,
                    p.airresistance,
                    0.0,
                    false,
                );
                // Provisional force units and goal behavior, explicitly exposed as experimental.
                let gravity = if p.localgravity == 0.0 {
                    1.0
                } else {
                    p.localgravity
                };
                let force = Vec3::NEG_Y * (60.0 * gravity)
                    + (animated - segment.position) * p.goalstrength.max(0.0) * 60.0;
                segment.position = Vec3::from_array(swing_reference::integrate_position(
                    segment.position.to_array(),
                    d,
                    force.to_array(),
                    [0.0; 3],
                    step,
                    [1.0; 3],
                    0.0,
                ));
                let direction = (segment.position - root)
                    .try_normalize()
                    .unwrap_or(rest / length);
                // Provisional local angular projection; exact game constraint path is not connected.
                let rotation = worlds[segment.bone].to_scale_rotation_translation().1;
                let local = rotation.inverse() * direction;
                let z = local.y.atan2(local.x).clamp(
                    p.minanglez.min(p.maxanglez).to_radians(),
                    p.minanglez.max(p.maxanglez).to_radians(),
                );
                let y = local.z.atan2(local.x.hypot(local.y)).clamp(
                    p.minangley.min(p.maxangley).to_radians(),
                    p.minangley.max(p.maxangley).to_radians(),
                );
                segment.position = root
                    + rotation * Vec3::new(y.cos() * z.cos(), y.cos() * z.sin(), y.sin()) * length;
                segment.velocity = Vec3::from_array(swing_reference::reconstruct_velocity(
                    segment.position.to_array(),
                    old.to_array(),
                    segment.velocity.to_array(),
                    step,
                    step,
                    false,
                    0.0,
                ));
            }
            let Some(direction) = (segment.position - root).try_normalize() else {
                continue;
            };
            let rotation = Quat::from_rotation_arc(rest / length, direction);
            if !rotation.is_finite() {
                segment.position = animated;
                segment.velocity = Vec3::ZERO;
                continue;
            }
            let correction = Mat4::from_translation(root)
                * Mat4::from_quat(rotation)
                * Mat4::from_translation(-root);
            // Propagate the correction through every descendant, including terminal/helper bones.
            for i in 0..skel.bones.len().min(worlds.len()) {
                let mut ancestor = Some(i);
                for _ in 0..=skel.bones.len() {
                    let Some(a) = ancestor else {
                        break;
                    };
                    if a == segment.bone {
                        worlds[i] = correction * worlds[i];
                        break;
                    }
                    ancestor = skel.bones.get(a).and_then(|b| b.parent_index);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ssbh_data::skel_data::{BillboardType, BoneData};
    use ssbh_wgpu::swing::{Param, RotateOrder, SwingBone};
    #[test]
    fn animated_chain_moves_repaints_stably_and_resets() {
        let bone = |name: &str, parent_index| BoneData {
            name: name.into(),
            parent_index,
            transform: Mat4::IDENTITY.to_cols_array_2d(),
            billboard_type: BillboardType::Disabled,
        };
        let skel = SkelData {
            major_version: 1,
            minor_version: 0,
            bones: vec![
                bone("s_root", None),
                bone("s_tip", Some(0)),
                bone("helper", Some(1)),
            ],
        };
        let prc = SwingPrc {
            swingbones: vec![SwingBone {
                name: prc::hash40::Hash40::new("chain"),
                start_bonename: prc::hash40::Hash40::new("s_root"),
                end_bonename: prc::hash40::Hash40::new("s_root"),
                params: vec![Param {
                    airresistance: 0.1,
                    waterresistance: 0.0,
                    minanglez: -90.0,
                    maxanglez: 90.0,
                    minangley: -90.0,
                    maxangley: 90.0,
                    collisionsizetip: 0.0,
                    collisionsizeroot: 0.0,
                    frictionrate: 0.0,
                    goalstrength: 0.0,
                    unk: 0.0,
                    localgravity: 1.0,
                    fallspeedscale: 1.0,
                    groundhit: 0,
                    windaffect: 0.0,
                    collisions: vec![],
                }],
                isskirt: 0,
                rotateorder: RotateOrder::I32(0),
                curverotatex: 0,
                unk: None,
            }],
            spheres: vec![],
            ovals: vec![],
            ellipsoids: vec![],
            capsules: vec![],
            planes: vec![],
        };
        let animated = [
            Mat4::IDENTITY,
            Mat4::from_translation(Vec3::X),
            Mat4::from_translation(Vec3::X * 2.0),
        ];
        let mut preview = Preview::default();
        let mut worlds = animated;
        preview.apply(&prc, &skel, 0.0, &mut worlds);
        assert_eq!(preview.segments.len(), 1);
        worlds = animated;
        preview.apply(&prc, &skel, 1.0, &mut worlds);
        assert!(
            worlds[1].w_axis.y < 0.0,
            "gravity must produce visible movement"
        );
        assert!(
            worlds[2].w_axis.y < worlds[1].w_axis.y,
            "descendant must follow"
        );
        assert!((worlds[1].w_axis.truncate().length() - 1.0).abs() < 1e-5);
        let first = worlds;
        worlds = animated;
        preview.apply(&prc, &skel, 1.0, &mut worlds);
        assert_eq!(worlds, first, "redraw must not step twice");
        worlds = animated;
        preview.apply(&prc, &skel, 0.0, &mut worlds);
        assert_eq!(worlds, animated, "rewind must reset history");
    }
}
