# Experimental swing motion preview

The editor now has an opt-in visual prototype in the **Swing** tab. This is not a game-accurate swing preview. It exists to make the integration usable while the missing game behavior is resolved.

## Try it

1. Run `target/debug/ssbh_editor.exe` from this workspace after building.
2. Add a fighter model folder and its matching motion folder with File > Add Folder to Workspace.
3. In the Swing tab, assign the matching Swing PRC to the model and enable **Experimental swing motion**.
4. Select an animation and play it. Use **Reset swing motion** to restart from the animated pose.

For the local Zelda assets used during verification, the folders are beneath `Programs/ArcExplorer_v1.4.1_windows_x64/export/fighter/zelda`: `model/body/c00` and `motion/body/c00`.

The panel reports bound segment counts and skipped chains. Ambiguous/missing endpoints or invalid numerical inputs are skipped. No model, PRC or animation files are modified by previewing.

## Implemented

- PRC-to-skeleton chain binding along parent links, with a unique child used for the terminal endpoint.
- Persistent per-model tip positions and velocities.
- Recovered displacement attenuation, integration and velocity reconstruction primitives.
- Provisional gravity/goal forces, fixed-length projection and local angular limits.
- Simulation edits applied after model animation and throw constraints; descendant transforms, skinning, bone buffers and collider visualization follow the edited pose.
- Repeat evaluation at the same animation frame does not advance physics. Rewind/large jumps and manual reset clear history. Paused animation edits reset the state.

## Not accurate or complete yet

Force magnitudes/units, timing normalization, goal behavior, angular projection and chain initialization are provisional. This prototype does not connect the recovered alternate/skirt rotation path, collision response, friction contacts, water, wind, ground interaction, full inertia behavior or rotate-order rules. Stage lighting is not stage physics. There are no verified stage environment presets. Seeking resets rather than replaying physics history. This uses the existing model-folder workflow; a PRC-first editor workflow remains unfinished.

Do not use this build to decide that a mod will match Smash. The next work is to replace the provisional pieces and compare whole-chain trajectories against game execution, using this existing integration.

## Verification performed

- `cargo check --offline --bin ssbh_editor` passed.
- Connected synthetic-chain test: motion, preserved length, descendant propagation, stable repeated-frame evaluation, and rewind reset.
- Real Zelda c00 skeleton, swing.prc and a00wait1 animation: 65 segments bound, zero chains skipped, 300 frames evaluated, all world transforms finite, 299 frames changed by simulation.
- The real-asset check was headless; graphical appearance has not been visually reviewed.

Reproduce the asset check with `cargo run --offline --example swing_preview_probe -- <model.nusktb> <swing.prc> <animation.nuanmb>`. Assets remain outside the repository.
