//! Experimental recovered numerical primitives, not a complete swing solver.
//! See docs/swing-simulation-research.md for provenance and validation limits.
//! Operation order is intentional. Use mul_add only where explicitly recovered
//! from fused instructions; do not reassociate other operations.

pub type Vec3 = [f32; 3];

/// SDK FloatQuaternionEpsilon loaded by the update into its normalization mask.
pub const QUATERNION_EPSILON: f32 = f32::from_bits(0x3727c5ac);

/// Persistent alternate blend fields. Initial values must come from recovered
/// initialization; this type deliberately supplies no guessed Default.
pub struct AlternateBlendState {
    pub initial: f32,
    pub held: f32,
    pub final_value: f32,
    pub enter_duration: f32,
    pub exit_duration: f32,
}

impl AlternateBlendState {
    /// The game starts a new curve from the previous configured final value,
    /// not from a newly sampled weight of the previous curve.
    pub fn update(&mut self, held: f32, final_value: f32, enter: f32, exit: f32) {
        self.initial = self.final_value;
        self.held = held;
        self.final_value = final_value;
        self.enter_duration = enter;
        self.exit_duration = exit;
    }

    pub fn weight(&self, current: f32, total: f32) -> Option<f32> {
        alternate_blend_weight(current, total, self.initial, self.held,
            self.final_value, self.enter_duration, self.exit_duration)
    }
}

/// Recovered alternate-path entry/hold/exit weight arithmetic. Names describe
/// the curve, not verified animation units or the upstream parameter source.
/// Finite inputs only; final weights are not restricted to 0..1.
pub fn alternate_blend_weight(
    current: f32, total: f32, initial: f32, held: f32, final_value: f32,
    enter_duration: f32, exit_duration: f32,
) -> Option<f32> {
    if ![current,total,initial,held,final_value,enter_duration,exit_duration]
        .iter().all(|x| x.is_finite()) {
        return None;
    }
    if enter_duration > current {
        let fraction = clamp_fraction(current / (enter_duration + 0.0));
        Some(initial - fraction * (initial - held))
    } else {
        let exit_start = total - exit_duration;
        if exit_start > 0.0 && exit_start < current {
            let fraction = clamp_fraction((current - exit_start) / exit_duration);
            Some(held - fraction * (held - final_value))
        } else {
            Some(held)
        }
    }
}

/// Alternate position conversion from already-constructed inverse cofactors.
/// Cofactor generation, determinant assembly and the blend weight's source are
/// separate. A zero determinant masks all inverse columns to zero in the game.
pub fn alternate_position_from_cofactors(
    cofactors: [[f32; 4]; 4],
    determinant: f32,
    position: Vec3,
    target: Vec3,
    weight: f32,
) -> Option<Vec3> {
    if !cofactors.iter().flatten().chain(position.iter()).chain(target.iter())
        .all(|v| v.is_finite()) || !weight.is_finite() {
        return None;
    }
    let inverse = if determinant == 0.0 {
        [[0.0; 4]; 4]
    } else {
        let reciprocal = reciprocal_arm(determinant)?;
        cofactors.map(|column| column.map(|v| v * reciprocal))
    };
    let transformed: Vec3 = std::array::from_fn(|i| {
        let xy = position[0] * inverse[0][i] + position[1] * inverse[1][i];
        let xyz = position[2] * inverse[2][i] + xy;
        inverse[3][i] + xyz
    });
    let remaining = 1.0 - weight;
    Some(std::array::from_fn(|i| target[i] * weight + remaining * transformed[i]))
}

/// Initial working orientation from three seed matrix columns (axis w must be 0).
/// Reproduces independent axis normalization and the game's candidate tie order.
/// Finite, nonzero normal-length axes only; seed selection itself is not included.
pub fn seed_orientation(axes: [[f32; 4]; 3], minimum_squared: f32) -> Option<[f32; 4]> {
    let mut normalized = axes;
    for axis in &mut normalized {
        if axis[3] != 0.0 || !axis.iter().all(|v| v.is_finite()) {
            return None;
        }
        let squares = axis.map(|v| v * v);
        let norm = (squares[2] + squares[0]) + (squares[3] + squares[1]);
        if !norm.is_normal() || norm <= 0.0 {
            return None;
        }
        let inverse = 1.0 / norm.sqrt();
        *axis = axis.map(|v| v * inverse);
    }
    let [a, b, c] = normalized;
    let diagonal = std::array::from_fn::<_, 4, _>(|i| {
        let sx: f32 = if i == 0 || i == 3 { 1.0 } else { -1.0 };
        let sy: f32 = if i == 1 || i == 3 { 1.0 } else { -1.0 };
        let sz: f32 = if i == 2 || i == 3 { 1.0 } else { -1.0 };
        let value = sx * a[0];
        let value = sy.mul_add(b[1], value);
        sz.mul_add(c[2], value) + 1.0
    });
    let sum = [a[1] + b[0], c[0] + a[2], b[2] + c[1]];
    let difference = [a[1] - b[0], c[0] - a[2], b[2] - c[1]];
    let candidates = [
        [diagonal[0], sum[0], sum[1], difference[2]],
        [sum[0], diagonal[1], sum[2], difference[1]],
        [sum[1], sum[2], diagonal[2], difference[0]],
        [difference[2], difference[1], difference[0], diagonal[3]],
    ];
    let mut selected = 0;
    for i in 1..4 {
        if diagonal[i] >= diagonal[selected] {
            selected = i;
        }
    }
    // The first normalization masks only a zero squared norm. The accepted
    // domain's selected candidate has a normal, positive norm.
    let first = normalize_quaternion_arm(candidates[selected], f32::MIN_POSITIVE)?;
    normalize_quaternion_arm(first, minimum_squared)
}

/// Constructor index conversion after its hierarchy walk has collected bones.
/// The input is in traversal order (end toward ancestors). Reversal precedes
/// mapping, and missing IDs produce the game's u32::MAX sentinel.
/// This does not perform the hierarchy walk or resolve names from an editor file.
pub fn chain_pose_indices(collected_bone_ids: &[u32], mapping: &[u32]) -> Vec<u32> {
    collected_bone_ids.iter().rev().map(|&id| {
        mapping.get(id as usize).copied().unwrap_or(u32::MAX)
    }).collect()
}

/// Select the chain's pose matrix directly and use its Y/Z columns for twist.
/// Indices must already be the runtime chain index list; do not apply the
/// separate parent mapping here. Matrices are stored as four columns.
/// Returns None for an invalid index instead of reproducing an invalid read.
/// Orientation construction and pose-buffer update timing remain the caller's job.
pub fn pose_twist_angle_inputs(
    orientation: [f32; 4],
    poses: &[[[f32; 4]; 4]],
    runtime_pose_index: u32,
) -> Option<[f32; 2]> {
    let pose = poses.get(runtime_pose_index as usize)?;
    Some(twist_angle_inputs(orientation, [pose[1], pose[2]]))
}

/// Recovered inputs to the twist atan2 call, in (y, x) argument order.
/// The caller must identify the correct orientation and two source vectors;
/// this function does not infer their meaning from an editor skeleton.
pub fn twist_angle_inputs(orientation: [f32; 4], vectors: [[f32; 4]; 2]) -> [f32; 2] {
    let [x, y, z, w] = orientation;
    let twice = |v: f32| v + v;
    let a = twice((-x) * (-z)) - twice((-y) * w);
    let b = twice((-y) * (-z)) + twice((-x) * w);
    let c = 1.0 - (twice((-x) * (-x)) + twice((-y) * (-y)));
    vectors.map(|v| {
        let value = a * v[0];
        let value = b.mul_add(v[1], value);
        let value = c.mul_add(v[2], value);
        0.0_f32.mul_add(v[3], value)
    })
}

/// Apply the recovered final X twist unless segment byte +0x169 bit 4 bypasses
/// it. This block does not renormalize afterward. Angle extraction is separate.
pub fn apply_x_twist(stored: [f32; 4], angle: f32, bypass: bool) -> Option<[f32; 4]> {
    if bypass {
        return Some(stored);
    }
    Some(compose_stored_quaternion(
        x_twist_quaternion(angle)?,
        stored,
    ))
}

/// Mode-zero X-only call used by the later twist stage. The accepted interval
/// matches a finite atan2 result; other Euler modes and angle ranges are unported.
pub fn x_twist_quaternion(angle: f32) -> Option<[f32; 4]> {
    if !angle.is_finite() || angle.abs() > std::f32::consts::PI {
        return None;
    }
    let half = angle * 0.5;
    let squared = half * half;
    let polynomial = |bits: [u32; 5]| {
        let c = bits.map(f32::from_bits);
        let p = (-squared).mul_add(c[0], c[1]);
        let p = squared.mul_add(p, -c[2]);
        let p = squared.mul_add(p, c[3]);
        let p = squared.mul_add(p, -c[4]);
        squared.mul_add(p, 1.0)
    };
    let sin = polynomial([852781669, 909712178, 961548221, 1007192214, 1042983595]) * half;
    let cos = polynomial([881637743, 936364495, 985008733, 1026206376, 1056964608]);
    Some([sin + 0.0, 0.0, 0.0, cos])
}

mod rsqrt_table;
mod reciprocal_table;

/// Determinant reciprocal arithmetic used by the alternate matrix inverse.
/// Supported exponent fields are 2..=252, with either sign. Zero, subnormal,
/// nonfinite and extreme exponents remain outside the verified domain.
pub fn reciprocal_arm(value: f32) -> Option<f32> {
    let bits = value.to_bits();
    let exponent = ((bits >> 23) & 255) as i32;
    if !(2..=252).contains(&exponent) {
        return None;
    }
    let index = ((bits & 0x7fffff) >> 15) as usize;
    let sample = reciprocal_table::RECIPROCAL_ESTIMATE[index];
    let scaled = (sample as i64 - (((exponent - 127) as i64) << 23)) as u32;
    let mut estimate = f32::from_bits(scaled | (bits & 0x80000000));
    for _ in 0..2 {
        let correction = (-estimate).mul_add(value, 2.0);
        estimate *= correction;
    }
    Some(estimate)
}

/// ARM64 FRSQRTE estimate for positive normal float32 inputs, default FPCR.
fn reciprocal_sqrt_estimate(value: f32) -> f32 {
    let bits = value.to_bits();
    let exponent = ((bits >> 23) & 255) as i32 - 127;
    let odd = exponent.rem_euclid(2) != 0;
    let representative = if odd { -1 } else { 0 };
    let scale = -(exponent - representative) / 2;
    let index = (if odd { 0 } else { 256 }) + ((bits & 0x7fffff) >> 15) as usize;
    let estimate = rsqrt_table::RSQRT_ESTIMATE[index];
    f32::from_bits((estimate as i64 + ((scale as i64) << 23)) as u32)
}

/// Recovered normalization block. None marks unimplemented input classes rather
/// than silently using different math. Caller supplies its actual mask threshold.
pub fn normalize_quaternion_arm(q: [f32; 4], minimum_squared: f32) -> Option<[f32; 4]> {
    if !q.iter().all(|v| v.is_finite()) || !minimum_squared.is_finite() || minimum_squared <= 0.0 {
        return None;
    }
    let squares = q.map(|v| v * v);
    let norm = (squares[2] + squares[0]) + (squares[3] + squares[1]);
    if norm < minimum_squared {
        return Some([0.0; 4]);
    }
    if !norm.is_normal() || norm <= 0.0 {
        return None;
    }
    let mut estimate = reciprocal_sqrt_estimate(norm);
    for _ in 0..2 {
        let product = estimate * norm;
        // FRSQRTS has a single rounded (3-a*b)/2 result. The f32 product is
        // exactly representable in f64 for these finite refinement inputs.
        let correction = ((3.0_f64 - (estimate as f64) * (product as f64)) * 0.5) as f32;
        estimate *= correction;
    }
    Some(q.map(|v| v * estimate))
}

/// Composition at 0x03696228: stored * constructed, before normalization.
/// xyzw inputs. Arithmetic order follows this block's FMUL/FMLA/FMLS sequence.
pub fn compose_stored_quaternion(constructed: [f32; 4], stored: [f32; 4]) -> [f32; 4] {
    let [ax, ay, az, aw] = constructed;
    let [bx, by, bz, bw] = stored;
    let base = [ax * bw, ay * bw, az * bw, aw * bw];
    let first = [bx * aw, by * aw, bz * aw, bx * ax];
    let second = [by * az, bz * ax, bx * ay, by * ay];
    let last_a = [bz, bx, by, bz];
    let last_b = [ay, az, ax, az];
    std::array::from_fn(|i| {
        let sign: f32 = if i == 3 { -1.0 } else { 1.0 };
        let value = sign.mul_add(first[i], base[i]);
        let value = sign.mul_add(second[i], value);
        (-last_a[i]).mul_add(last_b[i], value)
    })
}

/// Recovered helper at 0x004b06e0 for finite, normalized xyz directions.
/// Its antiparallel fallback is deliberately not normalized here; callers may
/// normalize the returned quaternion later. This is not the full bone solver.
pub fn direction_quaternion(start: Vec3, end: Vec3) -> [f32; 4] {
    let d = dot(start, end);
    let sum = d + 1.0;
    let twice = sum + sum;
    let cross = |a: Vec3, b: Vec3| -> Vec3 {
        [
            (-a[2]).mul_add(b[1], a[1] * b[2]),
            (-a[0]).mul_add(b[2], a[2] * b[0]),
            (-a[1]).mul_add(b[0], a[0] * b[1]),
        ]
    };
    if twice > 0.000001 {
        if (d - 1.0).abs() < 0.000001 {
            return [0.0, 0.0, 0.0, 1.0];
        }
        let divisor = twice.sqrt();
        let axis = cross(start, end).map(|v| v / divisor);
        [axis[0], axis[1], axis[2], divisor * 0.5]
    } else if start == [0.0, 1.0, 0.0] || start == [0.0, -1.0, 0.0] {
        [1.0, 0.0, 0.0, 0.0]
    } else {
        let axis = cross(start, [0.0, 1.0, 0.0]);
        // Original SDK polynomial at its fixed half-turn argument. This is not
        // host cos(pi/2), which differs from the recovered float32 value.
        [axis[0], axis[1], axis[2], -6.229854676575997e-8_f32]
    }
}

/// Compose segment frames using the recovered writeback recurrence.
/// The caller still owns seed selection, joint mapping, write gates, and the
/// optional terminal frame. This does not simulate positions or constraints.
pub fn compose_chain_frames(
    seed: [[f32; 4]; 4],
    segments: &[([f32; 4], f32)],
) -> Vec<[[f32; 4]; 4]> {
    let mut incoming = seed;
    let mut previous_length = 0.0;
    segments
        .iter()
        .map(|&(quaternion, length)| {
            incoming = compose_writeback(incoming, quaternion, previous_length);
            previous_length = length;
            incoming
        })
        .collect()
}

/// One recovered writeback block. Columns are supplied in the block's incoming
/// matrix convention; identification of that matrix in the hierarchy is pending.
/// Quaternion is xyzw and is not normalized here. Fused operations are intentional.
pub fn compose_writeback(incoming: [[f32; 4]; 4], q: [f32; 4], length: f32) -> [[f32; 4]; 4] {
    let [x, y, z, w] = q;
    let twice = |v: f32| v + v;
    let (xx, yy, zz) = (twice(x * x), twice(y * y), twice(z * z));
    let (xy, xz, yz) = (twice(x * y), twice(x * z), twice(y * z));
    let (xw, yw, zw) = (twice(x * w), twice(y * w), twice(z * w));
    let rotation = [
        [1.0 - (yy + zz), xy + zw, xz - yw],
        [xy - zw, 1.0 - (xx + zz), yz + xw],
        [xz + yw, yz - xw, 1.0 - (xx + yy)],
    ];
    std::array::from_fn(|column| {
        std::array::from_fn(|row| {
            if column == 3 {
                let a = incoming[0][row] * length;
                let b = 0.0_f32.mul_add(incoming[1][row], a);
                let c = 0.0_f32.mul_add(incoming[2][row], b);
                1.0_f32.mul_add(incoming[3][row], c)
            } else {
                let a = incoming[0][row] * rotation[column][0];
                let b = incoming[1][row].mul_add(rotation[column][1], a);
                let c = incoming[2][row].mul_add(rotation[column][2], b);
                incoming[3][row].mul_add(0.0, c)
            }
        })
    })
}

/// The final integration block, after displacement attenuation.
/// Force construction and the caller's scale conventions remain separate.
pub fn integrate_position(
    position: Vec3,
    mut displacement: Vec3,
    acceleration: Vec3,
    external_velocity: Vec3,
    step: f32,
    acceleration_scale: Vec3,
    downward_limit: f32,
) -> Vec3 {
    if displacement[1] < downward_limit && downward_limit < 0.0 {
        displacement[1] = downward_limit;
    }
    std::array::from_fn(|i| {
        let force = ((acceleration[i] * step) * step) * acceleration_scale[i];
        let motion = external_velocity[i] * step + (displacement[i] + force);
        position[i] + motion
    })
}

/// Reconstruct velocity after position corrections. Nonpositive raw step
/// preserves the existing velocity. Contact friction is intentionally unclamped.
pub fn reconstruct_velocity(
    current: Vec3,
    previous: Vec3,
    existing: Vec3,
    raw_step: f32,
    effective_step: f32,
    contacting: bool,
    friction: f32,
) -> Vec3 {
    if raw_step <= 0.0 {
        return existing;
    }
    let velocity = std::array::from_fn(|i| (current[i] - previous[i]) / effective_step);
    if contacting {
        let factor = 1.0 - effective_step * friction;
        velocity.map(|v| v * factor)
    } else {
        velocity
    }
}

fn dot(a: Vec3, b: Vec3) -> f32 {
    (a[2] * b[2] + a[0] * b[0]) + a[1] * b[1]
}

/// Only finite inputs are covered by the current differential tests.
fn clamp_fraction(x: f32) -> f32 {
    // ARM FMIN propagates NaN; Rust min instead returns the numeric operand.
    // The tested finite-input degeneracies generate ARM's default quiet NaN.
    if x.is_nan() {
        f32::from_bits(0x7fc00000)
    } else {
        x.min(1.0).max(0.0)
    }
}

#[derive(Clone, Debug)]
pub struct StepHistory {
    pub samples: [f32; 8],
    pub index: usize,
}

impl Default for StepHistory {
    fn default() -> Self {
        Self {
            samples: [f32::from_bits(0x3c888889); 8],
            index: 0,
        }
    }
}

impl StepHistory {
    pub fn advance(&mut self, input: f32) -> f32 {
        if input <= 0.0 {
            return 0.0;
        }
        self.samples[self.index] = input;
        let mut sum = 0.0_f32;
        for value in self.samples {
            sum += value;
        }
        self.index = (self.index + 1) & 7;
        sum * 0.125
    }
}

/// Caller must supply the game's positive step, normalization and multiplier.
/// Their full source/units have not yet been recovered.
pub fn attenuate_displacement(
    velocity: Vec3,
    step: f32,
    normalization: f32,
    multiplier: f32,
    air: f32,
    water: f32,
    bypass: bool,
) -> Vec3 {
    let mut d = velocity.map(|v| v * step);
    if !bypass {
        let speed = dot(d, d).sqrt() / normalization;
        let loss = (((air * (speed * speed)) * 0.1) / step) * multiplier;
        let air_factor = 1.0 - loss.min(1.0);
        let water_factor = 1.0 - ((water * multiplier) * step);
        d = d.map(|v| water_factor * (v * air_factor));
    }
    d
}

#[derive(Clone, Copy, Debug)]
pub struct Contact {
    pub fraction: f32,
    pub correction: Option<Vec3>,
}

pub fn sphere_contact(
    start: Vec3,
    end: Vec3,
    center: Vec3,
    root_radius: f32,
    tip_radius: f32,
    scale: f32,
    sphere_radius: f32,
) -> Contact {
    let d = std::array::from_fn(|i| end[i] - start[i]);
    let length_squared = dot(d, d);
    let fraction = if length_squared >= 0.001 {
        clamp_fraction(dot(d, std::array::from_fn(|i| center[i] - start[i])) / length_squared)
    } else {
        0.0
    };
    let delta = std::array::from_fn(|i| (start[i] + d[i] * fraction) - center[i]);
    let distance_squared = dot(delta, delta);
    let radius = (sphere_radius + ((root_radius * scale) * (1.0 - fraction)))
        + ((tip_radius * scale) * fraction);
    let correction = if distance_squared >= 0.000001 && distance_squared < radius * radius {
        let distance = distance_squared.sqrt();
        Some(delta.map(|v| (v * (radius - distance)) / distance))
    } else {
        None
    };
    Contact {
        fraction,
        correction,
    }
}

/// Normal preparation belongs to the caller; this branch does not normalize it.
pub fn plane_contact(tip: Vec3, point: Vec3, normal: Vec3, radius: f32, scale: f32) -> Contact {
    let plane = dot(normal, point);
    let distance = dot(normal, tip) - radius * scale;
    Contact {
        fraction: 1.0,
        correction: (distance < plane).then(|| normal.map(|v| v * (plane - distance))),
    }
}

/// Finite segments, including tested parallel and zero-length cases.
/// Degenerate calculations can return a NaN fraction with no correction.
/// The game's type-one branch adds this correction to an existing output buffer.
pub fn capsule_contact(
    start: Vec3,
    end: Vec3,
    collider_start: Vec3,
    collider_end: Vec3,
    root_radius: f32,
    tip_radius: f32,
    scale: f32,
    radii: [f32; 2],
) -> Contact {
    let d = std::array::from_fn(|i| end[i] - start[i]);
    let e = std::array::from_fn(|i| collider_end[i] - collider_start[i]);
    let q = std::array::from_fn(|i| collider_start[i] - start[i]);
    let (aa, bb, ab, aq, eq) = (dot(d, d), dot(e, e), dot(d, e), dot(d, q), dot(e, q));
    let s = clamp_fraction((aq * ab - aa * eq) / (bb * aa - ab * ab));
    let fraction = clamp_fraction((aq + s * ab) / aa);
    let delta =
        std::array::from_fn(|i| (start[i] + d[i] * fraction) - (collider_start[i] + e[i] * s));
    let distance_squared = dot(delta, delta);
    let radius = ((radii[1] - radii[0]) * s)
        + (radii[0]
            + (root_radius * scale + (tip_radius * scale - root_radius * scale) * fraction));
    let correction = if distance_squared >= 0.000001 && distance_squared < radius * radius {
        let distance = distance_squared.sqrt();
        Some(delta.map(|v| (v * (radius - distance)) / distance))
    } else {
        None
    };
    Contact {
        fraction,
        correction,
    }
}

/// Research-only C interface for local executable differential testing.
/// Input/output are arrays of at least 24/8 f32 values, nonoverlapping and valid.
/// Operations: 0 sphere, 1 capsule, 2 plane, 3 resistance. Not a stable API.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn swing_reference_case(operation: u32, input: *const f32, output: *mut f32) {
    let x = unsafe { std::slice::from_raw_parts(input, 24) };
    let out = unsafe { std::slice::from_raw_parts_mut(output, 8) };
    let v = |n| [x[n], x[n + 1], x[n + 2]];
    if operation == 3 {
        out[..3].copy_from_slice(&attenuate_displacement(
            v(0),
            x[12],
            x[13],
            x[14],
            x[15],
            x[16],
            x[17] != 0.0,
        ));
        return;
    }
    let contact = match operation {
        0 => sphere_contact(v(0), v(3), v(6), x[12], x[13], x[14], x[15]),
        1 => capsule_contact(v(0), v(3), v(6), v(9), x[12], x[13], x[14], [x[15], x[16]]),
        2 => plane_contact(v(3), v(6), v(9), x[13], x[14]),
        _ => return,
    };
    out[0] = if contact.correction.is_some() {
        1.0
    } else {
        0.0
    };
    out[1] = contact.fraction;
    if let Some(correction) = contact.correction {
        for i in 0..3 {
            out[i + 2] = correction[i] + if operation == 1 { x[18 + i] } else { 0.0 };
        }
    } else {
        out[2..5].copy_from_slice(&x[18..21]);
    }
}


/// Cofactor columns and determinant from the alternate path's cached seed matrix.
/// Preserves the original multiply/subtract versus fused operation boundaries.
/// Finite inputs only; extreme inputs that overflow are not covered.
pub fn alternate_matrix_cofactors(matrix: [[f32; 4]; 4]) -> ([[f32; 4]; 4], f32) {
    let m: [f32; 16] = std::array::from_fn(|i| matrix[i / 4][i % 4]);
    let lane = |indices: [usize; 4]| indices.map(|i| m[i]);
    let a = lane([8, 8, 4, 4]);
    let b = lane([12, 12, 12, 8]);
    let c = lane([9, 9, 5, 5]);
    let d = lane([13, 13, 13, 9]);
    let e = lane([10, 10, 6, 6]);
    let f = lane([14, 14, 14, 10]);
    let g = lane([11, 11, 7, 7]);
    let h = lane([15, 15, 15, 11]);
    let j = lane([7, 3, 3, 3]);
    let k = lane([6, 2, 2, 2]);
    let l = lane([5, 1, 1, 1]);
    let n = lane([4, 0, 0, 0]);
    let mut out = [[0.0; 4]; 4];
    for i in 0..4 {
        let p = e[i] * h[i] - f[i] * g[i];
        let q = k[i] * h[i] - j[i] * f[i];
        let r = k[i] * g[i] - j[i] * e[i];
        let s = a[i] * d[i] - b[i] * c[i];
        let t = n[i] * d[i] - b[i] * l[i];
        let u = n[i] * c[i] - l[i] * a[i];
        let sign = if i % 2 == 0 { 1.0 } else { -1.0 };
        out[0][i] = r.mul_add(d[i], (-c[i]).mul_add(q, l[i] * p)) * sign;
        out[1][i] = r.mul_add(b[i], (-a[i]).mul_add(q, n[i] * p)) * -sign;
        out[2][i] = u.mul_add(h[i], (-g[i]).mul_add(t, j[i] * s)) * sign;
        out[3][i] = u.mul_add(f[i], (-e[i]).mul_add(t, k[i] * s)) * -sign;
    }
    let products: [f32; 4] = std::array::from_fn(|i| matrix[i][0] * out[0][i]);
    let determinant = (products[2] + products[0]) + (products[3] + products[1]);
    (out, determinant)
}

/// Convert a position through the seed inverse, then apply the alternate blend.
/// Shares the finite, normal reciprocal domain of `alternate_position_from_cofactors`.
pub fn alternate_position(
    seed: [[f32; 4]; 4],
    position: Vec3,
    target: Vec3,
    weight: f32,
) -> Option<Vec3> {
    let (cofactors, determinant) = alternate_matrix_cofactors(seed);
    alternate_position_from_cofactors(cofactors, determinant, position, target, weight)
}

/// Original alternate rotation interpolation helper (0x26b2010).
/// Finite quaternions with absolute dot <= 1 and weights in -0.5..=1.5.
/// No output normalization. Near-aligned inputs use a linear blend.
pub fn alternate_rotation_blend(a: [f32; 4], b: [f32; 4], weight: f32) -> Option<[f32; 4]> {
    if !a.iter().chain(b.iter()).all(|x| x.is_finite()) || !(-0.5..=1.5).contains(&weight) {
        return None;
    }
    let p: [f32; 4] = std::array::from_fn(|i| a[i] * b[i]);
    let dot = (p[2] + p[0]) + (p[3] + p[1]);
    let d = dot.abs();
    if d > 1.0 || !d.is_finite() { return None; }
    let sign = if dot >= 0.0 { 1.0 } else { -1.0 };
    let half_pi = f32::from_bits(1070141403);
    let pi = f32::from_bits(1078530011);
    let two_pi = f32::from_bits(1086918619);
    let inv_two_pi = f32::from_bits(1042479491);
    let root = (1.0 - d * d).sqrt();
    let high = d > f32::from_bits(0x3f3504f3);
    let ratio = if high { root / d } else { d / root };
    let c = [992648928,1014469729,1026080821,1033323066,1037624769,1041323558,1045215032,1051372118].map(f32::from_bits);
    let square = ratio * ratio;
    let mut poly = c[0] * square - c[1];
    poly = c[2] + square * poly;
    poly = square * poly - c[3];
    poly = c[4] + square * poly;
    poly = square * poly - c[5];
    poly = c[6] + square * poly;
    poly = square * poly - c[7];
    let atan = ratio * (square * poly + 1.0);
    let angle = if high { atan } else { half_pi - atan };
    let coeff = [852781669,909712178,961548221,1007192214,1042983595].map(f32::from_bits);
    let reduce = |x: f32, fused: bool| {
        let scaled = x * inv_two_pi;
        let turns = (scaled + if scaled >= 0.0 { 0.5 } else { -0.5 }).trunc();
        let mut y = if fused { (-turns).mul_add(two_pi, x) } else { x - two_pi * turns };
        if y > half_pi { y = pi - y; }
        if y < -half_pi { y = -pi - y; }
        y
    };
    let y = reduce(angle, false);
    let yy = y * y;
    let mut s = coeff[1] - coeff[0] * yy;
    s = yy * s - coeff[2];
    s = coeff[3] + yy * s;
    s = yy * s - coeff[4];
    let denominator = y * (yy * s + 1.0);
    let sine = |x| {
        let y = reduce(x, true);
        let yy = y * y;
        let mut s = (-yy).mul_add(coeff[0], coeff[1]);
        s = yy.mul_add(s, -coeff[2]);
        s = yy.mul_add(s, coeff[3]);
        s = yy.mul_add(s, -coeff[4]);
        y * yy.mul_add(s, 1.0)
    };
    let remaining = 1.0 - weight;
    let (first, second) = if d > 1.0 - QUATERNION_EPSILON {
        (remaining, sign * weight)
    } else {
        let reciprocal = 1.0 / denominator;
        (reciprocal * sine(remaining * angle), reciprocal * (sign * sine(weight * angle)))
    };
    Some(std::array::from_fn(|i| b[i].mul_add(second, a[i] * first)))
}

/// Alternate rotation uses a different factor from the position blend.
/// Recovered for weights in 0..=1; extrapolation is not validated here.
pub fn alternate_rotation_weight(weight: f32) -> Option<f32> {
    (0.0..=1.0).contains(&weight).then(|| (weight * 1.25) / (weight + 0.25))
}

/// Alternate target: a Z-axis quaternion from the stored chain phase.
/// Covers finite phases in -1..=1, preserving range reduction and signed zeros.
pub fn alternate_phase_rotation(phase: f32) -> Option<[f32; 4]> {
    if !(-1.0..=1.0).contains(&phase) { return None; }
    let pi = f32::from_bits(1078530011);
    let half_pi = f32::from_bits(1070141403);
    let angle = phase * pi;
    let angle = (angle + angle) * 0.5;
    let scaled = angle * f32::from_bits(1042479491);
    let turns = (scaled + if scaled >= 0.0 { 0.5 } else { -0.5 }).trunc();
    let mut reduced = (-turns).mul_add(f32::from_bits(1086918619), angle);
    let mut sign = 1.0;
    if reduced > half_pi { reduced = pi - reduced; sign = -1.0; }
    if reduced < -half_pi { reduced = -pi - reduced; sign = -1.0; }
    let squared = reduced * reduced;
    let polynomial = |bits: [u32; 5]| {
        let c = bits.map(f32::from_bits);
        let p = squared.mul_add(-c[0], c[1]);
        let p = squared.mul_add(p, -c[2]);
        let p = squared.mul_add(p, c[3]);
        let p = squared.mul_add(p, -c[4]);
        squared.mul_add(p, 1.0)
    };
    let sin = polynomial([852781669,909712178,961548221,1007192214,1042983595]) * reduced;
    let cos = polynomial([881637743,936364495,985008733,1026206376,1056964608]) * sign;
    Some([sin * 0.0, sin * 0.0, sin, cos])
}

/// Phase update tail with an already-assembled rate input and effective step.
/// Returns (phase, clamped rate). The +1 then modff wrap is intentional.
/// Source of the input rate is not yet recovered end to end.
pub fn advance_alternate_phase(phase: f32, rate: f32, step: f32) -> Option<(f32, f32)> {
    if ![phase, rate, step].iter().all(|x| x.is_finite()) { return None; }
    let rate = rate.clamp(-1.25, 1.25);
    let shifted = (phase + rate * step) + 1.0;
    if !shifted.is_finite() { return None; }
    let fraction = (shifted - shifted.trunc()).copysign(shifted);
    Some((fraction, rate))
}

/// The stretched branch still requires a direction-based rate adjustment.
#[derive(Debug)]
pub enum AlternatePhaseMotion {
    Advanced { phase: f32, rate: f32 },
    Stretched { decayed_rate: f32, direction: Vec3 },
}

/// Recovered phase-motion gate after position integration. The caller must
/// already have checked the chain's enable byte. Finite xyz, w=0 inputs only.
/// For the connected adjustment, use `update_alternate_phase`.
pub fn alternate_phase_motion(
    start: Vec3, end: Vec3, rest_length: f32, rate: f32, phase: f32, step: f32,
) -> Option<AlternatePhaseMotion> {
    if !start.iter().chain(end.iter()).chain([rest_length,rate,phase,step].iter())
        .all(|x| x.is_finite()) { return None; }
    let delta: Vec3 = std::array::from_fn(|i| end[i] - start[i]);
    let length = dot(delta, delta).sqrt();
    if !length.is_finite() { return None; }
    if rest_length >= length {
        // This branch jumps past the clamp and preserves the stored rate.
        let shifted = (phase + rate * step) + 1.0;
        if !shifted.is_finite() { return None; }
        Some(AlternatePhaseMotion::Advanced {
            phase: (shifted - shifted.trunc()).copysign(shifted), rate,
        })
    } else if length > 0.0 {
        Some(AlternatePhaseMotion::Stretched {
            decayed_rate: rate * f32::from_bits(0x3f733333),
            direction: delta.map(|v| v / length),
        })
    } else { None }
}

/// Stretched-bone phase adjustment using a caller-supplied cached frame.
/// The frame's upstream selection is not included. Inputs are finite xyz with w=0.
/// The caller must already have selected the stretched branch.
pub fn advance_stretched_phase(
    frame: [[f32; 4]; 4], start: Vec3, end: Vec3, previous_tip: Vec3,
    rate: f32, phase: f32, step: f32,
) -> Option<(f32, f32)> {
    let current: Vec3 = std::array::from_fn(|i| end[i] - start[i]);
    let length = dot(current, current).sqrt();
    if !length.is_normal() || length <= 0.0 { return None; }
    let current = current.map(|x| x / length);
    let previous: Vec3 = std::array::from_fn(|i| previous_tip[i] - start[i]);
    let previous = normalize_quaternion_arm(
        [previous[0],previous[1],previous[2],0.0], f32::MIN_POSITIVE)?;
    let cross: Vec3 = std::array::from_fn(|i| {
        let j = (i + 1) % 3;
        let k = (i + 2) % 3;
        (-previous[k]).mul_add(current[j], previous[j] * current[k])
    });
    let (cofactors, determinant) = alternate_matrix_cofactors(frame);
    let inverse = if determinant == 0.0 { [[0.0; 4]; 4] } else {
        let reciprocal = reciprocal_arm(determinant)?;
        cofactors.map(|c| c.map(|v| v * reciprocal))
    };
    let local_z = cross[2].mul_add(inverse[2][2],
        cross[1].mul_add(inverse[1][2], cross[0] * inverse[0][2]));
    advance_alternate_phase(phase, rate * f32::from_bits(0x3f733333) + local_z, step)
}





/// Connected phase update from supplied segment positions and selected frame.
/// Caller must check chain enable and provide the game's effective step/frame.
pub fn update_alternate_phase(
    frame: [[f32; 4]; 4], start: Vec3, end: Vec3, previous_tip: Vec3,
    rest_length: f32, rate: f32, phase: f32, step: f32,
) -> Option<(f32, f32)> {
    match alternate_phase_motion(start,end,rest_length,rate,phase,step)? {
        AlternatePhaseMotion::Advanced { phase, rate } => Some((phase,rate)),
        AlternatePhaseMotion::Stretched { .. } =>
            advance_stretched_phase(frame,start,end,previous_tip,rate,phase,step),
    }
}


/// Relative source rotation used by the alternate blend: inverse(working)*pose.
/// Zero norm preserves the conjugated zero quaternion, matching the game mask.
/// Finite values with normal nonzero squared norm only (plus exact zero).
pub fn alternate_relative_rotation(working: [f32; 4], pose: [f32; 4]) -> Option<[f32; 4]> {
    if !working.iter().chain(pose.iter()).all(|v| v.is_finite()) { return None; }
    let squares = working.map(|v| v * v);
    let norm = (squares[2] + squares[0]) + (squares[3] + squares[1]);
    let conjugate = [-working[0],-working[1],-working[2],working[3]];
    let inverse = if norm == 0.0 { conjugate } else {
        let reciprocal = reciprocal_arm(norm)?;
        conjugate.map(|v| v * reciprocal)
    };
    Some(compose_stored_quaternion(pose, inverse))
}

/// Connected alternate rotation arithmetic from already-constructed pose inputs.
/// Source pose/working rotation selection and segment scheduling are external.
pub fn alternate_rotation(
    working: [f32; 4], pose: [f32; 4], phase: f32, weight: f32,
) -> Option<[f32; 4]> {
    alternate_rotation_blend(
        alternate_relative_rotation(working, pose)?,
        alternate_phase_rotation(phase)?,
        alternate_rotation_weight(weight)?,
    )
}
