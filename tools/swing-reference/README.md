# Swing numerical reference (experimental)

`AlternateBlendState` preserves the previous configured final weight as the
initial weight when new settings arrive. It deliberately has no default; game
initialization remains to be recovered. `blend_state.bin` records 128 sequential
original settings updates and weight evaluations, with all fields/results
matching Rust. Each row has 12 f32: four new settings, current/total, five stored
fields (held, final, entry, exit, initial), and expected weight.

`alternate_blend_weight` reproduces entry/hold/exit weight selection. It clamps
interpolation fractions, not the resulting weights, and preserves the original
branch boundaries. `blend_weight.bin` has 512 rows of eight f32: current, total,
initial, held, final, entry duration, exit duration, expected. All outputs match
original execution. Timing units and upstream field sources remain unverified.

`alternate_position_from_cofactors` covers the alternate inverse's reciprocal,
column scaling/masking, position conversion and blend, given precomputed
cofactors. The zero-determinant path masks inverse columns to zero. Weight is
not clamped by this block. `inverse_position.bin` has 512 rows of 28 f32 values:
determinant, four vec4 cofactor columns, position xyz, target xyz, weight, output
xyzw. All result bits match original execution. Actual cofactor generation and
weight selection are still unported; this is not a complete matrix inverse.

`reciprocal_arm` ports the alternate matrix inverse's determinant reciprocal:
ARM estimate followed by two fused refinement steps. Signed normal inputs with
exponent fields 2..=252 are supported; unsupported values return None. This is
not yet a complete inverse. `reciprocal.bin` holds 1,024 records of three u32
words: input bits, estimate bits, refined output bits. All refined results match;
the numeric estimate lookup was independently checked on 8,192 original inputs.

`capsule_edges.bin` adds 512 original-code cases covering zero-length, parallel,
antiparallel, coincident, near-parallel, and very short segments. It caught a
false-contact bug in Rust's handling of generated NaN fractions; the reference
clamp now preserves the observed ARM quiet NaN. A miss can contain a NaN fraction:
only use fractions to distribute a correction when contact is present.
Each row has 22 f32 values: four xyz endpoints, five radius/scale values, hit,
fraction, and correction xyz. Nonfinite input payloads/other FPCR modes remain
unverified. The new cases and all 8,192 earlier component comparisons pass.

`alternate_orientation.bin` checks that the alternate segment setup also uses
`seed_orientation`, this time on the segment's indexed pose matrix. Its 256
records contain 24 f32 values: input column-major matrix, expected quaternion,
and separately saved translation. The quaternion and translation match original
execution. This does not port the subsequent matrix inverse, blending, or gates.

`seed_orientation` converts three seed matrix axes to the initial working
quaternion, with original axis normalization, candidate tie ordering, and two
quaternion normalization passes. Use `QUATERNION_EPSILON` for the recovered SDK
cutoff (bits `0x3727c5ac`, approximately 1e-5). Finite axes with zero w and
nonzero normal squared lengths are supported; seed matrix selection is separate.
`seed_orientation.bin` contains 512 rows of 20 f32 values: three vec4 axes,
selected candidate xyzw, final quaternion xyzw. All final bits match original
execution, including half-turns, ties, unequal axis lengths, and shear.

`orientation_recurrence.bin` checks ordinary-path working orientation propagation:
`compose_stored_quaternion(solved, previous_working)`. There are 256 records of
84 bytes: u32 bit-2 bypass selection followed by 20 f32 values (working xyzw,
solved xyzw, tip xyzw, output working xyzw, stored tip xyzw). Both original
sign-handling routes match Rust, and the stored tip has w forced to positive zero.
The intervening constraints/twist are injected inputs. Short segments skip this
recurrence; alternate setup paths and initial working frames remain unported.

`chain_pose_indices` reproduces the constructor's reversal of collected bones
and bounded mapping into runtime pose indices. It does not perform hierarchy
traversal or name resolution. `chain_indices.bin` contains 128 rows of 16 u32
words: four collected IDs, eight mapping entries, four expected indices.
All 128 original-instruction cases match, including invalid IDs.

`twist_orientation.bin` verifies the earlier twist orientation composition:
working quaternion * segment quaternion at segment `+0x30`. Its 256 rows contain
12 f32 values: working xyzw, segment xyzw, expected xyzw. Call
`compose_stored_quaternion(segment, working)` to reproduce this block. Initial
working-frame construction and its recurrence across segments remain unported.

`twist_angle_inputs` ports the conjugate-quaternion transformation feeding the
twist `atan2` call. It returns the two Z components in `(y,x)` argument order.
All 256 cases match original instruction bits. `twist_inputs.bin` rows hold 14
little-endian f32 values: orientation xyzw, two four-component vectors, and the
two expected arguments. The local generator is `generate_twist_inputs.py`.
Inputs use normalized quaternions and vectors with zero fourth components.
The caller's record selection and exact portable atan2 implementation remain
outside this function; it does not yet connect to an editor skeleton.

`x_twist_quaternion` and `apply_x_twist` now port the post-normalization twist
construction and application for finite angles in `[-pi,pi]`. The scalar
polynomial uses the original SDK's float32 coefficients and fused evaluation
order; other Euler modes/angle ranges are not implemented. The application is
stored quaternion times X twist, with no subsequent normalization in this block.
Segment byte `+0x169` bit 4 bypasses the application.

`twist.bin` has 256 rows of five little-endian f32 values (angle, expected xyzw).
`twist_application.bin` has 256 rows of ten f32 values (angle, bypass as 0/1,
stored xyzw, expected xyzw). Both match original instruction output bits in the
release build, including the SDK's handling of negative zero. The application
fixture executes the whole original branch including the helper call. Local
generators: `generate_twist_fixture.py`, `generate_twist_application.py`.
The matrix-derived angle supplied by the caller remains to be recovered fully.

`normalize_quaternion_arm` implements the two-refinement reciprocal-square-root
normalization block for finite inputs whose squared norm is normal, plus the
below-threshold zero result. Its threshold is supplied by the caller. Unsupported
input classes return `None` rather than substitute host math. The 512-entry
numeric estimate table was sampled from ARM64 FRSQRTE; the inferred mantissa and
exponent lookup matched 8,192 random positive normal float32 inputs. These are
numeric samples, not executable game code.

All 1,024 original normalization fixtures match Rust output bits. Each row of
`normalization.bin` contains nine little-endian f32 values: input quaternion,
positive mask threshold, expected quaternion. The fixture uses threshold `1e-6`
as a controlled input, not as a claim about the caller's actual value. The local
generators are `recover_rsqrt_estimate.py` and `generate_normalization_fixture.py`.
NaNs, infinities, non-default FPCR, retained subnormal norms and overflow are not
validated. This does not complete the angular constraint or final twist stage.

`compose_stored_quaternion` ports the composition block at `0x03696228` before
normalization. The order is stored quaternion times constructed quaternion.
All 256 finite synthetic cases match original output bits. Fixture rows in
`quaternion_composition.bin` contain 12 little-endian f32 values: constructed
xyzw, stored xyzw, expected xyzw. Inputs deliberately need not be unit length.
The local generator is `generate_quaternion_composition.py`. This test excludes
the following reciprocal-square-root normalization and subsequent twist handling.

`direction_quaternion` now ports the helper at `0x004b06e0`, including aligned
and antiparallel branches. All 389 synthetic original-code cases match Rust
bit-for-bit. `direction_quaternion.bin` rows contain 10 little-endian f32 values:
start xyz, end xyz, expected xyzw. Inputs are finite normalized directions.
The antiparallel fallback intentionally does not normalize its axis. Boundary
neighborhoods, nonunit inputs and the caller's final normalization are not covered.
The local fixture generator is `probe_direction_quaternion.py`, using the SDK
setup from `probe_angular_constraint.py` and resolving available SDK data imports.
This helper is one step of the bone solver, not the complete solver.

## Angular constraint oracle

`oracle/angular_constraint.py` runs one original angular-constraint branch with
math exports from the user's locally dumped SDK. Run it with the research Python
environment and the `swing-research` directory as its sole argument. It requires
the existing `analysis-13.0.4` and `analysis-sdk-13.0.4` artifacts and Unicorn;
game binaries are not included. Text hashes are checked before execution.

The 261 geometric probes include principal directions and random normalized
directions. They establish the branch's component-angle geometry with zero
angular attenuation fields. The maximum absolute difference from the independent
double-precision geometric formula was about `8.92e-8`. This is **not** a bit-exact
Rust constraint implementation. Coordinate conversion around the block and other
constraint branches still need recovery. Reports are written to the supplied
research directory, not to this crate.

Renderer-independent Rust primitives recovered from the user's local Smash
Ultimate 13.0.4 executable. This is **not a complete swing simulator** and is
deliberately not connected to the editor preview.

Implemented: time-history smoothing, air/water displacement attenuation,
sphere contact, plane contact, and nondegenerate type-one capsule contact.
Also implemented: the final position-integration block and post-correction
velocity reconstruction. These accept already constructed force inputs.
`compose_writeback` implements one recovered quaternion/matrix composition block,
with explicit fused multiply-add operations matching the executable. It does not
yet identify or obtain the incoming matrix from an editor skeleton.
`Contact::correction` is optional so callers can preserve the game's different
overwrite/add semantics. Capsule corrections must be added to the output buffer;
sphere and plane corrections overwrite it. Collision application order belongs
to the future solver.

Build and test from the repository root:

```
cargo build --manifest-path tools/swing-reference/Cargo.toml --release
cargo test --manifest-path tools/swing-reference/Cargo.toml --release
```

The committed 64-step synthetic replay fixture checks float32 outputs, all eight
history samples and the circular index against values generated by the original
ARM64 time-history block. It contains no executable game code.

The 128-frame `integration_trajectory.bin` fixture contains synthetic little-endian
float32 data, not game code. Each 72-byte row holds raw step, acceleration xyz,
external velocity xyz, acceleration scale xyz, downward limit, expected smoothed
step, expected position xyz and expected velocity xyz. The local
`generate_integration_fixture.py` executes ARM64 history, resistance/integration,
and velocity blocks in sequence. The Rust replay carries its own position,
velocity and history across frames and matches every output bit. It deliberately
omits collisions, bone constraints, force construction and pose transforms;
passing it does not establish a complete chain simulation. Contact-friction
branches are not covered by this trajectory fixture.

`writeback.bin` contains 128 synthetic matrix cases from original instructions
`0x03696738`–`0x036968d8`. Each row holds 37 little-endian f32 values: xyzw
quaternion, 16 incoming matrix values in column order, segment length, and 16
expected output values. The release Rust test matches every output bit. Inputs
include arbitrary affine scale/shear/translation and normalized quaternions.
The oracle forces the write gate on and joint index zero; the gate and joint
mapping are not covered. The local generator is `generate_writeback_fixture.py`.

`compose_chain_frames` now implements the recurrence across segment frames.
`chain_writeback.bin` captures 64 actual four-segment ARM64 writeback loops,
not four independently invoked matrix blocks. Each row is 100 little-endian
f32 values: seed matrix (16), four xyzw quaternions (16), four lengths (4), and
four output matrices (64). The Rust release test matches every output bit.
The local generator is `generate_chain_writeback_fixture.py`. The first frame
uses zero offset; later frames use the preceding segment's length and computed
matrix. These tests disable velocity reconstruction and debug output, force all
write gates on, and use identity joint-index mapping. They exclude the optional
terminal-frame branch and initial skeleton-frame selection.

The optimized Windows DLL was also compared against the local ARM64 harness for
8,192 controlled cases across the three collision branches and resistance. The
local `swing-research/verify_rust_reference.py` driver reruns the ARM64 checks as
well as the Rust comparisons. It requires the matching privately extracted image,
Python/Unicorn and the local harness scripts; those are not bundled here.
`swing_reference_case` is a research-only unsafe C bridge, not a supported API.

Validation covers finite synthetic inputs and default ARM64 FPCR only. Capsule
parallel/zero-length cases, full collider preparation, NaNs/infinities, every
supported host/compiler and complete trajectories are not validated. Avoid
fast-math or arithmetic reassociation: operation order is intentional.

Still missing: the other shape branches, complete external forces and their
scales, angular/length constraints, pose initialization/reset, bone-space
writeback and hierarchy propagation. Time-history initialization alone does not
initialize a chain. Do not expose these primitives as a game-accurate preview.

See [the research notes](../../docs/swing-simulation-research.md) for executable
identity, offsets, evidence and remaining work.
# Pose selection fixture

`pose_twist_angle_inputs` reads columns one and two from a matrix selected with
the runtime chain's direct pose index. The separate parent remapping table is
not applied here. Index-list construction and pose update timing remain unported.

`tests/pose_twist.bin` contains 64 records of 576 bytes: four u32 pose indices,
four quaternion floats, eight column-major 4x4 float matrices, and eight expected
f32 argument bit patterns (four atan2 input pairs). Expectations were captured
from the original pointer-selection loop and twist-input block, with synthetic
inputs. The intervening solver is not executed by this fixture.

The alternate seed inverse now accepts the full matrix via `alternate_matrix_cofactors` and `alternate_position`. Two additional 512-case fixtures compare the original cofactor/determinant assembly and the combined inverse-position-blend path bit for bit. The full 23-test release suite passes. These functions remain research components; the complete solver and editor preview are not implemented. See the latest entry in `docs/swing-simulation-research.md` for execution boundaries and limitations.

Alternate rotation interpolation is now available as `alternate_rotation_blend`, with a separate `alternate_rotation_weight` adjustment matching the caller. The former preserves the original shortest-rotation spherical blend, near-aligned linear fallback and polynomial arithmetic; the latter converts position weight w into rotation weight (1.25*w)/(w+0.25). The new 1024- and 256-case original-instruction comparisons pass bit for bit. All 25 integration tests pass. The caller's input quaternion construction and complete alternate segment remain unfinished.

Added `alternate_phase_rotation` for the alternate blend's Z-axis target quaternion, and `advance_alternate_phase` for the clamped-rate phase update and signed fractional wrap. Each matches 512 original-instruction cases bit for bit; the phase update oracle also executes the original SDK modff. All 27 integration tests pass. Upstream rate construction, the blend's first quaternion construction and complete solver execution remain unimplemented.

The phase-motion gate now distinguishes unstretched continuation from stretched-bone adjustment (`alternate_phase_motion`). The unstretched branch preserves the stored rate without damping or clamping. The stretched branch returns the verified 0.95 rate decay and normalized direction, leaving the unported adjustment explicit. A 768-case original-instruction comparison passes bit for bit.

The stretched direction adjustment is now recovered: previous-direction cross current-direction, transformed through the inverse selected frame, adds its local Z component to the damped rate. `update_alternate_phase` connects this with both branch outcomes and the phase wrap. Its 512-case original-instruction comparison passes bit for bit, including selected degenerate cases. Full release suite: 29 integration tests pass. Frame selection, broader update scheduling and full solver integration remain outstanding.

Added `alternate_relative_rotation` (inverse working rotation times pose) and connected the complete alternate rotation arithmetic as `alternate_rotation`. Separate 512-case relative-input and 512-case caller-plus-spherical-helper comparisons pass bit for bit. The connected test injects already-constructed pose inputs; it does not validate complete segment or chain scheduling.
