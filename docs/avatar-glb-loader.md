# GLB Avatar Loader

The renderer can load skinned glTF 2.0 / GLB avatars through `gltf` without using a
second scene renderer. It reads triangle meshes, node transforms, skin joints,
inverse-bind matrices, vertex weights, UVs, material base-color factors, and embedded
base-color images. Base-color images are resized to at most 4096 pixels per side and
uploaded with CPU-generated mipmaps so hair-strand alpha testing stays smooth at
portrait distance. Blender rig-control meshes that are not attached to a skin are
excluded.

When a material's base-color slot points at a non-color map (normal, roughness,
metallic, thickness, emissive) the loader recovers the authored `<Material>_BaseColor.tga`
(or `.png`) from a nearby textures directory: `%LILITH_TEXTURES%`, `<glb dir>/textures`,
then `<glb dir>`. If none exists it falls back to the per-material tint factor.

The avatar is skinned in the existing `wgpu` vertex shader with a 1024-matrix joint
palette. Blood continues to own operation state and the Animation Director. The
renderer builds local poses for named rig joints from the Director's semantic
parameters and propagates them hierarchically down the skeleton (parent pose times
child pose, then times the inverse bind matrix), so children inherit their parents.
Procedural secondary animation includes breathing that deepens from sleep
(spine/chest, breasts, shoulders, and arms), neck/head yaw-pitch-roll with slow idle
glances and a drowsy slouch, layered eyelids, eye gaze saccades, facial morph targets,
ponytail/back/side/ahoge hair chain waves, ear twitches, earring pendulum swing, and a
tail wave, blended by awakening. Amplitudes are tuned to stay readable in the small
in-app portrait card, and the A-pose arms are posed down at the sides with a slight
forward elbow bend so the portrait reads as a relaxed bust instead of a T-pose.

The Blood Animation Director stages Sleep → Stir → Awaken with a critically damped
spring, staged eyelid and nonlinear crimson eye-glow ramps, slow heavy drowsy blinks
versus quick awake blinks (with occasional double blinks), and layered idle head/sway
motion. In `Full` animation mode The Rituals keeps the avatar live at roughly 30 fps
(about 16 ms cadence while an operation is active, 33 ms while idle) so breathing,
blinks, and posture drift continue while no operation is running. `Reduced`/`Instant`
modes and other workspaces still freeze at a static zero-CPU frame once awakening,
spring velocity, and eyelid/blink settle. It falls back to the existing procedural
vampire when the GLB is missing or invalid.

## Tested asset

`assets/DaemonGirl_BusinessSuit_Rigged.glb` loaded on Vulkan as 91,706 vertices,
560 joints, and 53 facial morph targets (from the sibling expression export) after the
node filters below. The sleep/mid/awake preview renders completed in about 40–48 ms
per 800×800 frame with all 4K/2K base-color maps and morph blending on CPU in the
local test run. The asset contains two skins, but only the 560-joint skin is attached
to character meshes.

The renderer frames the avatar as a waist-up 3D portrait and keeps the full skinned
pipeline: the Animation Director still drives semantic parameters (awakening, breathing,
eyelids/blink, head pitch, sway, eye glow). Eye glow uses the authored
`DaemonGirl_Eyes_Emissive` map plus an iris mask, so the iris ignites crimson in step
with the operation progress that raises `vampire_eye_glow`. The glow ramps
nonlinearly from dim embers in Stir to a bright crimson core at Awaken, and the same
signal lights a crimson halo and cathedral arch wash in the background plus a
crimson rim/bloom on the figure. Eyelid bones, eyes, and hair roots are skinned, so
later authored clips or facial controls can be added without changing the Blood
boundary.

The current 247 MB file contains **zero glTF animation clips**, so no authored clip
playback is wired. The renderer drives the rig procedurally from named deform bones
and the Animation Director signals instead; if the GLB is later re-exported with
glTF animation clips, the loader can inspect and play them into the same palette
path without changing the Blood boundary.

## Facial morph targets

The renderer auto-discovers `DaemonGirl_FacialExpressionMorphs.glb` next to the avatar
GLB. Its body and head primitives share vertex order and topology with the rigged
export (positions are in centimeters, matched at ×0.01), so the 53 ARKit-style target
deltas (`eyeWide*`, `eyeSquint*`, `browInnerUp`, `browOuterUp*`, `mouthSmile*`,
`jawOpen`, `eyeLook*`, ...) map directly onto the skinned head vertices. The
Animation Director's awakening state drives staged facial expressions (wide glowing
eyes and a faint smile at Awaken, half-lidded strained brows in Stir, brows slightly
raised and eyes drifting while asleep), along with idle gaze roaming.
Eyelid closure/blink stays on the bone rig because the eyelash primitive is not
covered by the morph export. Morph deltas are applied to vertex positions on CPU
before GPU skinning; no shader changes are needed.

Known export gaps in this GLB:

- `DaemonGirl_Body`/`DaemonGirl_Head` base-color slots point at greyscale Thickness maps;
  the real 2K/4K `*_BaseColor.tga` maps from the asset pack are copied to
  `assets/textures/` so the external lookup restores skin, makeup, brows and lips. If
  those files are missing the renderer falls back to the pale gothic skin factor.
- Translucent overlay geometry (`Eyes Cornea`, `Glass` lenses) is skipped because the
  pipeline is opaque/alpha-tested only.
- The `Lingerie - ...` outfit variant nodes are skipped so the Business Suit render is
  not doubled. The `Business - Bra` node is kept, while both `Shirt Full` and
  `Shirt Under Coat` nodes are skipped so the render shows the coat and bra only.
- `DaemonGirl_Body` vertices are inset slightly along their normals so the torso skin
  does not poke through the coat or bra.
- Hair and eyelash materials are alpha-tested from their texture alpha channel.
- The source pack under `D:\Others\Assets\RyanReos_DaemonGirl_BusinessSuit\` also has
  full PBR sets (Normal/Roughness/Metallic/AO), `Suit_Variation` colorways (Asmodeus,
  Prestigious) and the modular FBX parts, none of which are wired yet.

The C ABI (`lilith_r3d_load_avatar`) decodes the GLB, sibling morph export, and external
textures on a background thread so the first window frame opens immediately with the
procedural vampire fallback and swaps seamlessly to the rigged avatar once ready. Set
`LILITH_SYNC_AVATAR=1` for deterministic synchronous loading in capture scripts.

## Render resolution

The Blood app renders both external texture slots at `512×512` (`TEX_W/TEX_H` in
`app/shell/model.blood`) for the 280×280 display. The preview example accepts an
optional pixel size (`preview <glb> <px>`, tested at 800) for high-resolution stills.
The skinned mesh is already the full high-poly source geometry; there is no lower LOD
in use.

The loader discovers and applies the sibling morph export automatically; if a GLB
without a sibling morph file is supplied, the bone rig continues to animate eyelids and
expressions procedurally.

## Progression capture

`tools/capture-rituals-gif.ps1` drives the live Rituals window through a
Sleep → Awaken → Sleep cycle, capturing the full app interface (portrait, status
readouts, and workspace UI), and writes a looping GIF to
`docs/rituals-avatar-progression.gif` (used as the WIP demo in the root README). It
requires the built app in `build/` and Python with Pillow.

## Asset distribution

The GLB files and recovered textures are private artwork and are **not committed**
(`/assets/*.glb` and `/assets/textures/` are gitignored). Build and package scripts copy
them only when they exist locally, and the procedural vampire remains the fallback when
the avatar is absent. Avatar lookup order:

1. `%LILITH_AVATAR%` environment variable, if set.
2. The path passed by Blood (`assets\DaemonGirl_BusinessSuit_Rigged.glb`, relative to the
   working directory).
3. The same relative path next to `lilith.exe` (where `tools/build.ps1` and
   `packaging/package.ps1` place it).

Textures are looked up relative to the resolved GLB path (`textures/` beside it), and
the morph export is loaded from the `DaemonGirl_FacialExpressionMorphs.glb` sibling.
