# Swing preview implementation target

The user-confirmed target is this SSBH Editor workspace. The requested workflow
starts with an opened swing.prc, then Preview, model and animation selection,
and a simulated character under a selectable stage environment. Parameter edits
must affect the preview. This document specifies intended behavior, not features
already implemented.

## Preview session

The session owns the edited PRC data, selected model/skeleton, animation, playback
position, character placement and facing, and environment selection. PRC changes
must reach the solver from the editor's in-memory document, without requiring a
save/reload. Bone binding resolves the chain's start/end hashes against the
skeleton and reports missing bindings by chain rather than silently substituting
unrelated bones.

The interface provides model and animation loading, play/pause, single simulation
step, reset, and timeline seeking. Seeking backward resets and replays simulation
inputs; later checkpointing may accelerate this. Rendering, image capture, and
extra animation evaluations must not advance the physics clock.

## Environments

Start with neutral and custom test environments. A stage preset requires actual
recovered environmental inputs and their time/position dependence; do not invent
wind values for named stages. Existing Stage Lighting controls load visual assets
and are not a physics environment provider.

Keep these inputs distinct:

- Stage or custom environmental wind, sampled for the character/chain as required
  by the recovered game logic. Its coordinate system and units need verification.
- The game's per-segment wind enable state.
- The segment's PRC windaffect parameter.
- Character movement/facing, animation, and applicable gameplay state.

Custom wind controls must use defined units once recovered. A stage selection
must not imply simulation of unrelated match systems. Stage variants, moving
wind areas, and time-dependent effects need explicit data before their behavior
can be represented faithfully.

## Runtime integration

Evaluate animation for a simulation tick, supply environment and character
inputs, advance persistent swing state in recovered order, then produce the
pose used for skinning and debug collisions. Chain solve and matrix writeback
are distinct phases in the recovered path. Descendant transforms and collider
transforms must be refreshed consistently with the final pose.

Reset/replay on model or skeleton replacement, chain topology changes, animation
restart, backward seeking, and environment changes when comparing runs from the
same initial conditions. Exact game reset state still needs recovery; this is
the preview session's invalidation policy, not a claim about game internals.

## Current integration evidence and remaining work

`src/app/swing_list.rs` currently assigns swing files to loaded model folders and
controls collision visibility. The inspected sources have not exposed the
described flip.prc Preview entry point. Preserve the requested PRC-first flow
while locating or implementing its document-to-preview connection here.

The standalone `tools/swing-reference` crate contains verified components, not a
complete solver. Before exposing simulated playback, assemble the remaining
force, collision, coordinate conversion, gate and reset paths and validate whole
chains over time. Then connect the solver to the session and renderer, validate
whole-model behavior against game references, and add verified stage inputs.

Progress is measured by complete executable paths and model comparisons as well
as component fixtures. Passing component tests alone does not establish a
game-accurate preview.

## Prototype status (2026-09-09)

An opt-in prototype is now connected to the existing Swing tab and animation renderer. It deliberately labels provisional physics and missing environment/collision behavior. This does not yet implement the PRC-first workflow specified above. See [prototype instructions and limits](swing-preview-prototype.md).
