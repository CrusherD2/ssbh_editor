# Accurate swing.prc preview: research findings

Investigation date: 2026-09-05. Status: source reconnaissance and local executable
extraction complete; targeted binary analysis started. Game solver recovery and
in-game numerical validation are still outstanding. See the local follow-up below.

## Conclusion

This editor can host a swing simulation, but the inspected sources do not supply
a verified implementation of Ultimate's swing solver. Do not substitute a generic
spring simulation and describe it as an in-game preview. Parameter names, binding
signatures, and function labels are useful evidence, but do not establish equations.

The initial project search found no game executable, Ghidra project, or recorded
reference traces. The user subsequently supplied an Eden installation and game
paths, allowing extraction and creation of a Ghidra project outside this repository.
No physics behavior was changed during this investigation.

## What is established locally

- `vendor/ssbh_wgpu/ssbh_wgpu/src/swing.rs` parses chains, per-segment parameters,
  and sphere, oval, ellipsoid, capsule, and plane definitions. It contains no solver.
- `src/app/swing_list.rs` assigns files and toggles collision visibility.
- `src/lib.rs::SwingState` has selection/visibility state, not simulation history.
- `src/app/anim_list.rs` enables/disables existing animation on `S_` bones. It does
  not enable swing.prc physics. A future solver should resolve the PRC's actual
  bone hashes rather than identify chains only by a name prefix.
- `src/app/rendering.rs::animate_models` evaluates animation and then may evaluate
  throw-linked victims again. A solver must not advance twice because a model is
  evaluated twice, or because a capture/repaint repeats the same simulation tick.
- The vendored renderer offers local-pose and world-transform editing hooks.
  `apply_world_transform_edits` rebuilds skinning and bone buffers, but does not
  itself propagate edited parents to descendants or refresh swing collision data.
  A solver integration must do those explicitly or introduce an appropriate pose
  evaluation stage. The correct game ordering relative to helper constraints,
  facing changes, and throw links has not been established.
- Current playback can jump between animation frames. Accurate simulation needs
  its own tick/history management, including replay/checkpoints for seeking.
  A render callback is not a reliable physics clock.

### Existing collision visualization is not a reference implementation

In `vendor/ssbh_wgpu/ssbh_wgpu/src/swing_rendering.rs`:

- `capsule_transform` reads offsets into unused variables and positions the shape
  using bone origins instead.
- Ovals are rendered as capsules with an explicit incomplete-implementation TODO.
- Plane rendering uses the normal but does not apply the PRC distance field.
- Ellipsoid rotation interpretation is explicitly questioned in a TODO.

These observations establish gaps in the current preview, not the correct game
formulas. Derive numerical collision geometry from verified game behavior; do not
use the current debug meshes as the collision oracle.

## External evidence and its limits

Repositories were inspected as shallow source checkouts in the system temporary
directory, outside this project. Revision identifiers make the findings repeatable.

| Source | Inspected revision | Result |
| --- | --- | --- |
| [skyline-smash](https://github.com/ultimate-research/skyline-smash) | `315e4e8bebb460ebb9f02f30f07b0f13883ba3d6` | Game API declarations; no standalone swing integration equations found. |
| [smash-rs](https://github.com/blu-dev/smash-rs) | `ddacc5e19ccf8616783b6ad29265a99afd59e83b` | Additional bindings searched; no swing.prc solver located. |
| [smash-ultimate-blender](https://github.com/ssbucarlos/smash-ultimate-blender) | `a3d3e5343e595d00e526171b26505d8b381dff04` | Swing import/export, property editing and visualization; no verified game solver located. |
| [ssbu-decomp](https://github.com/sbergeron42/ssbu-decomp) | `d55c91c94d18ee476bd7ffb596cedc3259c5e9f0` | PhysicsModule dispatch wrappers and community function labels; insufficient to recover the solver. |

The source survey also included the upstream ssbh_wgpu tree and an issue search in
ssbh_editor/ssbh_wgpu. This is a bounded search, not proof that no implementation
exists elsewhere.

### A previously unknown parameter has a known name

The current [parameter labels](https://github.com/ultimate-research/param-labels/blob/master/ParamLabels.csv)
map `0x0cc10e5d3a` to `inertialmass`. Independently computing
`(len(UTF8(name)) << 32) | CRC32(UTF8(name))` for `inertialmass` produced that hash.
Our parser calls this field `Param::unk`.

The Blender [import/export code](https://github.com/ssbucarlos/smash-ultimate-blender/blob/a3d3e5343e595d00e526171b26505d8b381dff04/source/swing/operators.py#L1340)
uses the named field and converts PRC angle limits from degrees to radians for
Blender, and back to degrees on export. These establish a label and a tool's unit
convention. They do not prove mass, damping, or force equations. The optional
chain field `0x0f7316a113` remains unnamed in the inspected code and labels.

### Runtime controls exist outside swing.prc

The [PhysicsModule bindings](https://github.com/ultimate-research/skyline-smash/blob/315e4e8bebb460ebb9f02f30f07b0f13883ba3d6/src/cpp.rs#L13631)
declare reset, animation-only, joint selection, swing rate, rebirth, ground
collision, and special-state controls. This is evidence that a file alone does
not describe all runtime control inputs. The exact effects and call timing still
need tracing. Adjacent `set_2nd_*` APIs must not automatically be assumed to operate
on the same swing.prc system; their relationship needs verification.

`swingblend.prc` also exists in public [game file change inventories](https://gist.github.com/Sammi-Husky/8902ec33038fee2614f798326dcfe05d).
The editor has no references to it. Its schema and runtime role remain an explicit
research item; its name alone does not prove a blending algorithm.

### Concrete reverse-engineering entry points

The decomp project's [13.0.1 community labels](https://github.com/sbergeron42/ssbu-decomp/blob/d55c91c94d18ee476bd7ffb596cedc3259c5e9f0/data/ghidra_1301_named.csv)
include these analysis addresses:

| Label | 13.0.1 analysis address |
| --- | --- |
| ResetSwing | `0x71004a6ae0` |
| SetSwingOnlyAnim | `0x71004a6bb0` |
| SetSwingJointName | `0x71004a6c60` |
| SetSwingWind | `0x71004a6c70` |
| SetSwingRate | `0x71004a87e0` |
| SetSwingRebirth | `0x71004a87f0` |
| SetSwingGroundCollisionAll | `0x71004a8dd0` |
| SetSwingSpecialState | `0x71004a8e60` |

These are leads, not verified hook addresses for the user's game. They are not
file offsets. Do not apply them to another patch or assume a fixed runtime base.
The decomp README targets 13.0.4 and distinguishes exports from community labels.

There is a concrete source discrepancy: its PhysicsModule header declares
`set_swing_rate()` without a float, whereas skyline-smash's exported mangled name
ends in `Ef` and its declaration takes `f32`. Its special-state declaration also
differs in type. Therefore do not copy that header's signatures or vtable offsets
into a runtime hook without checking the actual binary. The inspected wrappers
dispatch calls; they do not reveal the swing integration loop.

## Recovery procedure once the executable is available

1. Identify patch, module build ID, executable hash and analysis base. Keep every
   observation tied to that exact binary. Start with one supported patch.
2. Resolve exported `PhysicsModule__reset_swing_impl` and
   `PhysicsModule__set_swing_rate_impl` symbols where present, then follow their
   indirect targets to the concrete implementation. Verify ABI from instructions.
3. Trace reset's state writes and the readers of the rate field. Follow the
   PhysicsModule update call graph to identify the actual per-tick solver.
4. Locate PRC field accesses (strings or Hash40 constants, depending on the code),
   map them to runtime fields, and record defaults, clamps and missing-field paths.
5. Recover initialization, integration order, history storage, angular projection,
   collision dispatch/iteration order, and the final pose writes. Record formulas
   and branch conditions with binary addresses, not only guessed field names.
6. Trace callers for resets, motion transitions, wind, ground collision, hitstop,
   facing, scale and special states. Investigate swingblend.prc and distinguish
   swing from adjacent secondary/rope systems.
7. Port verified operations into a renderer-independent CPU module. Preserve
   floating-point operation order where meaningful, then validate numerically.

Unknowns include the integration scheme, tick/rate semantics, gravity space and
units, resistance formula, inertial-mass role, goal pose definition, Euler order,
limit wrapping, terminal segment treatment, skirt/curve behavior, collision
thickness interpolation, friction, overlap resolution order, and resets.
Do not fill those gaps with plausible defaults and call the result accurate.

## Validation contract

Game access is needed during development to establish reference behavior. The
finished viewer should replay the recovered behavior without requiring the game.

Prefer numerical traces over video alone. The [ModelModule bindings](https://github.com/ultimate-research/skyline-smash/blob/315e4e8bebb460ebb9f02f30f07b0f13883ba3d6/src/cpp.rs#L16586)
offer joint position and rotation queries as candidate capture mechanisms. Their
boolean flags, coordinate spaces and timing must be verified before use. Capture
at the verified post-simulation stage, not an arbitrary fighter-frame callback.
Positions alone cannot validate axial twist; capture full transforms or validated
orientation/axis data as well.

Each trace should contain:

- Patch/build ID, executable and asset hashes, fighter/costume and stage.
- Exact skeleton, animation, swing.prc, and any supplementary parameters.
- Tick index separately from animation frame; motion rate, model/root transform,
  facing, scale, control events, and environmental inputs.
- Initial/reset state, pre-swing goal transforms, and post-swing bone transforms,
  including attachment bones, descendants and collider attachments.
- Coordinate and matrix conventions and the capture point's verified identity.

Run repeated identical captures first to measure reference repeatability. Compare
translation error, orientation error (sign-invariant quaternion angular distance),
segment length, and maximum/RMS errors across ticks. Report the first divergent
tick and bone. Do not invent a tolerance before measuring capture precision and
the effect of floating-point differences.

| Controlled case | What it isolates |
| --- | --- |
| One segment, no collisions, static attachment; vary one parameter | Gravity, goal strength, mass, resistance |
| Attachment translation/rotation impulses | Inertia, local/world space, history initialization |
| Asymmetric Y/Z bounds; each rotation-order setting | Axis conventions, angular clamps, ordering |
| Two or more segments with distinct parameters | Chain evaluation and propagation |
| One collider at a time, nonzero offsets and unequal radii | Shape geometry and response |
| Multiple overlapping colliders with reordered references | Resolution order and iteration behavior |
| Rest, reset, transition, loop, pause/hitstop, changed rate | State lifecycle and simulation timing |
| Facing/scale changes, skirt/curve flags, wind and ground controls | Special paths and external inputs |
| Real character motions withheld from tuning | Generalization beyond synthetic examples |

Viewer checks must additionally cover seeking/replay, different render FPS,
duplicate pose evaluation, throw-linked re-evaluation, captures, PRC reassignment,
and model reload/removal. None of these may accidentally add a simulation tick.

## Initial required input (subsequently supplied)

A local extracted ExeFS `main` (or an existing Ghidra project) and game patch were
needed for recovery. The user supplied Eden and Smash 13.0.4. A working controlled
capture setup is still needed for numerical validation.

## Local follow-up: executable extracted and Ghidra prepared

Research artifacts are stored outside the editor repository at
`C:\Users\Cesar\Documents\Smash modding\swing-research`.
Do not commit game executables, dumps, decompiled game code, emulator settings or
keys into the editor repository.

### Extraction and provenance

- Eden's log identifies its build as `master-1dcc574591-master`.
- Enabled ExeFS dumping temporarily and launched the base NSP with the existing
  update configuration. Eden logged successful update application and boot version
  **13.0.4**. The dump occurred before the subsequent game memory-error loop.
- Stopped only the launched Eden process and restored the global configuration
  from its backup. SHA-256 of the restored config matches the backup.
- Actual output went to the configured legacy `suyu/dump/01006A800016E000/exefs`
  location. A copy is in `exefs-13.0.4-with-mods` in the research directory.
- Skyline was present in the layered ExeFS (`main.npdm`, `subsdk9` and a version
  file were observed in the SDMC overlay). Treat this as a dump from a mod-enabled
  environment, not a certified clean retail dump. The inspected overlay did not
  contain a replacement `main`.
- `main` is NSO0, SHA-256
  `0a0f505c7908628fd4b0c39ef783595d8f96e4662254fc9faa9d6341e2db845b`.
- Build ID (non-padding bytes): `730c2141eebf9885e4857e7e50eae441d46925df`.
- Decompressed text, rodata and data all match their embedded SHA-256 hashes.
  This validates dump integrity; it does not independently authenticate retail code.

### Binary-confirmed dispatch map

The local inspector read 4,918 named symbols with nonzero values and disassembled
the eight exported swing dispatchers. Addresses below are **module offsets at
analysis base zero**, not runtime hook addresses.

| Operation | Export offset | PhysicsModule vtable slot | Concrete target from relative relocations |
| --- | --- | --- | --- |
| Reset | `0x0209f8b0` | `0x88` | `0x004a6b00` |
| Animation only | `0x0209f8c0` | `0xa8` | `0x004a6bd0` |
| Joint name | `0x0209f8e0` | `0xc0` | `0x004a6c80` |
| Wind | `0x0209f900` | `0xc8` | `0x004a6c90` |
| Rate | `0x0209f920` | `0xf0` | `0x004a8800` |
| Rebirth | `0x0209f930` | `0xf8` | `0x004a8810` |
| Ground collision | `0x0209fcd0` | `0x3b8` | `0x004a8df0` |
| Special state | `0x0209fcf0` | `0x3d8` | `0x004a8e80` |

All inspected exports load PhysicsModule through accessor offset `0x80`.
The resolved candidate concrete vtable is at module offset `0x04f717a0`.
Its targets line up consistently with the exported slots and the older community
labels, but arbitrary labels from the decomp CSV must still be checked individually.

Verified small operations:

- Rate setter at `0x004a8800` stores incoming `s0` to PhysicsModule offset `0x94`
  and returns. No clamp is performed in this setter. This does not establish how
  the update routine uses the stored rate.
- Reset checks the 32-bit value at module offset `0x90`. When nonzero it follows
  `[module+0x20]`, then offset `0x68`, and dispatches that object's vtable slot
  `0x80`. Thus recovering the API wrapper is not recovering the reset algorithm.
- Animation-only similarly reaches that nested object (slot `0x150`), unless
  a byte at module offset `0xc6` prevents it.

### Analysis tooling and remaining work

- Installed Ghidra 12.1.3 locally under the research tools directory and used the
  already installed JDK 25 through a process-local JAVA_HOME.
- Created `ghidra-projects/Smash1304.gpr` with the decompressed executable mapped
  at zero and AArch64 relative relocations applied. External symbol relocations
  remain unresolved. This is a targeted raw-image analysis project, not a fully
  typed NSO import or fully analyzed program.
- `inspect_nso.py` produces images, segment checks, symbols, manifest and dispatcher
  disassembly. Its Python dependencies are isolated in the research `.venv`.
- `TraceSwing.java` produced decompiler output for 20 concrete PhysicsModule
  routines under `analysis-13.0.4/decompiled`. The working script directory for
  headless execution was `%TEMP%/ssbh-ghidra-scripts`.
- Decompiler output is provisional: types are incomplete and indirect calls are
  unresolved. It is not validated source code and should not be ported blindly.

### Recovered parser and update paths

Further local analysis found a consistent nested-object vtable at `0x05239fa8`.
Its reset target (`0x036b33d0`) sets state byte `+0x318` and clears word
`+0x31c`; animation-only (`0x036b4330`) toggles mask `2` in that word.
The PRC assignment path reaches parser `0x036b6db0` and constructor
`0x03699410`. The update callback is `0x03691b20`, referenced from the component
vtable at `0x05239998`. These are recovered offsets, not stable public APIs.

The parser's Hash40 reads establish these staging-record fields (stride `0x80`):

| Offset | Value |
| --- | --- |
| `0x00`, `0x04` | airresistance, waterresistance |
| `0x20`–`0x2c` | minanglez, maxanglez, minangley, maxangley, converted to radians |
| `0x30`–`0x3c` | vector `(1, effective localgravity, 1, 0)` |
| `0x40`, `0x44` | collisionsizetip, collisionsizeroot |
| `0x48` | frictionrate |
| `0x50`, `0x54` | inertialmass, goalstrength |
| `0x58`, `0x5c` | fallspeedscale, windaffect |
| `0x60` | groundhit byte |

Angle conversion uses the float32 constant `0.01745329238474369`.
Both positive and negative zero localgravity become `1.0`; other inspected
finite values are retained. This is parser behavior, not a gravity-force formula.
The runtime segment stride is `0xe40`; the staging offsets must not be used as
runtime offsets without tracing the constructor.

The update smooths a positive step input through an eight-entry circular history:
replace the indexed sample, sum all eight in order with float32 rounding, multiply
by `0.125`, then advance the index modulo eight. Nonpositive inputs produce zero
without changing the history. The caller's units, initialization of that history,
and complete rate/time scaling remain unresolved; assuming `1/60` here is premature.

The instruction block `0x0369668c`–`0x03696708` updates segment velocity at `+0x80`
from position at `+0x70` minus previous position at `+0xe30`, divided by a supplied
step vector, when state input `+0x2c0` is positive. If segment byte `+0x1c0` is
nonzero, it scales the result by `1 - step * segment[0x128]`, with separate float32
multiply/subtract operations and no clamp in this block. The coefficient is a
friction candidate; its PRC mapping and the flag's precise meaning are not yet
confirmed. Controlled tests use equal step-vector lanes and zero padding lanes;
they do not establish all surrounding register invariants.

### Instruction-level validation

Local scripts execute isolated original ARM64 blocks in Unicorn and compare
independently expressed formulas against exact float32 bits and state bytes:

- `verify_swing_blocks.py`: 256 parameter-conversion cases (Z-angle conversion
  and localgravity), plus 1,024 time-history cases.
- `verify_velocity_block.py`: 1,024 velocity cases, including disabled updates,
  both flag states, and coefficients producing negative scaling factors.

All 2,304 cases passed. The scripts verify the local executable's text hash before
execution; binaries and decompiler output remain outside the repository under
`swing-research`. Tests use finite inputs and default emulator FPCR. They verify
these blocks only, not full-game or full-solver equivalence.

Targeted decompilation also recovered helpers at `0x0369d270`, `0x0369dd60`, and
`0x03698470` for further geometry/constraint analysis. Their exact roles still
need instruction-level confirmation. `0x03699070` is container allocation/rehash
code and should not be mistaken for a physics helper.

Remaining work is to trace force accumulation, parameter-to-runtime mapping,
constraint order, collision response, initialization and animation writeback;
then compare complete trajectories and final transforms with the running game.
No approximate solver has been added to the preview. The extraction run's memory
errors remain undiagnosed, so a successful emulator run with a verified capture
stage is still required for end-to-end validation.

### Force, collision, constraint and writeback follow-up

Further tracing connects the parser staging record through the constructor's
`0xe0`-byte intermediate records to segment initializer `0x0369d090`. This resolves
the following runtime fields; the mapping is based on the constructor's copy path
and initializer, not parameter-name guesses:

| Runtime segment offset | PRC value |
| --- | --- |
| `0xe0`, `0xe4` | airresistance, waterresistance |
| `0x100`–`0x10c` | minanglez, maxanglez, minangley, maxangley in radians |
| `0x110`–`0x11c` | effective localgravity vector |
| `0x120`, `0x124` | collisionsizetip, collisionsizeroot |
| `0x128` | frictionrate |
| `0x130`, `0x134` | inertialmass, goalstrength |
| `0x138`, `0x13c` | fallspeedscale, windaffect |
| `0x140` | groundhit |

The initializer additionally copies the root radius to `0xd0` and tip radius to
`0xd4`, clears velocity/current/previous tip positions, and constructs segment
length at `0xa0` from a supplied vector. Establishing the later pose-reset sequence
is still necessary; these initial zero positions are not a usable simulation pose.

**Integration located:** `0x03693334`–`0x0369344c` stores the old tip, scales
velocity into displacement, applies air/water resistance unless a flag bypasses
them, adds an acceleration-like vector from `+0x90` and another motion vector
from `+0x150`, then writes the new tip. The air term includes a squared speed
ratio and an upper bound of one before subtraction; the water term is a separate
linear multiplier without that bound in this block. Surrounding stack inputs and
their units still need tracing, so this is not yet a complete force formula.
`fallspeedscale` is also read in the earlier acceleration-building block around
`0x03692fdc`. The full inertialmass/goalstrength/wind paths remain unresolved.

**Collision helper confirmed:** `0x0369d270` dispatches shape types `0` through
`5`. Type `0` is mathematically a sphere against a segment with interpolated radii:

1. Compute the closest-point fraction on the segment and clamp it to `[0, 1]`.
   A squared segment length below float32 `0.001` uses fraction zero.
2. Compute the displacement from the sphere center to that closest point.
   Squared distance below float32 `0.000001` returns no hit.
3. Effective radius is sphere radius plus the scaled root/tip radii interpolated
   at that fraction. Exact touching returns no hit.
4. For penetration, return an outward correction of magnitude radius minus
   distance, plus the closest-point fraction. A miss leaves the correction output
   untouched, so callers initialize it themselves.

`verify_sphere_collision.py` executes the entire helper for type zero against
the local executable. All **2,048** finite synthetic cases matched the result,
fraction and correction bytes exactly, including **723 hits**, zero-length
segments and center coincidences. This brings isolated checks to **4,352** cases;
it does not validate other shapes or entire trajectories. Float operation order
matters: the assembly adds sphere radius and root contribution before tip
contribution, which the decompiler's expression does not clearly preserve.

The ordinary collision loop checks membership masks, applies corrections to the
tip sequentially and sets byte `+0x1c0` on a hit. This confirms that the previously
tested `1 - step * coefficient` velocity factor uses **frictionrate after contact**.
A separate linked-segment path distributes the correction using `1-t` and `t`
between two tips and marks both as contacting. Collider iteration order is
therefore part of behavior. Shape-name correspondence for the remaining five
numeric branches has not been fully traced through their constructors.

**Constraints located:** the update reads and clamps against runtime angle limits
at `+0x100`–`+0x10c`. A preceding operation calls `powf` on values at `+0xf0` and
`+0xf4`; the import relocation at `0x0529f308` confirms that function name.
Those fields come from the staging record's extra vector, not air/water
resistance. Angle extraction, rotation order and that vector's role still need
recovery. Helper `0x0369dd60` visits eight `0x130`-byte embedded records and can
modify the current/previous tip; it must not yet be labeled the general angle
constraint solver.

**Writeback located:** `0x036968c8`–`0x036968d4` addresses a pose-buffer entry
as `base + joint_index * 64` and stores four SIMD vectors (a complete 4×4 matrix).
The write is gated by segment `+0x184`, flag bit 2 at `+0x169`, or an owner flag.
Its matrix-building path uses ARM fused multiply-add instructions. A faithful
port must account for those operations as well as matrix-space conventions;
the latter and subsequent hierarchy propagation are not yet verified.

Local reproducibility artifacts now include `import-relocations.json`, focused
assembly listings, the segment initializer's decompilation, and
`sphere-verification.json`. None of these findings establishes a complete,
game-equivalent preview yet. The next analysis should resolve the integration's
external scales, remaining shape branches, angular constraint order and the
pose-buffer caller before attempting a full trajectory harness.

### Plane, capsule and resistance validation

Three additional local harnesses each passed 2,048 cases against original ARM64
instructions. The cumulative isolated-case count is now **10,496**; these remain
component checks, not full-game accuracy measurements.

**Plane response (shape type 2):** runtime collider `+0x60` is a point on the
plane, and `+0x70` is its normal. The helper compares
`dot(normal, tip) - tip_radius * scale` with `dot(normal, plane_point)`.
On penetration it overwrites the correction with the normal times the difference.
It always returns fraction `1.0`; a miss leaves the correction untouched. It
does not use the root endpoint or normalize the normal in this response branch.
Collider preparation at `0x03698470` transforms the plane point and transforms
and normalizes the normal when a joint transform is available; its no-joint
branch copies the source values directly. That preparation is inspected but not
yet numerically validated, including the source PRC distance-to-point mapping.
`verify_plane_collision.py` matched all output bytes and result flags, with
1,432 hits. Its synthetic normals intentionally include nonunit values to test
the response's actual contract rather than assume normalization there.

**Two-segment/capsule response (shape type 1):** the helper uses collider
endpoints at `+0x60/+0x70` and endpoint radii at `+0x80/+0x84`. It solves a
line-line closest-point expression for the collider fraction, clamps that
fraction, computes the bone fraction using it, then clamps the bone fraction.
It does not recompute the collider fraction after clamping the bone fraction.
Thus replacing it with a generic closest-segment routine could change results.
The effective radius interpolates both pairs of endpoint radii. Unlike the
sphere/plane branches, a hit **adds** its correction to the existing output.

`verify_capsule_collision.py` matched result flags, bone fraction and correction
bytes for 2,048 nondegenerate finite cases, with 1,221 hits. The initial reference
failed because it assumed overwrite semantics and used the decompiler's apparent
radius-addition order. Assembly inspection resolved both differences; the passing
reference preserves the actual operation order. Parallel and zero-length cases
are not covered by this capsule test and remain an explicit gap.

**Air/water resistance:** assembly `0x03693334`–`0x036933fc` now has a validated
reference with controlled caller inputs. Let `h` be the smoothed step, `n` the
normalization value from state `+0x314`, and `k` a chain-related scalar loaded
before the block. For xyz lanes, the mathematical structure is:

```
d = velocity * h
speed_ratio = length(d) / n
air_loss = airresistance * speed_ratio^2 * 0.1 / h * k
d = d * (1 - min(air_loss, 1))
d = d * (1 - waterresistance * k * h)
```

Every arithmetic operation in the test rounds to float32 in instruction order;
the decimal `0.1` above is the executable's float32 constant at `0x04471590`.
The block also copies the old tip to previous-position storage. Flag bit 1 of
segment byte `+0x169` bypasses both resistance operations. There is no water
multiplier clamp here, and synthetic inputs exercise negative multipliers.
This does not establish whether normal gameplay supplies such inputs.

`verify_drag_block.py` matched xyz displacement and stored previous-position
bytes in all 2,048 cases, including bypass cases. Tests use positive `h`, `n`
and `k`, finite nonnegative resistance values, and exclude the fourth displacement
lane from the comparison. The step vector's xyz lanes are traced to the smoothed
step (`0x03692ae8`, `0x03692c08`–`0x03692cb4`); `n` comes from state `+0x314`
at `0x03692ef8`. The source, units and initialization of `n` and `k` still need
recovery before this can be connected safely to editor playback time.

Remaining priorities: numeric branches 3–5 and collider construction; capsule
degeneracies; initialization/caller scaling; complete goal/inertia/wind forces;
angle extraction and constraint order; pose-buffer space and propagation.
No simulation UI or approximate replacement has been added.

### Rust implementation and initialization follow-up

`tools/swing-reference` now contains an isolated, dependency-free Rust library
for the recovered history, resistance, sphere, plane and nondegenerate capsule
calculations. It is not linked into the editor and does not yet simulate a chain.
The optimized Windows DLL passed the same 8,192 collision/resistance cases with
exact bit comparisons; these are a port validation of existing cases, not 8,192
new independent behavior scenarios. The local driver is
`swing-research/verify_rust_reference.py`. Release build and release tests passed.

The component construction callback `0x03697730` resolves history initialization.
Its allocation pointer includes a `0x10`-byte header; confusing it with the state
pointer would shift every field. Constructor stores at component `+0xe28` through
`+0xe48` initialize state index `+0xe18` to zero and all eight samples at state
`+0xe1c` through `+0xe38` to float bits `0x3c888889` (float32 `1/60`). Instruction
sequence `0x03697958`–`0x03697a30` contains these constants/stores. The Rust
`StepHistory::default` uses this recovered initialization. A committed synthetic
64-step ARM64 replay fixture verifies outputs, indices and complete history bytes.
This does not imply that all subsequent reset paths reinitialize that history.

Setter `0x036b4520` writes the integration normalization field at state `+0x314`.
It occupies nested vtable slot `0x170`, reached through PhysicsModule target
`0x004a8dd0` at PhysicsModule slot `0x3b0`. No exported name was established by the
targeted symbol scan. Setter `0x036b3440`, nested slot `0x88`, writes incoming
`s1` to state `+0x2c4` and `s0` to `+0x310`. The Physics update calls that slot at
`0x004a69fc`, using two outputs obtained from another object's virtual slot
`0x4d0`. That producer and the normalization setter's caller still require tracing.

An in-game comparison target (character/model and animation) has been requested
to guide a complete single-chain fixture. This is not a blocker for the remaining
static recovery. A complete chain and end-to-end accuracy remain unimplemented.

### Multi-frame integration reference

Rust now implements the final integration block and velocity reconstruction.
At `0x036933fc`–`0x0369344c`, the y displacement is replaced by the supplied
downward limit only if it is below that limit **and the limit is negative**.
Acceleration is multiplied by step twice, then by a per-axis scale; this term is
added to displacement, followed by external velocity times step, then position.
The implementation preserves those separate float32 operations.

A synthetic 128-frame fixture executes original blocks `0x03691c5c`–`0x03691cd0`,
`0x03693334`–`0x03693450`, and `0x0369668c`–`0x03696708` in sequence, carrying
history, position and velocity forward. It varies raw step, supplied acceleration,
external velocity and positive/negative downward limits. The optimized Rust
replay matches smoothed step, position and velocity bits at every frame; both
release replay tests pass. Generation lives in local
`swing-research/generate_integration_fixture.py`; the committed fixture is only
synthetic numeric input/output data, with its layout documented in the crate README.

This is an **unconstrained integration trajectory**, not a bone-chain fixture:
force construction, collision correction, angular/length constraints and pose
transforms are absent. Its benefit is validating arithmetic order and persistent
state together across frames rather than claiming game-equivalent chain motion.
The contact/friction and disabled-update branches of the new Rust velocity helper
still need their own port differential coverage; earlier ARM64/Python coverage
does not substitute for that Rust coverage.

### Angular geometry and original SDK math

The local SDK dump has now been decompressed and its segment hashes verified.
SDK SHA-256 is `8d20111b4f1dd9a301901ed9c2a0f31ce5678076f7b233bfb8bdbafe52f955f1`;
its text hash is `4a16c9c2e16fbaae2ef52387aee428957165495dd41994b1034b06bb3de97298`.
It remains outside the repository. Dynamic import relocations identify these
main-module stubs: `0x039bfe40` = `cosf`, `0x039bfe50` = `sinf`,
`0x039c1cd0` = `atan2f`, and `0x039bfec0` = `powf`.

The new committed `tools/swing-reference/oracle/angular_constraint.py` maps the
SDK separately, applies its relative relocations, resolves available SDK imports,
and connects those five math imports (including `sqrtf`) in the main image.
The angular block `0x036957f0`–`0x036959d8` executes successfully with the original
ARM64 math routines rather than Python/Windows replacements.

For a supplied local direction `(x,y,z)`, the recovered geometric structure of
this branch is:

```
theta = atan2(sqrt(max(1 - x*x, 0)), x)
perpendicular = sqrt(y*y + z*z)
if perpendicular > 0.00001:
    angle_z = theta * y / perpendicular
    angle_y = theta * z / perpendicular
    # Per-component powf attenuation occurs here; probes use zero coefficients.
    angle_z = bound_to_min_max(angle_z, minanglez, maxanglez)
    angle_y = bound_to_min_max(angle_y, minangley, maxangley)
    theta_limited = length((angle_z, angle_y))
    axis = (angle_z, angle_y) / theta_limited  # division bypassed if zero
    direction = (cos(theta_limited), sin(theta_limited)*axis.x,
                 sin(theta_limited)*axis.y)
```

This is a geometric description, not an instruction-equivalent implementation.
The executable computes perpendicular lengths with reciprocal-square-root
estimates and two refinement steps, and evaluates its own math library. Operation
order and singular cases must be preserved in a production port. The surrounding
direction-to-local-space conversion has not yet been mapped completely.
Segment flag bit 7 at `+0x168` bypasses this angular path in the preceding code.

All 261 controlled probes agree with the independent double-precision geometric
formula within `8.918847510530625e-8` absolute component error. This is a
**tolerance-based formula check**, not an exact-bit Rust validation. For example,
local `(0,1,0)` with maximum Z angle `0.5` becomes approximately
`(0.87758255,0.47942555,0)`; `(0,0,1)` with maximum Y angle `0.4` becomes
`(0.92106098,0,0.38941833)`. Thus generic Euler clamps would be an unjustified
substitution for this branch. Probe outputs and summary are stored locally as
`angular-probes.json` and `angular-probe-report.json`.

The ability to execute SDK math removes a limitation of the previous oracle and
can support larger original-code constraint fixtures. It does not finish the
remaining constraint branches, bone-space conversion, collision shapes, force
construction or the editor preview.

### Matrix writeback port

Controlled execution of `0x03696738`–`0x036968d8` identifies the quaternion-to-matrix
and composition formula. Quaternion storage is xyzw. At this block's entry, the
incoming matrix columns are in `q2`, `q3`, `q1`, `q0`, and the quaternion is loaded
from stack `+0x600` (previously copied from segment `+0x1a0`). The result's first
three columns are the incoming matrix multiplied by the quaternion rotation.
Its translation is the incoming matrix applied to `(length,0,0,1)`, where length
is loaded from stack `+0x5f0`. The new quaternion does not rotate that offset in
this block. The surrounding code must establish what that incoming matrix and
length represent; do not yet label them the editor's parent world transform.

The Rust `compose_writeback` implementation reproduces the diagonal and
off-diagonal calculation order and uses explicit `f32::mul_add` for ARM FMLA
operations in matrix composition. All 128 synthetic affine matrix cases match
the original executable's 16 output float32 values exactly in a release build.
The committed fixture contains only numeric inputs/outputs. Its generator lives
locally at `swing-research/generate_writeback_fixture.py`.

The oracle sets joint index zero and segment `+0x184` positive to enable the
write; it does not test gating or lookup behavior. Quaternions are normalized by
the fixture generator, not by the recovered block. All three release tests
(history, multi-frame integration, matrix writeback) pass. This ports the matrix
arithmetic, but not bone-hierarchy input selection or downstream propagation.

### Inter-segment writeback recurrence

Further tracing resolves propagation **within this segment writeback loop**.
The initial offset at stack `+0x5f0` is zero (`0x03696664`–`0x03696670`). After
each segment, `0x036968dc`–`0x036968e4` saves that segment's length from `+0xa0`
as the next offset. The loop back-edge at `0x03697158` enters `0x03696678`, which
moves the newly calculated matrix into the incoming matrix registers. This
recurrence occurs using calculated registers, rather than rereading the pose
buffer. It must not be implemented as independent rotations against unchanged
animated parent matrices.

`compose_chain_frames` reproduces this recurrence. The committed synthetic
fixture executes the actual original loop from `0x03696678` to `0x03697168` for
four segments in each of 64 cases. All 256 resulting segment matrices match the
Rust implementation bit-for-bit. The fixture sets raw step zero, debug off,
positive write-gate fields and identity joint-index mapping. It validates matrix
recurrence only, not a complete dynamic-chain update. All four release tests pass.

Two seed paths remain to be connected to editor skeleton semantics: state byte
`+0x31a` selects an indexed pose-buffer read (`0x03696580`–`0x036965c4`), otherwise
the code composes a matrix from stack inputs and first-segment `+0x190`
(`0x036965d0`–`0x03696630`). The mapping table is state `+0x40` with count `+0x48`.
The optional terminal-frame path starts at `0x03697178`: it may copy the final
matrix or translate it by the last segment length, depending on an owner flag.
Terminal write gating, the source of these seed inputs, and propagation to
non-swing descendants remain unverified.

### Direction-to-quaternion helper port

Helper `0x004b06e0`, called from the swing quaternion-building path at
`0x0369620c`, is now recovered and ported as `direction_quaternion`. For finite
normalized xyz inputs `a,b`, it computes `d=dot(a,b)` and `t=2*(d+1)`.
If `t > float32(0.000001)` and `abs(d-1) >= float32(0.000001)`, the result is
`(cross(a,b)/sqrt(t), sqrt(t)*0.5)`. Its cross-product subtraction uses fused
instructions, which the Rust implementation preserves. The nearly aligned
branch returns identity.

The opposite-direction branch is specialized. For exact positive or negative
unit Y input it returns `(1,0,0,0)`. Otherwise its axis is `cross(a,unitY)` without
normalization, and its scalar component is the SDK polynomial result
`-6.229854676575997e-8`. Thus this helper can return a non-unit quaternion even
for normalized inputs. A generic normalized shortest-arc implementation would
not preserve this intermediate behavior; normalization later in the caller must
be recovered separately. The fixed scalar is tied to this executable/SDK pair.

The oracle now resolves relevant SDK data imports as well as math functions.
Main import `0x052a8ae0` names `nn::util::Quaternion::ConstantIdentity`, and
`0x052a8a98` names `nn::util::Vector3f::ConstantUnitY`. Imports at `0x052a4740`
and `0x052a4748` name the SDK sine/cosine coefficient tables. This allows the
complete original helper, including its polynomial fallback, to execute.

All 389 fixture cases (five principal-direction probes, 128 random pairs,
128 antipodal pairs, and 128 identical pairs) match the Rust output bits exactly.
All five release tests pass. The fixture does not cover threshold neighborhoods,
nonunit/nonfinite inputs, or final rotation after the caller's additional
composition and normalization. The wider position-to-local-direction-to-final-
quaternion path remains incomplete.

### Quaternion composition order

The block `0x03696228`–`0x03696298` combines the newly constructed quaternion
from `q0` with the quaternion at segment `+0x30`. Table-index and arithmetic
inspection establishes the Hamilton-product order as **stored * constructed**,
not constructed * stored. The stored quaternion's full skeletal meaning remains
unresolved. Rust `compose_stored_quaternion` preserves the FMUL/FMLA/FMLS order,
including the fused final subtraction. All 256 finite synthetic cases match
the original block's output bits, and all six release tests pass.

The next instructions normalize the result with reciprocal-square-root estimates
and two refinements, then mask very small results and store at segment `+0x1a0`.
Later flag-controlled code may apply another rotation derived using `atan2f`
and helper `0x003d7950`. Neither that normalization nor the full subsequent
rotation has been ported by this composition change. Fixture generation lives
locally at `swing-research/generate_quaternion_composition.py`; the committed
fixture contains only synthetic numeric input/output data.

### ARM quaternion normalization port

The block `0x03696298`–`0x036962d4` is now ported with a numerical reconstruction
of ARM64 reciprocal-square-root estimation and refinement. A 512-entry table
samples the estimate at two exponent parities and 256 leading-mantissa values.
Exponent scaling of that table matched 8,192 random positive normal float32
inputs against the original FRSQRTE instruction. This is empirical validation,
not exhaustive proof over every bit pattern or FPCR mode.

Rust preserves the squared-norm reduction order, two rounded multiplies and
FRSQRTS refinement results, final component multiplication, and the below-threshold
zero mask. The fixture supplies a positive `1e-6` threshold; the caller's actual
threshold remains to be traced. All 1,024 finite quaternion cases match original
output bits, and all seven release tests pass. Zero and sufficiently small inputs
are included. Unsupported nonfinite/overflow/retained-subnormal cases return
`None` in the reference API rather than silently use a different formula.

The committed table and fixtures contain numeric samples only. Local generators
are `recover_rsqrt_estimate.py` and `generate_normalization_fixture.py`. This closes
the tested normalization arithmetic gap following quaternion composition, but
not the surrounding coordinate conversion, angular constraints, twist rotation,
force construction, remaining collisions, skeleton initialization or UI integration.

### Later X-twist construction and application

The call at `0x03696460` supplies helper `0x003d7950` with mode zero and an
angle vector `(angle,0,0)`. Controlled execution confirms an X-axis quaternion.
The helper normally supports six modes; only this bounded X-only call is ported.
For finite atan2-range inputs, half-angle reduction stays within the polynomial
interval. Rust reproduces the SDK sine/cosine coefficients and fused evaluation
order rather than calling host trigonometric functions. Its mode-zero composition
turns negative-zero sine into positive zero, which the fixture checks.

`x_twist_quaternion` matches all 256 original helper cases (including +/-pi,
positive/negative zero). `apply_x_twist` matches another 256 complete original
block cases from `0x03696448` to `0x036964ec`, including the helper call and bypass.
The multiplication is stored quaternion * twist, preserving fused arithmetic.
Bit 4 of segment byte `+0x169` bypasses this operation. There is no further
normalization within this block. All nine release tests pass.

This resolves bounded twist construction/application, not its full angle source.
The preceding block builds two transformed quantities and calls atan2f using
their z components at `0x03696438`–`0x03696444`. Their complete bone-space meaning,
and how preceding flags select this path, still require tracing. The broader
solver and editor preview remain incomplete.

### Twist angle input calculation

`0x036962e4`–`0x03696444` conjugates the quaternion at stack `+0x5f0`, builds its
rotation matrix, and transforms vectors read at source-record `+0x10` and `+0x20`.
Their transformed Z components become the first and second arguments to atan2f,
respectively. Rust `twist_angle_inputs` reproduces those two values with the
original float32 multiplication/addition order, including fused matrix-vector
operations. All 256 synthetic cases match the original argument bits exactly.

Fixture `twist_inputs.bin` contains normalized quaternion inputs, two arbitrary
xyz vectors with fourth component zero, and expected atan2 arguments. It does
not substitute host atan2 or claim final-angle bit equivalence. The original
block remains runnable with the SDK atan2 in the existing oracle. The local
generator is `generate_twist_inputs.py`.

This resolves the local twist-input arithmetic, not its skeleton linkage. Source
record `x26` is selected from the pointer array saved at stack `+0x520`, indexed
by the segment counter at `0x03694bd0`. The orientation at stack `+0x5f0` comes
from the preceding quaternion composition at `0x03694cf8`. Their full skeletal
meaning and initialization still require tracing. Previous references to an
unknown twist-angle source now concern this upstream selection, rather than
the conjugate-rotation and atan2-argument calculation itself.

### Twist source pose linkage

The pointer-array producer at `0x036947a8` reads a u32 from the chain metadata's
index buffer (`[x17]`) and stores `pose_buffer + index * 64` into the metadata's
pointer buffer at `+0x58`. The loop runs once per runtime segment. At
`0x03697250`, x17 is selected from state `+0xd40` using the chain index and
metadata stride. The pointer buffer is saved to stack `+0x520`, then its entries
are selected by segment at `0x03694bd0`. Thus the twist vectors at record
`+0x10/+0x20` are columns one and two (Y/Z axes) of the selected pose matrix.

This selection does not use the separate state `+0x40` index-remapping table.
That table is visibly used in the preceding seed selection at `0x0369725c`
and `0x03697288`. Applying it again to the twist indices would change the
observed behavior. How the metadata index buffer is originally populated still
needs tracing; this does not establish a direct mapping from editor bone indices.
The pointer buffer holds references into the pose buffer, not matrix snapshots,
so cross-chain write timing must be preserved when integrating the solver.

Local generator `generate_pose_twist_fixture.py` executes the original pointer
selection loop and then the original twist-input block with those pointers.
64 synthetic chains, each with four segments and eight possible pose matrices,
include reordered and repeated indices. Rust `pose_twist_angle_inputs` matches
all 256 resulting argument pairs bit-for-bit. The fixture uses affine matrix
columns with zero axis w components and arbitrary finite xyz entries; it does
not exercise the intervening solver, live aliasing, parent-seed branches, or
orientation construction. All eleven release tests pass. No complete preview
or claim of end-to-end game equivalence follows from these component checks.

### Constructor index provenance and preceding twist orientation

Constructor `0x03699410` collects bone records, reverses the collected pointer
list at `0x03699ae0`–`0x03699b18`, then builds segment data in that order.
At `0x0369a150`–`0x0369a16c`, each record's u32 ID at `+0x30` is looked up in
state `+0x40`, bounded by the count at `+0x48`. An out-of-range ID produces
`0xffffffff`; an in-range mapping value is retained unchanged, even if it is
that sentinel. The resulting u32 list is copied into chain metadata `+0x00`.
This closes the question of whether that list is already mapped: it is.

The preceding traversal at `0x03699acc` and `0x0369985c` uses another lookup at
state `+0x158` (count `+0x160`), checks its -1 sentinel and an object lifetime
token, fetches a record through owner `+0x48`, reads its `+0x34` relation,
then maps that relation through state `+0x40`. Traversal stops on -1, invalid
token, a negative mapped value, or a mapped value matching the boundary saved
at stack `+0x88`. Otherwise it obtains the next bone pointer from the model's
`+0x48` pointer array. The current record was appended before these checks;
the boundary-matching next record is not appended. This is consistent with an
end-to-ancestor walk excluding the boundary parent. Exact name resolution,
editor-to-runtime table construction, and malformed hierarchy behavior remain
unported; the relation's high-level interpretation has not been live-validated.

`chain_pose_indices` ports only the reversal and final bounded mapping.
`generate_chain_indices.py` executes those original blocks with synthetic record
addresses and maps, capturing 128 cases including invalid IDs and sentinel map
entries. All outputs match Rust exactly. It does not execute the hierarchy walk
or constructor allocation paths. Fixture `chain_indices.bin` has 16 little-endian
u32 words per row: four collected IDs, eight map entries, four outputs.

The earlier quaternion block `0x03694c48`–`0x03694cfc` constructs the orientation
saved at stack `+0x5f0` from working quaternion stack `+0x5c0` and segment `+0x30`.
It is working * segment, with the same operation order as
`compose_stored_quaternion(segment, working)`. Another 256 original-block cases
match that Rust function bit-for-bit. Local generator
`generate_twist_orientation.py` produces `twist_orientation.bin`: 12 f32 per row,
working xyzw, segment xyzw, expected xyzw. These inputs are arbitrary finite
quaternions; no normalization is added by this composition block.

Working-orientation lifetime is not a single immutable input: stack `+0x5c0`
is initialized by a matrix/quaternion calculation ending at `0x03694b2c`,
overwritten inside constraints at `0x036957d8`, and updated again at
`0x03696558`. The segment loop returns to `0x03694b50` at `0x0369657c`, so it
does not rerun the initial quaternion calculation for every segment. Its precise
recurrence and bypass paths remain to be ported. After the segment loop exits,
the seed selection and matrix writeback loop start at `0x03696580` onward.
Thus this path solves a chain before its matrix writeback; those two loops
must not be collapsed into independent per-bone updates.

Validation: twelve release tests passed after adding constructor conversion;
the subsequently added thirteenth test, preceding twist orientation, also passed.
The remaining work still includes initial/propagated frames, full force and
constraint scheduling, remaining collision branches, reset behavior, editor
integration, and whole-model comparisons against the game.

### Working orientation recurrence on the ordinary segment path

The saved quaternion permutations from `0x03694c48` feed the recurrence at
`0x036964ec`–`0x03696560`. Its result is previous working quaternion * solved
segment quaternion (`+0x1a0`), with the same fused operation order as
`compose_stored_quaternion(solved, working)`. It writes the result to stack
`+0x5c0` for the next segment. It also copies tip xyz from segment `+0x70` to
`+0xe20`, explicitly replacing w with positive zero.

At `0x036962d4`, a saved permutation is negated into q4. Segment byte `+0x169`
bit 2 jumps directly to `0x036964f0`, retaining that register. The non-bypass
route stores the same negated permutation at stack `+0x1d0` at `0x036962f0`,
then reloads it at `0x036964ec`. Consequently both paths use a negative final
cross-product contribution despite the recurrence's final FMLA instruction.
Reading that instruction in isolation would give the wrong multiplication.

`generate_orientation_recurrence.py` executes the original permutation setup,
both sign-handling routes, and recurrence, injecting a controlled solved
quaternion instead of executing the intervening constraints and twist.
256 cases match Rust exactly; tip storage also matches. Fixture
`orientation_recurrence.bin` rows contain a u32 bypass flag, then 20 f32 values:
working xyzw, solved xyzw, input tip xyzw, output working xyzw, stored tip xyzw.
The newly added fourteenth reference test passed. This is a bounded ordinary-path
check, not an execution of a whole segment or all alternate setup paths.

The short-segment branch at `0x03694bf8` falls through when the computed length
is below the constant at `0x04472918`. It assigns the imported identity quaternion
to segment `+0x1a0` and jumps to `0x03696560`, skipping both the working quaternion
write at `0x03696558` and tip-cache write at `0x0369655c`. Do not advance the
working quaternion unconditionally when assembling this path. NaN and threshold
boundary behavior of this branch have not been separately tested.

Still open: initial seed-matrix-to-quaternion conversion, the alternate setup
entered through `0x03694d48`, the meanings of its flags, and complete linked
force/constraint/collision execution. The verified recurrence closes one part
of propagation; it does not resolve all working-frame sources.

### Initial seed orientation conversion and recovered epsilon

`seed_orientation` now ports `0x03694870`–`0x03694b30` for finite seed matrix
axes with w=0 and nonzero normal squared lengths. Each axis is normalized
independently using reciprocal length (FSQRT followed by division and multiply).
This removes individual axis lengths; it does not orthogonalize a sheared matrix.
The four diagonal quaternion candidate values are formed in original fused order,
and comparisons choose the later candidate on equality (X, then Y, Z, W).
The selected candidate is normalized twice with the ARM reciprocal-square-root
estimate and refinement sequence. The first pass masks zero norm; the second
uses the quaternion epsilon. The port rejects unsupported axes instead of
claiming the game's degenerate/nonfinite behavior.

Local generator `generate_seed_orientation.py` executes the original conversion
with the first-axis length supplied as the preceding block would compute it.
512 cases include identity, the three coordinate half-turns, cyclic rotations
with tied candidates, and random finite axes with unequal lengths and shear.
All final quaternion bits match Rust. `seed_orientation.bin` contains 20 f32
values per row: three vec4 axes, selected unnormalized candidate, final quaternion.
The test checks final output; the intermediate candidate is retained for diagnosis.
This closes the arithmetic conversion gap, not selection of the correct parent
matrix or all alternate segment setup paths.

The previously unknown cutoff at stack `+0x450` is traced to main import slot
`0x052a8a90`: SDK symbol `_ZN2nn4util6detail22FloatQuaternionEpsilonE`.
At `0x03692bcc` the update loads that pointer, broadcasts its value at
`0x03692c18`, and saves it at `0x03692c30`. In the extracted SDK, the symbol is
at offset `0x00a8d5c4`, size four, with bits `0x3727c5ac`
(9.999999747378752e-6). Rust exposes it as `QUATERNION_EPSILON`; the seed fixture
uses these recovered bytes. Earlier normalization fixtures used an explicitly
injected 1e-6 threshold and remain valid arithmetic tests, but that injected
value was not the game caller's default. This finding resolves that distinction.

All fifteen release tests pass. The initial conversion and ordinary recurrence
are now independently verified. Full pose selection, alternate paths, force and
collision scheduling, resets, and end-to-end editor/game validation remain open.

### Alternate setup: indexed pose conversion

`0x03694d48` reads the segment's entry from the same pose-pointer array at stack
`+0x520`. Unlike ordinary-path orientation composition, it loads all four
columns of that pose matrix, normalizes the three axes independently, and
performs the same candidate selection and double quaternion normalization as
the initial seed conversion. Rust `seed_orientation` also matches this separate
instruction sequence exactly for 256 finite synthetic cases. The original block
leaves the second-pass threshold mask in q7 and quaternion in q6; application
of that mask is deferred until `0x03694fcc`.

Local `generate_alternate_orientation.py` executes `0x03694d48`–`0x03694f24`
with four pose matrices and a randomized pointer list, selecting different
segment slots. The fixture retains the selected input matrix, masked output
quaternion, and saved translation. `alternate_orientation.bin` has 24 f32 per
row: column-major matrix (16), quaternion (4), saved translation (4).
The new sixteenth test verifies the quaternion and unchanged translation bits.
This stops before collision dispatch and does not validate the whole alternate
segment path or its final orientation output.

Stack `+0x5f0` has different meanings on these paths: the ordinary path stores a
quaternion at `0x03694cf8`, while the alternate path stores the pose translation
column at `0x03694da8`. At `0x03694f70`–`0x03694f84`, that translation is copied
with w replaced from stack `+0x4f0`. It is then consumed by the later coordinate
conversion. Do not model this reused stack location as one persistent quaternion.

The alternate path is entered when chain byte `+0xb0` is nonzero (the branch
at `0x03694b68` bypasses it when zero), with several preceding scalar branches
converging at `0x03694d48`. Constructor `0x0369b1e0` initializes that byte to zero;
its later setter and user-facing meaning remain unidentified. Before the later
conversion, segment byte `+0x169` bit 3 suppresses the helper at `0x0369dd60`;
otherwise segment ground byte `+0x140` OR chain byte `+0x8e` enables that call.
These are assembly-traced gates, not yet a full runtime test of their effects.

The subsequent block `0x03695248` onward computes matrix cofactors and a
determinant reciprocal using FRECPE plus two FRECPS refinements, masks a zero
determinant, and transforms the saved translation. That arithmetic remains
unported; replacing it with host matrix inversion would not establish bit
equivalence. It feeds further stored-position and rotation calculations before
the paths rejoin. Thus the alternate pose extraction is resolved, while its
coordinate conversion and final blending are still active research targets.

### Wind enable control and preview environment scope

The user clarified the intended interface: load swing.prc first, open Preview,
load model/animations, and choose stage environments with their wind behavior.
The confirmed target remains this workspace. See `swing-preview-design.md` for
the document/session/environment integration requirements. Existing stage
lighting controls provide visual assets, not verified physics inputs.

Main export `PhysicsModule__set_swing_wind_impl` at `0x0209f900` dispatches
PhysicsModule vtable slot `+0xc8` with the boolean masked to one bit. The concrete
target is `0x004a6c90`. It does nothing when module byte `+0xc1` is nonzero, or
when the requested bit equals byte `+0xc0`. Otherwise, if the nested owner exists,
enable dispatches nested vtable slot `+0x1c8` (`0x036b4f70`), and disable dispatches
`+0x1d0` (`0x036b5160`). It also calls another module's slot `+0x158` before
storing the new byte at `+0xc0`; that additional effect remains unidentified.

The nested methods iterate chains and segments. Enable clears word bit `0x100`
at segment `+0x168`; disable sets it. This is byte `+0x169` bit 0, not bit 2
(twist bypass) or bit 4 (later twist application bypass). The instruction trace
establishes this flag as wind-disable state. It is separate from PRC windaffect
and the externally supplied wind. The unrolled setter loops were inspected
statically; no new end-to-end wind behavior test is claimed.

Stage wind sources, magnitude/coordinate conventions, time-varying wind areas,
the segment force consumer, and the additional module callback still need
tracing. No named stage preset or guessed force has been added to the UI.

### Usage-limited wind follow-up: narrowed producer search

The user requested a focused investigation with roughly 15% usage remaining.
This pass inspected the integration consumer rather than beginning a broad
stage-data search. No new numerical equivalence claim or test was added.

At `0x03693438`–`0x03693444`, the update reads segment `+0x150`, multiplies it by
the effective timestep at stack `+0x3d0`, and adds it to displacement before
position accumulation. This is the previously ported external-velocity input.
The nearby branch at `0x03693358` tests byte `+0x169` bit 1 for resistance
bypass, not bit 0 for wind disable. The integration block does not itself
establish whether `+0x150` contains wind, other motion, or a combined input.

Direct aligned scalar LDR searches for `+0x13c` found no such consumer in the
main swing update. A local disassembly scan from `0x03690000` to `0x036c0000`
also found no literal `#0x13c` access. This is only a search limitation: vector,
paired, copied, or rebased accesses can still consume windaffect.

Stores to `+0x150` at `0x036b3234`, `0x036b3354`, and `0x036b4acc` were inspected.
They preserve an existing vector while copying parameter records (and force its
w component to zero), so these stores alone are not evidence of wind production.
The initializer at `0x0369d160` also writes that field. Resume by locating actual
producers, including stores through adjusted pointers, and by tracing the
additional callback in `0x004a6c90`. Do not reinterpret resistance bit 1 as wind
disable bit 0, or assign stage wind units from this displacement equation alone.

Checkpoint: sixteen reference tests previously passed; this pass changed only
research notes. Stage presets and complete simulated playback remain unimplemented.

### Wind follow-up: linked-module dispatch and executed flag loops

On 2026-09-08, the additional dispatch in `0x004a6c90` was narrowed to
LinkModule: it loads accessor `+0xd0`. Named LinkModule export wrappers use
that same accessor offset. In contrast, named AreaModule wind exports at
`0x01fcc200`–`0x01fcc22c` load accessor `+0xc0`; erase-wind uses virtual slot
`+0x140`, add-wind-area-2nd uses `+0x158`, and its radial variant uses `+0x160`.
Do not confuse matching virtual slot numbers on different module types.
No named LinkModule export inspected resolves its `+0x158` slot. Propagation
of the toggle to linked objects is a plausible interpretation, not a verified
effect or a stage-wind producer.

Local `verify_wind_flag_loops.py` executes original per-chain loops
`0x036b5068`–`0x036b514c` (enable) and `0x036b5258`–`0x036b533c` (disable).
288 cases cover zero through eight segments, both toggle values, and sixteen
random 32-bit initial flag sets per count/toggle. This exercises empty, scalar,
unrolled, and remainder paths. Every segment matches clear/set bit `0x100`, with
all other bits retained. The local report is
`analysis-13.0.4/wind-flag-loop-verification.json`. The test injects a valid chain
directly; it does not execute outer object validation, LinkModule dispatch, or
any physical wind response. The sixteen committed Rust reference tests are
unchanged; this is an additional local original-code verification.

Targeted scans for immediate bit-8 branches and bit-0 tests near direct segment
flag loads did not establish the consumer. Lack of a match is not evidence that
wind is unused: flags may be copied, rebased, or consumed by another callback.
Next productive targets remain the concrete LinkModule slot and the producer
of per-segment external motion; stage force units and formulas remain unresolved.

### Linked wind callback candidate and local dispatch verification

Located function `0x004806f0`, referenced by vtable `0x04f6f6d8` slot `+0x158`.
Its table-reset destructor at `0x0047d0d0` writes that vtable pointer. A second
reference to the function at `0x03a43ea8` is relocation metadata, not another
runtime vtable. The function's slot and behavior strongly match the LinkModule
callback invoked by `0x004a6c90`; the live object's vtable has not been captured,
so this connection remains a statically identified candidate.

The function checks its count at `+0x30`, walks the linked list at `+0x20`,
masks the requested boolean, and queries each entry object's virtual slot
`+0x3c8` for eligibility. It resolves link records with stride `0x68` and includes
object validation/lookups. At `0x00480834` it compares the record-associated
accessor's ID at `+8` with its owner's accessor ID at `+8`. If they match, it
loads the entry target's accessor, obtains PhysicsModule at `+0x80`, and calls
that module's `+0xc8` wind-toggle slot with the requested boolean. Thus the
identified function propagates the toggle; it does not compute a wind force.

Local `verify_linked_wind_dispatch.py` executes `0x00480834`–`0x00480870` with
synthetic records/accessors and a recording callback. All 64 cases passed:
32 matching IDs dispatch the exact boolean to the expected PhysicsModule;
32 mismatches skip dispatch. Both boolean values are covered. The report is
`analysis-13.0.4/linked-wind-dispatch-verification.json`. The outer eligibility,
linked-list traversal, lookup failure behavior, recursive propagation and actual
target physics effect are excluded. No new Rust test or solver code was added.

This narrows the ancillary callback to linked-object propagation with strong
static evidence and a verified local dispatch block. It does not identify the
stage force source. Resume force research separately from the toggle propagation
path; do not use this callback as an environmental wind sampler.

### Additional wind-state writer in bulk segment settings

Adjusted-pointer searches found `0x036b604c`–`0x036b6114`, a bulk settings flag
writer reached after decoded parameter handling. It is another writer of the
wind-disable mask, separate from the explicit PhysicsModule wind toggle. Its
upstream trigger and high-level setting names have not been identified; do not
label it an animation event without further evidence.

When the control byte at `[stack +0x58 pointer]+0xe0` is nonzero, seven decoded
integer settings independently set masks when zero, or clear them when nonzero:
stack +0x34 -> 0x1; +0x30 -> 0x6; +0x24 -> 0x8; +0x14 -> 0x30;
+0x2c -> 0x80; +0x28 -> 0x100 (wind); +0x20 -> 0x200 (resistance).
When that control byte is zero, the flag word is ANDed with `0xfffffc40`.
That clears these seven masks while preserving bit 6 and bits 10 upward.

Local `verify_segment_feature_flags.py` executes the original writer with all
128 boolean setting combinations under each control-byte state, using random
initial flags. All 256 cases match the above mask behavior. The saved report is
`analysis-13.0.4/segment-feature-flags-verification.json`. Parser behavior, control
source, scheduling relative to the explicit toggle, and resulting physics are
not covered. This establishes that correct runtime wind state requires tracing
multiple state writers and their order, rather than only mirroring one API call.

For the unresolved external-motion producer, a full text-section scan recorded
88 non-stack direct STR-Q +0x150 candidates with nearby instructions in
`analysis-13.0.4/external-vector-store-candidates.txt`. Most are not yet classified;
matching an offset alone does not identify a swing record. This inventory also
does not cover paired, scalar, indirect or rebased writes. The actual wind-force
producer and stage environmental inputs remain unresolved. No editor solver
code or committed Rust tests changed in this pass.

### Capsule degeneracies: discovered and fixed false contacts

The external-motion write inventory remains ambiguous; the initializer reads
runtime `+0x150` from its input record `+0x90`, and the previously identified
parameter-copy methods preserve it. This pass pivoted to a bounded unresolved
collision gap instead of claiming an unproved wind producer.

Local `generate_capsule_edge_cases.py` executes original type-one collision
`0x0369d270` with 512 cases: 64 each for a zero-length swing segment, zero-length
collider, both zero, parallel segments, antiparallel segments, coincident segments,
near-parallel segments and very short swing segments. Integer-coordinate exact
degeneracies deliberately produce zero denominators. Hit counts by category
were 0, 0, 0, 0, 0, 0, 21, 22. These counts describe this fixture, not all
floating-point representations of mathematically parallel geometry.

The initial Rust comparison failed on case zero: it reported a contact where
original instructions reported none. ARM FMIN in the fraction clamps propagates
NaN, whereas Rust f32::min returns the other numeric operand. The reference
clamp therefore incorrectly replaced a generated NaN with an endpoint fraction.
`clamp_fraction` now handles generated NaN explicitly with the observed default
quiet-NaN bits `0x7fc00000`, retaining the existing finite clamp behavior. The
collision then returns no correction, matching original execution. Arbitrary
nonfinite input payloads and alternative FPCR settings are not covered.

Fixture `capsule_edges.bin` contains 512 rows of 22 little-endian f32 values:
start/end/collider-start/collider-end xyz (12), root/tip radii, scale, collider
radii (5), hit flag (1), fraction (1), zero-initialized correction xyz (3).
The new Rust test checks the hit flag, exact fraction bits including NaN, and
correction bits for hits. All 512 cases pass after the fix. A full release suite
passed with seventeen tests during this pass; after narrowing the clamp change
to NaN handling, the edge test and all 8,192 prior optimized-Rust/original-code
collision/resistance comparisons passed again. The earlier nondegenerate-only
capsule limitation is now expanded by these explicit edge fixtures.

Do not multiply the returned NaN fraction into chain corrections on a miss.
The caller must first honor the no-contact result, as the game does. This fix is
in the standalone reference crate; the editor still has no complete swing solver.

### Alternate inverse: determinant reciprocal recovered

Recovered `0x03695380`–`0x0369539c`: FRECPE supplies a reciprocal estimate,
followed by two FRECPS/F MUL refinement pairs. Rust `reciprocal_arm` reproduces
the numeric estimate lookup, exponent/sign handling, fused `2 - estimate*value`
corrections, and rounded multiplication after each correction. This is the
determinant reciprocal substep, not a complete matrix inverse.

Local `recover_reciprocal.py` captured a 256-entry numeric estimate table at
exponent 127 and verified mantissa-index/exponent/sign reconstruction against
8,192 original-instruction inputs with exponent fields 2 through 252, both
signs. The lookup uses the top eight fraction bits. It also captured 1,024
original refined outputs in `reciprocal.bin`; all match the Rust implementation
bit-for-bit. Each row contains input bits, initial estimate bits, and refined
output bits (three little-endian u32 values). The committed table contains
numeric samples only. The new eighteenth reference test passed.

Zero, subnormal, nonfinite, exponent fields 1/253/254 and alternate FPCR behavior
are outside this function's accepted domain. It returns None for those inputs;
the original surrounding inverse's zero-determinant mask still requires full
block verification. Do not turn None into a fabricated identity inverse.
Remaining inverse work is the cofactor/determinant assembly, final masked
inverse columns, and translation conversion, followed by the alternate blend.

### Alternate inverse-column application and position blend

`alternate_position_from_cofactors` now ports the continuous block
`0x03695380`–`0x0369548c`, with precomputed cofactor columns and determinant as
controlled inputs. It executes the recovered reciprocal, scales inverse columns,
applies the zero-determinant mask, converts position xyz, and blends with the
incoming target vector. The result is stored at segment `+0x190`, with w zero.

For each axis, position conversion uses separately rounded products and sums:
xy = position.x * column0 + position.y * column1;
xyz = position.z * column2 + xy; converted = column3 + xyz.
The output is target * weight + (1 - weight) * converted, without a weight clamp
in this block. These additions are not fused. The weight arrives from stack
`+0x5b0`; its complete selection logic remains separate.

When determinant is positive or negative zero, original reciprocal arithmetic
produces unusable intermediate values but the explicit mask zeroes the inverse
columns before position conversion. Rust implements that observed masked result
directly. It must not substitute identity. Nonfinite cofactors/positions/weights
and nonzero determinant classes outside `reciprocal_arm` remain unsupported.

Local `generate_inverse_position.py` captures 512 original-code cases, including
both signed zero determinants, positive/negative determinants, weight zero/one,
and weights between -1 and 2. All final xyz bits and zero w padding match.
`inverse_position.bin` rows contain 28 f32 values: determinant, four cofactor
columns (16), position xyz, target xyz, weight, and expected output xyzw.
The nineteenth reference test passed. Inputs deliberately control the matrix
cofactors, so this does not prove the preceding cofactor or determinant assembly.
That assembly, real bone-matrix linkage, weight selection, and the following
rotation calculation remain necessary before this is a complete alternate path.

### Alternate blend weight selection

`alternate_blend_weight` ports the three branches from `0x03694b6c` to the
alternate setup entry `0x03694d48`. Current is s9 (previously loaded from state
`+0xce8`); total is stack `+0x20c` (loaded from state `+0xcf0`). Segment fields
`+0x180`, `+0x170`, `+0x174` are initial, held, and final weights respectively;
`+0x178` and `+0x17c` serve as entry and exit durations in the arithmetic.
These descriptive names do not yet establish animation units or parser labels.

If entry_duration > current, output is initial - clamp(current /
(entry_duration + 0), 0, 1) * (initial - held). Otherwise, let exit_start =
total - exit_duration. Only when exit_start > 0 and current > exit_start does
the exit branch run: held - clamp((current - exit_start) / exit_duration,
0, 1) * (held - final). All other cases return held. These operations use
separate multiplication/subtraction, not a fused lerp. Interpolation fractions
are clamped, but final weights are not. The exact comparisons matter at equality
and when exit_start is zero or negative.

Local `generate_blend_weight.py` executes the original branch sequence for 512
finite cases: 128 entry, 199 held, 185 exit. Includes current equal to entry end
or exit start, zero durations, exit duration equal to total, and weights outside
0..1. All output bits match Rust. `blend_weight.bin` rows contain eight f32:
current, total, initial, held, final, entry duration, exit duration, expected.
The new twentieth reference test passed. Nonfinite inputs and extreme finite
overflow cases are not claimed as covered. Chain `+0xb0` enabling this path,
upstream timing and parameter writes, and their high-level meanings remain open.
This closes local weight selection; full cofactor assembly and the subsequent
rotation block are still needed for the complete alternate update.

### Blend-state writers and sequential verification

Nested vtable `0x05239fa8` slot `+0x118` targets `0x036b3c30`. It receives s0,
stores it in object `+0x130`, resolves the swing component, copies state `+0xce8`
to previous-value field `+0xcec`, writes s0 to `+0xce8`, and copies object
`+0x134` to state `+0xcf0`. It also writes s0 to `[object+0x158]+0xc0`.
The caller and units of these values remain unverified; this identifies the
timing writer without asserting that the units are animation frames.

The settings writer at `0x036b6ce8`–`0x036b6d0c` fetches the segment through
an indexed 64-byte record. It copies old segment `+0x174` into `+0x180` before
replacing held/final/entry-duration/exit-duration fields with s1/s2/s3/s4. It
also records the index at `+0x16c`. Thus a new curve's initial value is the
previous configured final value, not a sample of its previous curve.

`AlternateBlendState` ports the five blend fields and this update rule, with
no guessed default initialization. Local `generate_blend_state.py` executes
128 successive original settings updates followed by original weight selection.
Starting from an explicitly injected final value 0.25, all five stored fields
and resulting weights match Rust bit-for-bit across the sequence. This is the
twenty-first reference test. `blend_state.bin` rows contain 12 f32: new held,
new final, entry duration, exit duration, current, total, then stored held,
final, entry duration, exit duration, initial, and expected weight.

The parser lookup block uses hashes `0x0fb54bdfa5`, `0x0e3247b29b`,
`0x0a1ccea978`, `0x0a18c3a29f`; their labels and precise assignment to inputs
have not yet been resolved. Initial settings, timing caller, and chain enable
state still need tracing. No complete alternate solver or visual preview is
claimed by this state-transition test.

### Blend labels and animation-frame caller linkage

Hash40 recomputation found exact matches for candidate labels `blend_rate`
(`0x0a18c3a29f`) and `final_rate` (`0x0a1ccea978`). The parser compares those
hashes through x13 and x12 respectively, then reads s1 and s2, which the settings
writer assigns to held and final weights. These are strongly supported label
candidates, not recovered plaintext strings; hash collisions are theoretically
possible. The two duration labels remain unidentified.

The timing caller is now traced through `0x004a9d9c`–`0x004a9e80`: PhysicsModule
obtains its nested swing object through `+0x20` then `+0x68`, and obtains
MotionModule from accessor `+0x88`. On the normal branch it calls MotionModule
slot `+0x180`, converts the returned unsigned integer to float, then calls
MotionModule slot `+0x160`. Named exports `MotionModule__end_frame_impl` and
`MotionModule__frame_impl` independently identify these exact slots and accessor.
The caller sends end_frame to nested swing slot `+0x120` and frame to `+0x118`.
The latter is the already traced timing setter that updates state `+0xce8`
(current) and `+0xcf0` (total copied from object `+0x134`). Thus those blend
curve inputs are animation-frame values, not elapsed wall-clock seconds.

MotionModule predicate slot `+0x1d8` selects a branch supplying zero for both
values; its meaning remains unidentified. Eligibility also depends on module
byte `+0xcc` and MotionModule slots `+0x4b0/+0x4b8`. At `0x004a6a3c` onward,
another update path obtains frame or zero with the same predicate and calls
the nested `+0x118` setter. Complete event/update ordering remains unverified.

This is static caller/dataflow evidence, not a new numerical fixture. Existing
blend arithmetic and state-transition tests remain applicable. Preview playback
must supply animation position to this curve independently of the swing
integration timestep. Duration labels, initial states, and the zeroing predicate
still require tracing.

### 2026-09-08: alternate seed inverse assembled and connected

Recovered the cofactor assembly at `0x3695248..0x3695380`, including the seed-matrix lane preparation at `0x3694870..0x3694b50`. The preparation transposes and duplicates the original matrix columns; it does not substitute the normalized orientation used by the separate quaternion conversion. The inverse therefore retains scale/shear information. Cofactor signs are `(1,-1,1,-1)` and `(-1,1,-1,1)`. Determinant reduction is `(p2+p0)+(p3+p1)`. Individual products/subtractions and fused multiply-add/subtract boundaries are preserved in Rust.

Added `alternate_matrix_cofactors` and connected it to the previously recovered reciprocal, zero-determinant mask, position conversion and blend through `alternate_position`. This removes the requirement for callers to manufacture precomputed cofactors.

Validation: 512 original-instruction cofactor/determinant cases and a separate 512 combined matrix-to-position cases match every output bit. Each set includes 256 affine matrices and 256 general matrices; randomized entries cover scale/shear. Combined cases include weights 0, 1 and outside [0,1]. Original seed preparation and cofactor instructions execute in Unicorn; combined captures then execute `0x3695380..0x369548c` with injected position, target and weight. This is a connected arithmetic-block comparison, not a complete alternate segment or chain execution. The earlier zero-determinant fixtures remain separate; extreme overflow/subnormal behavior remains outside the supported reciprocal domain.

Local generators: `swing-research/generate_matrix_cofactors.py` and `generate_matrix_position.py`; numeric fixtures and Rust tests live in `tools/swing-reference/tests`. No executable game bytes were added to the repository. Full release test suite rerun: all 23 integration tests passed.

Remaining alternate-path gaps include target/rotation construction, the source and lifecycle of chain+0xb0, and complete caller state/order. Remaining global gaps (wind/forces, other collider types, reset and full-chain validation, editor integration and verified stage environments) are not resolved by this result.

### 2026-09-08: alternate rotation interpolation and weight recovered

The alternate path calls `0x26b2010` at `0x3695620`, then stores its quaternion output at segment+0x1a0. Recovered this complete helper for finite inputs with absolute dot <=1 and tested interpolation/extrapolation weights in [-0.5,1.5]. The helper performs shortest-rotation spherical interpolation: ordered dot `(zproduct+xproduct)+(wproduct+yproduct)`, sign adjustment of the second input for negative dot, approximation of acos via an atan polynomial, and sine-based weights. It switches to linear weights when absolute dot is strictly greater than `1 - SDK FloatQuaternionEpsilon` (epsilon bits 0x3727c5ac). It does not normalize the result. Scalar and SIMD polynomial paths have different fused-operation boundaries, which are retained in the Rust port.

Added `alternate_rotation_blend`. Compared 1024 complete original helper executions against Rust, all output bits identical. Fixtures cover random unit quaternions, identical/opposite quaternion representations, zero dot, values on either side of the acos branch and near-linear region, and weights 0, 1, 0.2, 0.8, -0.5, 1.5. Constants/imports resolve from the local SDK; host trig functions do not replace original executable operations. This is not exhaustive coverage of neighboring float values, nonfinite inputs, subnormals or dot values exceeding 1 after rounding. The port rejects unsupported input domains.

The caller does NOT reuse the position interpolation weight directly. At `0x369560c..0x3695618`, it computes `(weight * 1.25) / (weight + 0.25)` before calling the rotation helper. Thus weight 0.5 produces approximately 0.8333333 for rotation, while position retains 0.5. Added `alternate_rotation_weight`, validated bit for bit against 256 original arithmetic cases in [0,1]. Extrapolated caller weights and its singularity at -0.25 are not covered by this wrapper.

Local generators: `generate_rotation_blend.py` (reuses SDK mapping from `probe_slerp_constants.py` / angular oracle setup) and `generate_rotation_weight.py`. Numeric fixtures and tests are in `tools/swing-reference/tests`. Full release suite rerun: all 25 integration tests pass.

Still missing before this is a complete alternate segment: recover and connect the caller's two input quaternion constructions (`0x369548c..0x369560c`, including the chain+0xb4 angle's source), branch activation/lifecycle, and caller state. A verified interpolation helper does not establish full-frame correctness. Wind, other collision types, reset/scheduling, full-character validation, stage environments and editor integration remain outstanding.

### 2026-09-08: alternate target phase rotation and phase update tail

Recovered the second quaternion passed to the alternate rotation interpolation helper. Chain+0xb4 supplies a phase, multiplied by the main constant pi at 0x4470d10. The code then doubles and halves the result before range reduction; these operations are retained. SIMD sine/cosine approximations construct `[0*sin, 0*sin, sin, cos]`, with mask `(0,0,1,0)` at 0x44646b0. This is a Z-axis quaternion corresponding geometrically to a full rotation of phase*2*pi, with original rounding and signed-zero behavior. Added `alternate_phase_rotation` for phases in [-1,1]. All 512 original-instruction target captures match bit for bit, including quarter turns, endpoints, negative phases and random phases. Oracle executes 0x369548c..0x3695620 with the cached SDK polynomial constants and a controlled working orientation; it compares Q1 (the target), not the still-unrecovered Q0 source construction.

Found the phase update tail at 0x36936bc..0x3693700. It clamps the already-assembled input rate to [-1.25,1.25], stores that rate at chain+0xb8, advances phase by rate times the effective step from stack+0x550, adds 1, then calls original SDK `modff` (main import 0x52a0298 via stub 0x39c1de0). The returned signed fractional part becomes chain+0xb4. This is not an unconditional positive modulo. Added `advance_alternate_phase`; 512 original ARM+SDK cases match phase and stored rate bit for bit, including positive/negative boundary crossings. Constructor 0x369b1e4 clears the paired +0xb4/+0xb8 fields, but full initialization/reset and branch lifecycle remain unverified.

Input rate provenance remains incomplete: immediately before the recovered tail, the caller adds the Z component of a transformed vector to s0 (0x36936b4..0x36936b8). Do not label this definitively wind, angular velocity or an animation parameter without completing that trace. The step wrapper accepts the already-assembled rate and does not implement that upstream motion calculation.

Local generators: `generate_phase_rotation.py`, `generate_phase_step.py`. Numeric fixtures and corresponding Rust tests live in tools/swing-reference/tests. Full release suite rerun: all 27 integration tests pass. This resolves the target quaternion construction and phase update tail, not a complete alternate segment, chain or rendered simulation. The first quaternion's relative-orientation construction, rate producer and broader unresolved solver/integration tasks remain.

### 2026-09-09: phase motion gate and unclamped continuation branch

Traced the producer back to the freshly integrated segment positions. At 0x3693450, a BYTE load tests chain+0xb0 (do not treat this field as a pointer). If enabled, 0x3693458..0x3693484 computes current tip minus root, measures its length, loads segment rest length (+0xa0) and the existing chain rate (+0xb8).

If rest length >= current length, execution jumps directly to 0x36936d4. It advances and wraps the phase with the existing rate, bypassing BOTH damping and the [-1.25,1.25] clamp. The earlier `advance_alternate_phase` function only describes the other branch's tail and must not be applied unconditionally.

If stretched, the existing rate is multiplied by float bits 0x3f733333 (approximately 0.95), and the current displacement is divided by its length. Subsequent instructions read previous tip (+0xe30) minus current root (+0x60), normalize it with ARM reciprocal-square-root refinement, and form a direction comparison plus a cached-frame conversion. Its transformed Z component is added to the damped rate before the previously recovered clamp. The complete cached-frame conversion and exact geometric sign/order are still unresolved; do not substitute a guessed angle or cross product.

Added `alternate_phase_motion`, with explicit `Advanced` and `Stretched` outcomes. `Advanced` implements the complete unstretched continuation; `Stretched` supplies only the recovered decayed rate and normalized current direction, deliberately stopping before the missing adjustment. Caller must check the chain enable byte first. The finite xyz/w=0 domain is explicit.

Validation: 768 original instruction cases cover stretched, equal/near-equal and shorter configurations, including stored rates outside the clamp interval. Both branch selection and corresponding phase/rate or rate/direction match bit for bit. Original unstretched captures execute through the actual SDK modff call; stretched captures stop at 0x369349c. Local generator: `generate_phase_motion.py`; numeric fixture/test: tools/swing-reference/tests/phase_motion.*. This closes the unstretched continuation path but is not a full solver validation.

### 2026-09-09: stretched direction adjustment connected

Recovered the stretched rate producer at 0x3693498..0x36936b8. Current direction is (tip-root)/length using FSQRT and division. Previous direction is (previous tip at segment+0xe30 minus CURRENT root at +0x60), normalized with the original reciprocal-square-root estimate and two refinements; exactly zero squared length is masked to zero. The comparison is previous_direction CROSS current_direction, with separate first multiplication and fused subtraction. This is a cross-product component (geometrically sine-related), not an atan2 angle.

The comparison is transformed as a vector by the inverse selected frame (no translation addition). Its local Z component is added to the previous rate multiplied by float 0x3f733333. The resulting rate then follows the recovered clamp, phase advance and signed modff wrap. Inverse cofactors, determinant and reciprocal reuse the previously validated primitives with the original fused vector transform order.

Resolved matrix-cache layout by tracing the source loads at 0x3692f0c / 0x3692f18 and stores at 0x3692f6c..0x3692f98. Standard input columns map to stack offsets [0x5e0,0x5f0,0x5d0,0x600]. The unusual offset order must not be interpreted as a gameplay axis swap. Initial exploratory fixture ordering was corrected before the final comparison; the public function accepts standard matrix columns.

Added `advance_stretched_phase` and connected the branch gate, unstretched continuation and stretched update as `update_alternate_phase`. The caller still supplies the selected frame, integrated positions, previous tip, rest length, previous phase/rate and effective step, and must check chain enable. No complete main-update scheduling or frame selection is claimed.

Validation: 512 original instruction captures, executing cached-frame preparation 0x3693220..0x369330c followed by phase calculation 0x3693458..0x3693700, including original SDK modff. The connected Rust update matches both output phase and rate bit for bit. Cases include identity and random affine scale/shear frames, a zero previous displacement, a singular frame, and coincident previous/current tip directions. Oracle skips the earlier position integration and injects those position inputs. Tested finite normal domain only; subnormal, overflow and nonfinite behavior is not fully covered. Local generator: generate_stretched_phase.py; final numeric fixture/test: tools/swing-reference/tests/stretched_phase.*.

Full release suite passes all 29 integration tests. This resolves the previously missing stretched rate adjustment and connects the phase update from supplied inputs. Remaining work includes full frame selection and update ordering, alternate blend's first input rotation, other constraints/collision types, wind, full-chain validation and editor/environment integration.

### 2026-09-09: alternate relative orientation and connected rotation blend

Recovered the first quaternion input to the alternate blend. The working orientation loaded from stack+0x5c0 is inverted by conjugation and division by its ordered squared norm using FRECPE and two FRECPS refinements. Zero norm selects the conjugated input without reciprocal multiplication. The caller then composes inverse(working) * pose, preserving the previously recovered Hamilton product's operation boundaries. The pose input is the already-constructed quaternion carried in Q3; this test injects that quaternion rather than executing its upstream model-pose construction.

Added `alternate_relative_rotation`, verified against 512 executions of the caller through 0x3695620. Inputs include random non-unit quaternions and a zero working quaternion. The oracle initializes the actual shuffle masks and SDK coefficient caches used by the original caller. Every result bit matches.

Connected this to the recovered Z-axis phase target, nonlinear weight adjustment and spherical blend as `alternate_rotation`. A separate 512-case fixture executes original caller instructions 0x369548c..0x3695624, including the complete original helper at 0x26b2010, and compares the final rotation output. All bits match. Cases use normalized random working/pose quaternions, phase in [-1,1] including special phase values, and position-blend weights 0, 0.5, 1. This is a connected caller/helper arithmetic check, not an entire segment execution: initial Q3, working rotation, phase, weight and cached constants are injected. Original game/SDK instructions supply expected outputs.

Local generators: generate_relative_rotation.py and generate_alternate_rotation.py, reusing phase-rotation oracle setup. Numeric fixtures/tests are in tools/swing-reference/tests. Public functions retain explicit supported-domain limits; unsupported values return None. Upstream pose selection/construction, working-orientation lifecycle, branch/reset scheduling and full-chain/model comparisons remain necessary. Earlier statements that the relative first-input composition is missing are superseded by this result; its upstream input production is still separate.

### 2026-09-09: first editor prototype connected

Shifted work toward visible integration at the user's request. Added src/swing_preview.rs and an opt-in Experimental swing motion control in the existing Swing tab. This is explicitly a PROVISIONAL visual solver, not a faithful assembly of every recovered game branch. Recovered attenuation/integration/velocity primitives are used; gravity/goal units, angular projection, timestep policy and length constraints are provisional and documented in the UI. Collisions/wind/stage simulation are absent. See docs/swing-preview-prototype.md for exact capabilities and limitations.

The app now depends on tools/swing-reference, binds PRC bone chains, holds per-model simulation state and applies corrected world matrices after animation/throw edits. Descendant transforms are propagated. The existing world-edit renderer hook now also refreshes collision visualizations after world edits. Repeated frames don't step physics; resets/rewinds discard history. The PRC-first workflow remains outstanding.

Validation progressed beyond isolated arithmetic: one connected synthetic-chain test verifies visible motion, length preservation, descendant motion, duplicate-frame stability and rewind reset. A user-local real Zelda c00 model/swing/idle animation ran 300 frames headlessly: 65 segments bound, zero chains skipped, 299 changed frames and all finite transforms. This is integration/stability evidence only, not a comparison with Smash or a visual review. No game assets were copied into the repo.
