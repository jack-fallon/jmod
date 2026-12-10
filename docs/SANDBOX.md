**SANDBOX** on the main menu first offers four groups (`ui::screens::sandbox_categories`):
Sandbox maps, Campaign & Spec Ops (`asset_transport::list_sp_maps`, names in
`sp_map_title`), MW2 Multiplayer (base + DLC), MW3 Multiplayer (`iw5:` maps, when MW3's
files are under `IW4L_GAMES`) and Other (every other map the menu lists). A group's list (`sandbox_list_*` screens) picks a map on the first click
(`GameSetupDraft::sandbox_pick`, previewed); START or clicking it again loads it in
the `Sandbox` mode. `map sandbox_<name>` loads
`iw4l-artifacts/sandbox/maps/<name>.json` (`map sandbox` = flatgrass; built-ins write theirs).
Sandbox mode: no timer, score limit or class select; players spawn empty-handed
(`sim::SANDBOX_UNARMED_CLASS`). Map scripts don't run, so SP maps have no enemies; they
spawn at `info_player_start`. Also `sandbox map <zone>` / `IW4L_GAMETYPE=sandbox`.

Campaign / Spec Ops maps (the level script never runs):
- The picker loads `iw4:<zone>`; a namespaced name resolves to that exact zone, so
  `favela` (Takedown), `invasion`, `estate` and `boneyard` no longer fall to their MP
  namesakes (`asset_transport::discover::find_zone_stem`; bare `map favela` still means
  `mp_favela`).
- No script fog: a map without fog gets neutral fog constants (`produce_no_fog`), else
  every fogged material was refused and drawn as the checkered fallback.
- `MatchBootstrap::campaign_map`: scripted brush models (doors, blockers the script would
  open or delete) don't stop the player; player clip is cut down as on every Sandbox map.
- Static model boxes stored inverted (campaign `estate`) are turned the right way out
  instead of refusing the map, and so is the world model's Z range (`arcadia`,
  `ending`) when the entity sector tree is built (it only splits on X and Y).
- Debug: `blocking` names what stops you walking where you look; `IW4L_PERF=1
  IW4L_REFUSAL_LOG=1` logs refused draw classes and missing code constants.
- NX1 CAMPAIGN lists Future Warfare's ten campaign zones (`nx1_maps::CAMPAIGN_STEMS`)
  as `nx1:nx_<level>`; only the prefixed key works, since `map nx_border` is the MP Border.
  They go through the NX1 map import on the MW2 donor (`fastfile_nx1` reads
  `clipmap_sp` / `gameworld_sp`; path nodes and vehicle tracks are walked, not used)
  and spawn on the 16 walkable path nodes nearest each `info_player_start` (starts
  stack on one spot, Harbor's are in water); a start with under 8 nodes nearby is a
  script holding box (Lava, Skyscraper) and the densest node cluster replaces it.
  Baked lightmaps (streamed pages too), the level's own sky cubemap and its
  `maps/createart/<level>_fog.gsc` fog are used; Lunar plays at gravity 200. No level
  script, AI or campaign weapons. `$` placeholders are hidden, cutouts whose image is
  lost are hidden, and blended props never borrow MW2's particle-cloud shaders. Known: Harbor's
  lightmaps are unbaked (solid white), Rocket's file is damaged past ~78 MB (most of
  its textures). Hit Hard peaks near
  10.7 GB: `GUARD_RSS_GIB=12 ./play.sh`.
- Sandbox mode: no fall damage, no class menu (unarmed spawn), 0 bots by default, and
  admission does not wait for the bot navigation bake. `noclip_speed <n>` (mod menu
  slider, Sandbox menu Slow/Normal/Fast) sets noclip units/s; sprint doubles it.

## Faith Runner (Mirror's Edge movement)

`faith` (N menu, or spawn menu > Weapons > Special) hands the local player to the vendored
[faith-runner](../faith/README.md) controller (`render_anim::faith`): external motion like Skate,
its own camera (head bob, roll, speed FOV), keys Space / Shift (or C, Ctrl) / Q / F (pad A / B /
Y / X), mouse through IW4's look settings. Its sweeps go to `sim::PlayerClip::trace_exact`: IW4's
player collision with brushes swept as exact boxes (`trace_iw4::with_exact_boxes`; IW4's capsule
shrinks Faith's thin wall probes sideways) and boxes 2 mm smaller all round (IW4 counts a touching
box as inside and then ignores that brush). A lethal fall (10 m) puts her back on ground from a
second or two before. Built-in map `rooftops` (`map sandbox_rooftops`) is faith-runner's own
course with its checkpoints and a time trial, always built from code (`layout::rooftops`; its file is
only a copy) over `mp_highrise` (city sky, building/glass/steel materials). `faith_move::rooftops::city`
dresses it with streets, lamps, cars, two rows of towers each side, a building site with a crane whose
hook hangs over the R4/R5 gap, a glass landmark past the finish and a skyline ring; nothing solid is
within reach of the route, and window bands, road lines and cables are Faith `paint` (map blocks with
`ghost: true`: drawn, never collided with). Behind the start is the open district
(`rooftops::district`): a gap in R1's back wall leads over a bridge onto a 20° ramp (a sloped Sandbox
block, added in `layout::rooftops`) down to a 190 x 215 m plaza with a fountain (host water),
planters, benches and lamps, a kerbed 70 x 184 m concrete lot with a 10 m grid to build on, and low
buildings round it. City pieces that would stand there are still drawn from the generator's random
sequence and dropped, so the rest of the city does not move.

Skate parks (`assets/src/sandbox/skatepark.rs`): a map's `parks` (`skate`, `origin`, `yaw`) place
converted Skate 3 maps (`<IW4L_SKATE_ASSETS>/../maps/<name>.skate`). Their visible triangles become
merged sandbox surfaces in host looks chosen from the name each Skate material keeps in its retail
definition (`sur_Concrete_GL_ID_Crackground_01_…` → concrete; only the base before the `_NN`
variant counts, the rest names a decal), else from its texture's colour, mapped with the Skate UVs
scaled to the host texture. What no host material can show (foliage, crowds, unnamed cut-out
signs and banners) is drawn in Skate's own texture (`skate_images.rs`: a host alpha-tested world
material cloned, its colour map swapped for the Skate texture with a mip chain, neutral normal and
specular, open-sky light) — only where that texture really has alpha, since the conversion bound
some materials to another model's texture (a canopy to a poster, wires to poles). Trees, bushes
and flowers are left out entirely: the conversion scatters their leaves over wall and ground
materials and theirs over walls and floors. Blended decals, wires and the crown cards dressed in
other materials (`is_tree_card`, `is_upright_card`, cards over tree trunks and, in a district,
card pieces 1.5 m clear of anything solid) go too; their collision stays. Skate's render-only props
(`private/native-props/<map>.skate`: bins, benches, barriers, vending machines) are drawn the same
way, without collision. Their RWCM collision
becomes IW4 mesh collision (`clip.rs` `mesh_tables`: Morton-ordered 64-triangle partitions,
1024-vertex segments, a 4-way AABB tree, shared edges walkable), which Skate mode reads back like
any map's mesh and finds its rails on. Cells of the park's footprint with no ground within 1 m of
its floor get paving (`ground_fill`), since the original map leaves them void. Rooftops puts
Maloof Money Cup's stadium past the district (`district::STADIUM_*`), through a gap in the back
row, and DownTownSkatePark, MegaPark, IndustrialSkatePark, StartPark and BlackBoxPark around
it on street-level paving (`layout::rooftops` `parks`; extents in the comments there). Built-in
map `industrial` (`layout::industrial`, host `mp_quarry`) is the Industrial district at the
origin with `fill: false` (its terrain is the ground; holes in it are drawn from the lowest solid,
`uncovered_ground`) and `crop: INDUSTRIAL_CROP`: only the streets west of the forested hill and
south of the ridge are kept (visuals by centroid, collision a metre past), walled in by concrete
`crop_walls` that follow the ground along each side. ~480k visible / 507k solid triangles. `IW4L_SKATE_FULL_MAP=1` drops the crop and walls: the whole district, hill and ridge as bare dirt (no trees), ~720k visible / 768k solid, edges open to the void. Faith's step-up does not climb mesh kerbs and stairs yet (mesh traces stay capsules). `faith check` there compares IW4's answers with
Faith's own boxes; `faith_key <key> 1|0` holds keys for scripts.

Body (`render_anim/src/faith/body.rs`): Mirror's Edge's animations need its install, so each move
plays the nearest MW2 player animation from the multiplayer anim tree, set on the player state
(`SimWorld::set_legs_anim` / `set_torso_anim`, plus `set_velocity`) so others see it: unarmed
idle/walk/run, `pb_sprint`, run/stand jumps and landings, `mp_mantle_over_*` and
`mp_mantle_up_<21..57>` by height, `pb_climbup/down` for wallclimbs, ledges and ladders, stumbles,
`pt_melee_*` punches. The placement (`ExternalBodyPose`, joints empty = keep the animation) tilts
off the wall on a wallrun, lies back in a slide and turns over in a roll; `ArmReach` two-bone IK
puts the hands where Mirror's Edge does (pumping into view on a sprint, on the vault point, the
ledge, the wall). First person draws the local body too (`CgPlayerDrawGate`): the upper chest
anchored under the eye (`anchor`), the head model and neck hidden, and a copy of the body model
whose gear surfaces (only torso bones: backpack, hood, vest) hide with `j_spine4`. IW4 skins
without scale, so bones cannot be squashed away. The camera dips toward the hands on mantles and
vaults. The arms are always posed (MW2's run, jump and mantle clips hold a rifle): off the
shoulder when standing, walking and running (bent and pumping, against the legs), at points for
grips; in first person the running hands swing up into the bottom of the view. On the ground the
spine is turned back ~20° (`ExternalBodyPose::straighten`) out of MW2's rifle hunch. Faith Runner
is unarmed only: `SimWorld::holster` every frame (the weapons stay owned and come back when it is
off; the physics gun is dropped), "UNARMED ONLY" if something is put in hand, and the ammo HUD
hides. `faith third [degrees]` puts the camera over the shoulder, orbited round the body. `IW4L_FAITH_DEBUG=1` logs bones, arm
reaches and body surfaces.

## Web swinging (`swing`)

`swing` (N menu, spawn menu > Weapons > Special) is Faith Runner with webs (`FaithMode::webs`):
hold the right mouse button, E or the right trigger in the air to swing (on the ground it jumps
first), let go to fling; WASD pump along the arc; falls never kill or stagger; the camera starts
behind the body and pulls back with speed. `render_anim/src/faith/swing.rs` follows Ultimate
Spider-Man's swing as openusm reconstructs it (GPL: behaviour and numbers, not code): the anchor is
the building point nearest a sweet spot 30 m out and up along the view (a 9 x 6 ray fan through
IW4's collision), its pivot 4.5 m out from that wall; webs 9 to 75 m reel in toward a length that
keeps the arc's bottom 3.5 m off the highest ground under it; a web behind you cancels your motion
(120 degrees); hitting something lets go and hands the body back to Faith (wallrun, mantle, roll).
With no building in reach the web takes the sweet spot (open sky), if the way there is clear.
Faith's controller waits in `State::Air` while on a web and takes the swing's velocity back. The
body hangs from the right hand up the web (`BodyInput::web`); `console/src/web_line.rs` draws the
web over the scene. `faith_key web 1|0` holds it for scripts.

Web-zip (R, middle mouse, RB; `faith_key zip`): a web where you look pulls you along it at up to
38 m/s (USM `ai_state_web_zip`); onto a wall it sticks you there, onto a top it pops you up and on,
into open air it is a short burst. Wall crawl (USM `ai_plr_loco_crawling`): swinging, zipping or
jumping (forward held) into a wall sticks to it; W/S climb, A/D go along it, inside corners turn
onto the next wall, the top (past a cornice too) climbs onto the roof, the bottom stands you up,
Space jumps off (with a flip), the web button swings away. Wall run: Shift (Faith's crouch) on a
wall, or running into a wall at speed with forward held, runs up it at 9 m/s; off the top it
launches up and over with a front flip.

Spider-Man's body (`body::Spider`, from `faith::spider_pose`): on a web the hand on the web's side
grips it, the other reaches out, the body hangs along the web, the legs trail at the bottom of the
arc and tuck as it rises; a zip hauls with both hands; letting go fast (over 14 m/s), a wall run's
launch and a jump off a wall flip forward about the hips; between webs he dives toward the way he
flies, belly down as he falls (never upright on nothing), arms spread; on a wall he is MW2's prone
crawl (`pb_prone_crawl*`, `pb_prone_hold`) turned belly to the wall, hands and feet planted with
elbows and knees out, stepping diagonally; a wall run is the sprint laid along the wall as a floor.

## Portal gun (`portalgun`)

Going through keeps your speed: the entry is taken a frame or two before contact (the collision
never gets to stop the body), anywhere within 12 units past the portal's edge, with the fastest
velocity into the portal from the last 0.2 s (a landing or a wall that just stopped the body does
not cost the momentum). The tool draws the MW2 M79 in first and third person
through the Physics Gun pass (`render_anim::physgun_model`).

`portalgun [on|off|clear|status|fire 0|1]` (N menu, spawn menu > Weapons > Special): left click
(right trigger) blue, right click (left trigger) orange; weapons are put away and Faith Runner turns
off while it is out. `render_anim/src/portal.rs` follows Portal64: Still Alive (MIT): a portal (64 x
108 units) fits on the surface it was shot at when its nine test points lie on that plane with
nothing in front, nudged up to 48 units in from edges and kept off the other portal; walls stand
upright, floors and ceilings take the view's heading. Touching one while moving into it (standing
on a floor portal) teleports the player out of the other, position, velocity and view turned half
round the portal's up axis, at least 60 units/s out (placed so the whole body fits the exit). The
rings and crosshair are `console/src/portal_overlay.rs`.

See-through (`render_frontend/src/prepare/scene/portal_view.rs`): the renderer draws one scene view
a frame, so while a portal is in view frames alternate. The player's view renders into `quality`'s
off-screen scene image (kept off screen whenever a portal is open, even at full render scale);
the next frame the player's camera, carried through the portal pair (`frame::carry_point` /
`carry_direction`, the same maths as the teleport), renders into a second image with `r_znear`
pushed out to the exit portal so its wall is not drawn. A full-screen 2D quad over the scene image
(`portal_view.wgsl`) shows the second image wherever the camera ray of the frame the scene image
was drawn with meets the portal's oval. The player's camera is put back in `First`, and the ring
overlay holds still on far-side frames (`PortalMode::virtual_frame`). One portal is seen through at
a time (the one in view nearest the middle); the scene updates every other frame while it shows;
something standing between you and a portal does not cover its far side yet (the portal is hidden
only when its centre is out of sight); you do not see yourself through it. The wall behind stays
solid; props and other players do not go through yet.

## Map files (`assets/src/sandbox/layout.rs`)

JSON, one entry per line: `host` (MW2 zone lending sky, sun, materials; `IW4L_SANDBOX_HOST`
overrides), `blocks` (`min`, `max`, `look`: `grass`, `concrete`, `plaster`, `metal`, `brick`,
`wood`, `asphalt`, `dirt`, `water` or a host material; `ramp: "+x"|…` slopes the top),
`props` (`model`, `origin`, `yaw`), `spawns`, `pieces` (`from`, `to`, `offset`: a box of
the host's world) and `host_models` (keep the host's static models in the pieces). Maps are edited as files; in game you place
props (PROPS → Structures for walls, fences, barriers) and `sandbox save` writes them.
Props keep their tilt and size in the file (`pitch`, `roll`, `scale`; left out when 0/0/1).

### Map editor (`console/src/map_editor/`)

A traditional editor over a Sandbox match: `iw4l editor [map]` (Flat Grass by default; sets
`IW4L_GAMETYPE=sandbox` and opens the editor on spawn), or F6 / `editor` in a Sandbox match. The
view goes to a free camera (`SimCamera` off, local cmds gated off, `sandbox unarm`) and egui
(`bevy_egui` 0.42, its own `Camera2d` at order 400 with `PrimaryEguiContext`) docks panels around
the game's own render: menu bar (File New/Open/Save/Save As/Build/Play, Edit, Create, View, Help),
tool bar (Select/Move/Rotate/Scale, snap grid and angle, camera speed, Save, Build, Play), the
outliner (blocks, props, spawns; double-click frames), the inspector (position, size, look, ramp,
not-solid for a block; position and facing for a spawn; position, pitch/yaw/roll and size step for
a prop), the asset browser (every prop in `SandboxPropCatalog` by category and search, plus Block,
Ramp, Spawn) and a status bar.

Viewport (`panels.rs`, `view.rs`): hold RMB to fly (WASD, Q/E or Space/Ctrl down/up, Shift ×3,
wheel speed), wheel dollies, MMB pans. LMB selects (Shift/Ctrl adds; blocks over 4096 units both
ways are ground and only picked from the outliner), drag on empty space box-selects. The handles
move along an axis or across a plane, turn about an axis (props any way in angle steps; spawns and
blocks about Z, blocks in quarter turns), and scale (a single block's six sides; props by size
step and other selections together by dragging sideways). An asset or Create item arms placing: a
green ghost follows the mouse on the world (authority player clip) or a block face; a click
places, Shift keeps placing, Esc cancels. Keys: Q/W/E/R tools, `[` `]` grid, F frame, Ctrl+D
duplicate, Del/Backspace delete, Ctrl+Z / Ctrl+Shift+Z (or Ctrl+Y) undo/redo, Ctrl+S save,
Ctrl+B build, F5 play, F6 close, F1 controls.

Props are the match's live props: the editor reads them from the snapshot and changes them on the
host through `SimWorld::editor_place_prop` / `editor_pose_prop` / `editor_remove_prop` (map-owned,
frozen), keeping its own pose for 0.4 s after a change so the lagging snapshot does not snap them
back. Blocks are baked into the world, so an edited block is drawn as a tinted box (orange outline)
and a removed one in red until Build writes the file (`Editor::write`: blocks, spawns, props) and
runs `sandbox reload` (or `sandbox map <zone>` for a new name); the editor waits for the match to
go and come back, then reads the file again (undo history starts over). Rooftops and Industrial
are rebuilt from code, so their saves go to `<name>_edit`. Undo steps hold blocks, spawns, props
and selection, one per gesture; a deleted prop put back by undo gets a new id, followed through
the history (`Editor::remap`).

Console (scripts and tests): `editor on|off|toggle|save [name]|build [name]|status|play|fov <deg>|copy
<zone> <name>|select
block|prop|spawn <n> [add]|select none|nudge x y z|tool select|move|rotate|scale|place block x y
z|place spawn x y z [yaw]|place prop <model> x y z|cam x y z [yaw pitch]|delete|duplicate|undo|
redo|frame`.

While the editor is up (and from launch with `iw4l editor`, and through rebuilds)
`frame::EditorMode.active` mutes match sounds and music (`audio` drops alias plays, UI sounds and
menu music) and keeps the map's ambience at the editor's level (View → Ambience, the 🔊 slider; 0
while a play test runs); the game's HUD is off (`UiDraw(false)`, restored when the editor closes);
Esc never opens the pause menu (`retail_menu`). The camera catches the mouse where it is (no
centring warp, and the first three frames of motion are ignored), so taking hold never turns the
view. Alt + left drag orbits the selection (or what is in the middle of the view), the wheel zooms
the orbit; View → "Right mouse orbits the selection" (toolbar Orbit) makes right mouse orbit when
something is selected. The field of view (toolbar FOV, horizontal degrees) drives `FpvLens`.
Preferences (FOV, speed, ambience, grid, angle step, snap, orbit, outlines, spawns) are kept in
`iw4l-artifacts/sandbox/editor.cfg`.

Play (F5, ▶) saves and starts a second game process on the map (`iw4l map sandbox_<name>`,
Sandbox, no editor) in its own window; ■ Stop or closing that window comes back. "Play here" in
File builds and hands this match over. Saving keeps one backup, `<name>.json.bak`. Opening or
making another map with unsaved changes asks first (save / don't save / cancel). Ctrl+C / X / V
copy, cut and paste (the copy's bottom centre goes where the mouse points, snapped); props drag
from the asset browser into the scene.

Retail copies: File → New → "Copy of an MW2 map" (or `editor copy <zone> <name>`) writes a map
whose host is that zone with one piece over the whole world and `host_models: true`: the build
keeps the host's static models standing in the pieces (moved by their offset) with their lighting
samples, and a map with pieces and no spawns of its own uses the host's spawn points in them
(deathmatch ones first). A whole map's mesh collision is too many thin brushes for one 16-bit
leaf (Rust: 68k), so past 65 000 brushes `clip::build` gives the host's triangles as mesh
collision instead. Rust copies with all 3356 models; blocks, props and spawns go on top.

The sandbox world is one DPVS cell drawn from its root span, which never admits static models, so
`host_models::restore` gives that cell one leaf AABB node holding the whole surface span and every
kept static model (each with its edited world bounds in `smodel_bounds`): without it no kept model
drew (Rust's trucks, palms). Script models (Rust's 30: vehicles and destructibles) are kept too,
drawn only: their metadata is cleared, since their destructible data names host collision models
the sandbox clip replaces.

Retail model edits (`host_models.rs`, `SandboxMap::host_edits`): each edit names a host model by
kind (`static`/`script`), index in the host's list and model name (an edit for another model is
skipped), and sets `hidden`, `origin`, `angles` (pitch, yaw, roll) or `scale`. The build applies
them to the kept placements, and their collision follows by a box test: host brushes wholly inside
the model's original box (padded 4) are dropped for a hidden model, moved with a moved one, and
replaced by one box round the new bounds for a turned or resized one (Rust's truck: 27 brushes).
`SandboxSource.host_models` carries the unedited list to the editor, where map models are
`Sel::Host`: in the outliner ("Map models", edited ones orange, hidden struck through), picked in
the scene (not over 3000 units), moved, turned and scaled by the handles and inspector, hidden by
Delete (Show / Reset to the map's), and drawn red where the world still has them and orange where
they are going until Build. They are not copied, duplicated or pasted. `editor find <name>`
selects and frames one; `editor select host <n>`.

Map geometry (`world_objects.rs`, edits of kind `world`): a retail world is one baked triangle soup,
so objects are found from what is drawn. `WorldGeometry` keeps the host's drawn faces (numbered in
`piece::drawn_surfaces` order, which `cut` records per pasted triangle as `host_tris`), their
materials, a BVH and the host's brushes. A click finds the face under the ray; the object is the
faces of the same material connected to it (corners welded to 1/8 unit), the solid brushes those
faces lie on (inside the faces' box but for one axis), the other faces on those brushes (trim),
decals and stains (`_dec`, `decal`, `stain`… materials) lying on its faces, and on Build the
collision mesh triangles within 8 units of its faces (curved patches such as Rust's pipes). A
click on a decal takes what it is painted on. Faces of one material that spread over 2048 both
ways, or face mostly up and are of a ground material (dirt, sand, rock…) or over 1536 both ways,
are ground: no object, but they still hide what is behind them. The object is a `HostModel` of
kind `World` named `geo_<face>_<faces>`, its origin the centre of its box; the build grows it again
from the seed and drops or moves (about the centre) its faces, brushes and mesh triangles. Edited
or selected ones are listed under "Map geometry"; selected ones draw their faces' edges (up to
3000). "Select touching pieces" (G) adds the geometry touching the selection (a pipe's next
lengths), press again to keep going. `editor findgeo <material>` finds the next piece of a
material.

Retail maps themselves (`in_place.rs`): `iw4l editor mp_rust`, or File → New → "Edit an MW2 map
itself", edits the map for every mode. The edits are a map file `edits_<zone>` (not listed as a
sandbox map) holding only `host_edits`; when a non-sandbox IW4 zone loads and that file exists (or
the editor was started on it), `match_load` applies it where the map stands: hidden faces collapse
to a point, moved faces get new vertices (surface culling boxes grow to match); brushes are
emptied (`contents = 0`) and moved ones come back as copies put into the BSP leaves their box now
reaches (`leafbrushes` rebuilt); hidden mesh triangles get no contents and moved ones come back as
thin brushes; static models move in place (their DPVS box and bullet collision follow; hidden ones
go), script models edited keep drawn only (hidden ones shrink to nothing so the list keeps its
order). Spawns, objectives, triggers, doors, visibility and lighting stay the map's. Blocks, props
and spawns are turned off in the editor there. Build reloads the map; Play test runs it in the
usual mode. Delete the file to undo every edit. Other players need the same file.

Undo survives Build: rebuilding the same map reads the file back but keeps the history (props get
their new ids by model and pose, selected geometry is found again by its seed), so Undo after a
Build takes the change back and Build again applies that.

The outliner groups props and map models by category (as the spawn menu sorts props) and asset:
an asset with more than one instance is a group whose header selects them all. The inspector's
"Select all N of this asset" and a double click in the scene do the same. WASD (Q/E, Shift) moves
the camera while orbiting too, carrying the orbit's centre.

Test commands: `editor pick` selects what is in the middle of the view, `editor click <x> <y>`
plays a real click (window points) through egui, `editor turn <degrees>` turns the selected map
models and geometry about z, `editor grow` selects touching pieces.

The editor opens on spawn; if the world is up and nothing will take the player for 20 s, it opens
anyway.

Not yet: retail copies of NX1/MW3/BO1/COD4 maps (pieces need an IW4 host), lights and triggers,
2D top/front/side views,
a viewport cropped to the space between the panels (the scene renders the whole window behind
them).

`water` blocks draw their top in the host's water material (no collision; MW2 has no
swimming).

#### Editor additions (2026-11-24)

- **Gameplay pieces** (`layout::Objective/Pickup/Volume`, `sandbox/gameplay.rs`, `sim/src/map_pieces.rs`):
  Domination flags (2+), bomb sites (exactly 2) and the S&D bomb become the triggers and site crates
  the modes read, so a sandbox map plays as dom/dd/sd (`IW4L_GAMETYPE` on a sandbox zone; the
  launcher's Sandbox start has a mode). Weapon pickups respawn (max 10). Kill, teleport and jump-pad
  volumes; ladder blocks (`SURF_LADDER`); spawns with a team. On an MW2 map edited in place, 2+ flags
  or 2 sites replace the map's own; fewer join them.
- **Lights** (`layout::Light`, `render_fx::MapDlights`): omni lights drawn as dynamic lights, live
  while editing; the 4 nearest show (MW2's limit).
- **Shapes**: `shape` stairs / cylinder / arch, per-side looks (`sides`), `texture_scale`.
- **Prefabs**: `iw4l-artifacts/sandbox/prefabs/<name>.json`, Edit → Save selection as prefab, Assets → Prefabs.
- **Thumbnails**: `iw4l-artifacts/sandbox/thumbs/<model>.png`, made by photographing each prop in game
  (Make thumbnails; "every map" opens each MW2 map in turn). Shared by all maps.
- **Edits in place with blocks**: blocks draw as models with collision added to the existing map.
- **Test / Play**: Test (F5) opens a second window in Sandbox rules, no countdown, cheats on;
  Shift+F5 or right-click → Test from here spawns there (`force_spawn at`). Play uses the toolbar's
  mode and bots. Both start muted unless View → Sound in Test / Play windows (`IW4L_MUTE=1`).
- **Selections**: wires (long thin faces) are pieces of their own; a piece wider than 1024 units is
  cut on a 1024 grid (G takes in the next part). Older edits of map geometry named for the old
  pieces are skipped.
- **Outliner**: Groups (folders, Ctrl+G / Ctrl+Shift+G; `group` in the file), Gameplay, Lights,
  Spawns, Blocks, Props, Map geometry, then map models by type or by area; lock (Ctrl+L) makes a
  piece unclickable in the view.
- **No Build button needed**: Auto builds 2 s (View: delay) after changes to blocks or map
  geometry rest; lights, props and gameplay pieces were already live.
- **Autosave** every 60 s of unsaved work to `iw4l-artifacts/sandbox/autosave/`; a newer autosave is
  offered on open. **History** (Ctrl+H) lists undo steps; click one to go back or forward to it.

#### Editor additions, round 2 (2026-11-24)

- **Maps that load with no world** (CoD Online variants in MW2's `zone/dlc`: `*_long`, `*_tropical`,
  `*_sh`, `mp_storm_spring`, `mp_cross_fire`) are left out of map lists:
  `asset_transport::UNLOADABLE_MP_MAPS`, and the same list in `mac-launcher/launcher.m`.
- **Test** gives a G18. Test and Play load a temporary copy of the draft.
- **No auto-build**; autosave can be turned off (View).
- **Copy / duplicate map models**: a map model copies as a prop of its model (Cmd+C/V/D; macOS
  sends these as egui Copy/Cut/Paste events). Map geometry can't be copied.
- **Asset browser**: category column with counts, ★ favourites (right-click; `favourites.txt`),
  recent, sort by name/size/type, size filter, prefabs as picture tiles by folder.
- **Arrange**: align, spread, mirror on X/Y/Z (inspector or Edit → Arrange); Cmd-drag a side
  handle to resize both sides.
- **Shapes**: `sphere`; **tint** (`tint: [r, g, b]`, the world vertex colour).
- **Prefabs**: `folder/name`, a picture saved beside each (`<name>.png`), starter kits in
  `prefabs/starter/` (written once).
- **Effects and sounds** (`effects: [{fx, origin, angles}]`, `sounds: [{alias, origin}]`): joined to
  the host's CreateFX loops at load (`audio/src/ambient.rs`); pickers list the match's effect
  names and sound aliases. They show after Build.
- Wires show as their faces, not a box.

#### Editor additions, round 3 (2026-11-24)

- **Prop library across maps** (`sandbox/skins.rs`): the skin index (version 3,
  `skin_index.json`, built in the background the first time the editor opens) lists each zone's
  prop models too. A map's props whose models the host lacks are borrowed at load from the
  smallest map that has them (`sandbox::library_wants` → `skins::set_library` before each load;
  the resident walk is reused only when it already borrowed them). Assets → 🌐 Other maps; placing
  one saves and builds the map.
- **Moving props** (`layout::Mover`, `sim/src/movers.rs`): offset and/or turn over seconds, set off
  by use, touch, or looping; presets Door, Gate, Lift, Slider in the prop inspector.
- **Trigger volumes**: on each entry give a weapon, fill health, and set the moving props of a prop
  folder going (`group`, hashed for the sim).
- **Match rules** (`settings: {score_limit, time_limit}`): over each mode's own (not Sandbox; bomb
  modes keep their round clock). Inspector, nothing selected.
- Prefabs keep effects and sounds.
- **Loose props** (`loose: true`): start un-frozen in play (held while the editor has the match).
- **Starting guns** (`settings.primary` / `secondary`): replace each class's primary / secondary at
  spawn, in every mode (Match rules in the inspector).
- **Map packs** (`sandbox/pack.rs`): File → Export map pack writes `<map>.jmodmap` (the map file and
  its picture) to `iw4l-artifacts/sandbox/packs/`; File → Import map pack lists that folder and
  unpacks into the maps folder (an existing map goes to `.json.bak`). A pack that is new or newer
  than its `<pack>.imported` stamp is unpacked when the game starts (`pack::import_new`), and the
  macOS launcher unpacks packs itself: **Import Map…**, or a `.jmodmap` opened from Finder.
- **Top view** (T): straight down on the selection. **Map pictures**: View → "Use this view as
  the map's picture" writes `<map>.png` beside the map file; jmod.app shows it beside the map list.
- **LAN map sharing** (`sandbox/share.rs`): a LAN host serves its current match snapshot on port 4434.
  The guest verifies the host certificate and loads the snapshot in memory. Models borrowed from other
  maps need the guest's own prop index (built when its editor first opens).

#### Editor additions, round 4 (2026-11-25)

- **Fix: big maps quit while loading** (Boneyard, Abandon with every game on): Bevy's GPU pass
  timing allocated Metal counter sample buffers until the device was lost. On Metal, timestamp and
  pipeline-statistics queries default to off. Set `IW4L_GPU_TIMING=1` to enable them (`bootstrap/src/plugins.rs`).
- Map sharing only fetches from a LAN address (private, loopback, link-local or `.local`), never
  in the editor: `.env`'s internet master is not a map host.
- **Bot paths**: volume kinds `bot_link` (a box at the take-off, `to` the landing, `both_ways`) and
  `bot_avoid`. `match_apply` hands them to the sim (`SimWorld::bot_links`, `bot_avoid`); the bots'
  bake seeds both link ends, adds `TraversalKind::Jump` edges (and region links), and drops the grid
  points inside avoid boxes (`bots::nav::apply_map_paths`). They are part of the nav digest, so a
  change rebakes. A bot at a jump link's take-off sprints and jumps. View → Bot paths draws the baked
  graph near the camera (`bots::BotNavShown`): walks green, drops dim yellow, links blue.
- **View modes** (View menu, `editor view …`): Lit, Unlit (`ColourDrawMethod::Fullbright`), Surface
  debug (the game's debug technique: a checker with normals, no textures), and a **Collision**
  overlay: the map's brushes near the camera (faces worked out from planes in the background),
  solid grey, player clip magenta, shot clip orange, water blue, glass cyan. Mesh collision
  (terrain patches) is not drawn. A true "lit but untextured" mode needs the renderer to swap
  colour maps under its bind caches, not done.
- **Hole patching**: a map-geometry piece's inspector has "Patch the hole" (a block filling the
  piece's original box, in its own material) and "Use its material for new blocks".
- **Terrain** (`Shape::Terrain`, `Block::heights`, (n+1)² heights above `min[2]`): drawn and solid
  as triangles through the park path (smooth normals, walls round the edges; mesh collision).
  Inspector: Raise / Lower / Smooth / Flatten brushes (hold the left mouse on the grid), radius and
  strength, detail 8–48 cells (resampled), Hills, Flat. Verified: a player dropped on hills stood at
  the grid's height.

#### Editor additions, round 5 (2026-11-27)

- **Untextured view** (View → "Untextured (lighting only)", `editor view untextured`): every map's
  material images get a 1×1 grey image appended (`assets::image_handles::EDITOR_GREY`, name
  `render_material::EDITOR_GREY_IMAGE`); with `render_material::UNTEXTURED` set, a colour-map
  sampler (semantic 2) binds it instead (`render_gpu` `resolve_uploaded_texture_binds`), and the
  flag is part of `BoundTextureKey` so cached binds never mix.
- **NX1 campaign maps in the editor**: `iw4l editor nx1:nx_<stem>`; their edits are
  `edits_nx1sp_<stem>.json` (a file name has no `:`, and `edits_nx_<stem>` is the multiplayer
  map's). `in_place::zone_of` maps the name back. Future Warfare.app's Map editor lists them under
  "Campaign maps".
- `editor thumbs maps <zone> …` photographs the props of the maps listed; an every-map run skips
  a map whose load fails (`frame::MapLoadFailed`) at once instead of waiting out its 150 s.
- **Prop pictures**: `editor thumbs nx1` / `nx1sp` run over Future Warfare's multiplayer / campaign
  maps; the every-map run waits for the new map's own prop list and skips a map not loaded in
  150 s. Long runs can wedge after a failed load; one game launch per map (`editor thumbs` with the
  map opened directly) is the reliable way. All NX1 multiplayer maps are done.
- **Faster editor loads**: `iw4l editor` leaves MW3's and BO2's weapon bundles out
  (`IW4L_IW5_WEAPONS=0`, new `IW4L_T6_WEAPONS=0`) unless they are set; Test and Play windows get
  them back (`IW4L_EDITOR_GUNS_OFF` marks it). With every game on they were most of a big map's
  minute-long open.
- **GPU loading**: wait while pipeline builds are pending. A terminal shader or pipeline build failure
  is recorded as a failed pipeline stage and the surviving draws can still render.
- MW2's folder holds CoD Online zones (fastfile versions 0x13c–0x168: mp_bloc, mp_cargoship,
  mp_nuked, mp_killhouse, mp_firingrange, …) that never load; the launchers now skip them by
  version, as the game's own map list already did.
- Terrain walls skip zero-area triangles where an edge meets the floor (unit tested).
- A scripted `editor cam` before the editor comes on is kept (it used to be replaced by the
  player's eye).
- Bot links and avoid boxes have unit tests (`bots::nav::map_path_tests`). On a link a bot jumps where
  the way ahead is blocked or floorless (not at the start box); verified in Domination with 8 bots
  taking a link onto a 32-unit ledge to a flag. A ledge above jump height (~39) needs a mantle,
  which bots cannot do.

#### Editor release fixes

- Test and Play open a temporary copy of the draft. Save or Build to write the map file.
- View → Map Check locates unavailable props, incomplete objectives, unsafe spawns, and bot links missing from the baked graph.
- Retail blocks are drawn as models using the map's model materials. Their collision is added to the existing retail world, preserving scripted entities, glass, and lighting.
- LAN map sharing uses the host's LAN certificate and the current match ID on TCP port 4434. Guests load the host's snapshot in memory. Local maps and edits remain available when playing locally. Use the same jmod build on the host and guests.
- The renderer uses the original SM3 binding requirements. GPU loading distinguishes failed builds from pending work. Metal disables GPU timing by default.
- The macOS launcher can switch a sandbox map between playing and editing. Select Original map to play a retail map as shipped for the current launch.

#### Editor additions, round 9 (2026-11-28)

- Assets → Other maps has a **Map** picker: all maps (each prop once) or one MW2 map's own props
  (`SkinIndex::zone_props`). Other games' props cannot be borrowed yet (borrowing walks MW2 zones).
- File → **Revert to saved**, **Restore the original map** (a retail map's edits moved to
  `<name>.json.removed`, map reloads as shipped; verified on Derail), **Bring back my edits**,
  **Quit** (asks Save / Don't save / Cancel when unsaved). Script: `editor revert|restore|bringback`.

#### Editor additions, round 8 (2026-11-28)

- **Hurt volumes** (Gameplay → Hurt volume, `hurt`, `damage` a second, default 20): lava, fire,
  gas — damage every half second while inside (`sim::MapVolumeKind::Hurt`). Verified: a player in
  a 200/s volume died and respawned.
- **Measure** (M, or View → Measure; `editor measure`): click two points; the line shows its
  length, run across and rise. Verified on Rust.
- **Multi-selection** adds, for blocks, texture scale, Not solid and Ladder; for props, one size
  for all (beside tint, look, spawn team and hiding map models).
- Live preview of unbuilt blocks: not feasible without renderer work (map models draw from an
  origin and rotation only, no scale, and each needs a game entity made at load) — dropped for now.
- MW3's remaining checkered surfaces: not refusals, not unrouted materials, not missing shader
  constants; left for a render-debugging session.

#### Editor additions, round 7 (2026-11-28)

- **Blocks on other games' maps** (`sandbox/block_models.rs`): such a map cannot be rebuilt whole
  (its world is not MW2's vertex format), so each block is drawn as a model of its own
  (`asset_world::rigid_skel_from_surfaces`, vertices by `asset_model::pack_model_vertex`) standing
  at the block's middle, in one of the map's **model** materials (`mc/…`, named for the look, else
  the one its models wear most; a world `wc/` material cannot draw on a model), and its collision
  brushes (boxes, ramp slopes, sphere/cylinder sides, a prism under each terrain triangle) are added
  where the map stands. Verified on BO1 Cracked: pillars draw, and a trace down stops on their tops
  (800) and on a ramp's slope. They are left out of the prop list (`sandbox_block_`).
- **Hidden geometry's collision on other games' maps**: a face drawn a little off its brush (BO1's
  facades) found none within 1 unit; now a second look within 12 (`OFF_BRUSH`). Verified: hiding a
  BO1 wall empties its 7 brushes.
- **Gun Game** as a mode (gametype `gun`): a free-for-all with the existing Gun Game rules on from
  the start; finishing the ladder now wins (first on the scoreboard, match ended). In the editor's
  Play menu and jmod.app.
- **SM3 bindings**: the experimental fallback for missing constants and vertex routes was reverted.
  Materials with incomplete bindings still use the refusal checker.
- `editor trace x y z` logs where a straight-down trace through players' collision hits.

#### Editor additions, round 6 (2026-11-28)

- **Buttons** (Gameplay → Button, volume kind `button`): a player in the box who presses use sets
  the moving props of its folder (`moves`) going, as a trigger does on entry
  (`sim::MapVolumeKind::Button`, handled in `movers::advance`). Verified: use pressed in a button
  set a folder's mover going.
- **Other games' maps in place**: `iw4l editor t5:mp_cracked` (and `iw3:`, `t4:`, `iw5:`, `t6:`).
  Their edits are `edits_<game>_<map>.json` (`in_place::edits_name` / `zone_of`, `OTHER_GAMES`).
  Such a map loads by its bare name, so `match_load` puts its game back from the zone file's version
  (`edit_zone`) before looking for edits, and the editor matches it by bare name. jmod.app's Map
  editor lists each game's maps under "Edit a <game> map itself". Opened: BO1 Cracked, WaW
  Airfield, COD4 Backlot, MW3 Bootleg, BO2 Dockside. Limits: **blocks** are left out on these maps
  (rebuilding them whole cuts the world as MW2's is laid out; BO1's came apart), with a warning;
  hiding map geometry hides its faces but its collision stays (BO1 tested). Map models and props
  edit as on MW2.
- **Capture the Flag and Headquarters on custom maps**: objective kinds `ctf_allies`, `ctf_axis`
  (one each) and `hq_radio` (two or more) make the triggers and HQ marks those modes read
  (`ctf_trig_*`, `radiotrigger` + `hq_hardpoint`, game object `ctf` / `hq`); placing them replaces a
  retail map's own. Spawns also carry the CTF classes. Editor Play and the launchers offer both
  modes. Verified: CTF and HQ matches load with bots on a test map (HQ kept both spots).
- **Blank prop pictures**: a picture all but black (a covered or locked-screen window gives no
  frame) is not written; the prop is tried again after 5 s, three times at most. 2,783 black ones
  from an unattended run were moved aside to be redone.

#### Editing with others watching (LAN, 2026-11-27)

"Host edits, others watch": launcher Start in → Map editor with LAN → Host runs `iw4l editor <map>`
as a LAN host (the master and map sharing start as for any hosted map). Friends join from the main
menu (FIND LOBBIES, then JOIN) and walk around or play in the map while the host edits:

- Props the host places, moves or deletes show for them at once (they are sim entities).
- A Build reloads the host's match; joined players follow into the new version (match epoch
  change) and, on that load, take the host's map file again (`share::take_hosts_map`: the sandbox
  map, `edits_<zone>`, or `edits_nx1sp_<stem>`).
- Only the host edits; the editor's top bar shows "hosting on LAN, N watching".
- Joined players are put back where they stood after a Build (`keep_watchers_in_place`: their
  positions are noted once a second while hosting, held over the rebuild, and restored by name a
  second after each spawns, with `ClientAction::Move`). Their view direction stays their own.
- Verified on this Mac with a local master: a joined player saw a prop the host placed live, and
  followed a Build into epoch 2. Joined players respawn at a spawn point after each Build.

#### Future Warfare (NX1) maps in the editor (2026-11-24)

- `iw4l editor nx_<stem>` (or `nx1:mp_nx_<stem>`) edits an NX1 map in place, like an MW2 map:
  `edits_nx_<stem>.json`, applied after `nx1_map::build` in every mode (`match_load.rs`).
- The map's own static models become live props (`asset_world::nx1_rigid_skel`: the drawn mesh as
  a rigid one-bone model with its map-local materials), so the asset browser lists them beside the
  MW2 donor's and they can be placed, copied and moved (Pitstop: 267 added, 346 in all). An NX1
  objective model the donor lacked now draws with the map's own model.
- Future Warfare.app: Start in → Map editor lists every NX1 map (marked "(edited)" once it has
  edits) and runs `iw4l editor nx_<stem>`; the map picture shows beside the list.

## Vacant After Hours

Open **Sandbox → Sandbox → Vacant After Hours → Start** (`sandbox_vacant_after_hours`).
Walk through the lit doorway in the mural office, follow the repeating hall to
its end, then turn left and walk up to the low barrier. The lit opening on the
right side of the overlook leads into the records atrium. Take the stairs down
and follow the far-right service hall into the waiting rooms. Weave through
the partitions toward the teal freight corridor, cross the annex bridge and
descend to the tiled loading bay. The amber passage beyond the basin returns
to the upper atrium landing. The map uses MW2's Vacant DLC.

## Physics gun

With empty hands, aim at a nearby prop and press **E** to carry it. Press **E**
again to drop it. With the Physics Gun equipped, hold **E** and move the mouse
to rotate a carried prop, or use **Alt + wheel** to resize it.

Gmod controls while carrying (LMB held): the wheel pushes and pulls (finer close in, quicker far
out); hold E and the mouse turns the prop instead of the view (sideways about the up axis, up and
down tilting it toward you; Shift as well snaps to 45 degrees); Alt + wheel or `[` / `]` resize it;
R turns it 45 degrees; RMB freezes it. With nothing carried, `sandbox turn <yaw> <pitch> [snap]`
and `sandbox size <steps>` act on the aimed prop. Props carry pitch, roll and a size step
(`sim::SANDBOX_PROP_SCALES`, 0.25 to 6; protocol 85); the grip stays on the spot of the prop it
caught as it turns or grows; each prop model has a collision box per size (`clip::append_props`),
linked turned with the prop; aiming, stacking and resting use the turned, sized box; the renderer
draws props with the snapshot's rotation and scale.


The physics gun is taken out from WEAPONS → Special → Physics Gun (`SandboxOp::Physgun`,
`sandbox physgun`); players spawn without it, and a real weapon, Empty Hands
(`SandboxOp::Unarm`) or dying puts it away (`world.sandbox_physgun`, in the snapshot). `sim::sandbox::advance_tools`: hold LMB grabs the aimed prop
and carries it at the distance it was caught (wheel pushes/pulls, `SandboxOp::Carry`;
stops short of walls); letting go throws it with the speed it was swung at; R turns a
held prop 45°; RMB while holding freezes it where it is, mid-air too. Aiming without
holding: R unfreezes, RMB deletes. `advance_props` gives loose props gravity (800,
MW2's g_gravity): they fall, fly when thrown, lose speed into walls and rest on the
world or on another prop's top; a resting prop rechecks its support every eighth
tick. Spawned props start loose; the map's own props start frozen. `frozen` and
`held_by` are in the snapshot (protocol 83). The beam (`console/src/physgun_beam.rs`)
is a swaying blue line drawn over the scene from the holder's hand to the prop, for
every holder. **WEAPONS → Special → Physics Gun** uses MW2's P90, with a blue
tint that brightens when it holds a prop. **Portal Gun (on / off)** uses MW2's M79.
Left click opens blue, right click opens orange, and `portalgun clear` clears both.
JMOD loads both meshes and their colour maps from the local MW2 installation.
The tools still work if their models are unavailable. `IW4L_PHYSGUN_MODEL` and
`IW4L_PORTALGUN_MODEL` can point to optional local OBJ folders.

Sandbox also: no "Modern Warfare 2" title logo (`rewrite_main` drops `logo_cod2`), no gametype
announcer or intro dialog (`audio` `policy/music.rs`), and players can leave the map: every
player-clip-only brush (`CONTENTS_PLAYERCLIP`) is cut down to the top of what is drawn inside it
(`sandbox/player_clip.rs`, at install): world surfaces but the sky, and static models. The ramps
over stairs and the boxes round railings, fences and props stay; the out-of-map walls and roof caps,
with nothing drawn inside, sink to the ground and are removed.

## Skins (SKINS tab, `sandbox skin`)

In JMOD, **Esc → Change Skin** opens the Sandbox picker with a temporary third-person
preview. **Back to Play** or **Esc** restores the gameplay camera. **Outfits → Team Default**
resets the body and head. The picker is also available under **Tab → SKINS**.

SKINS → **Outfits** is the catalog Create a Class → Appearance uses (`assets::outfit_catalog`,
every validated, non-excluded outfit): one tile per family (Price, Spetsnaz (Arctic), ...); a
family of several opens its variants (it searches them, `spawnmenu search <family>`). Typing
searches names and aliases ("spetsnaz", "juggernaut"); a campaign and a multiplayer copy of one
uniform read "(Campaign)" / "(MP)". Picking one is `sandbox skin <body>` with the matching head.

Customize: SKINS → Custom: This Map / MP / Campaign / Heads mixes any body and head. Any soldier body can be worn: this map's
(`BodyMeshCatalog::wearable_bodies`, multiplayer `mp_body_*` and campaign `body_*`), and every
other MW2 map's, campaign level's and Spec Ops mission's, marked "(loads)". Console:
`sandbox skin <body>` (a unique part of a name will do), `sandbox skin head <name|auto|none>`,
`sandbox skin reset`, `sandbox skin list`, `sandbox skin index [status]`.

The pick is a `SandboxOp::Skin` of name hashes (`sim::sandbox_skin_hash`, FNV-1a; protocol 86),
held per player in `sandbox_skins` and sent in the snapshot. The renderer looks it up in the
map's models (`render_anim::anim::remote_body::KitKey`), falling back to the team's kit; a skin
is prepared per weapon in hand the first time it shows (~0.1 ms). The pick is kept in
`iw4l-artifacts/sandbox/skin.txt` and worn again in each Sandbox match (`sync_skin`).

Soldiers from elsewhere (`assets::sandbox::skins`): each MW2 zone carries only its own factions,
so the index (`iw4l-artifacts/sandbox/skin_index.json`, built once in the background by
`sandbox skin index` or the SKINS tile: 73 zones, 291 bodies, ~75 s) says which zone holds each
model. Picking one adds it to the wardrobe (`wardrobe.txt`, newest first, six at most) and
reloads the map; a Sandbox load then walks each model's smallest source zone beside the map
(`lane::iw4::walk_soldier_donor`, seeded with the common material pool), keeps that body and
its matching head, prunes the zone's materials to theirs (`MaterialCatalog::retain_materials`),
decodes those images from the IWDs and adds the models as catalog extras (never a team kit).
A donor costs its zone's walk in parallel with the map's: 0.15 s (Spec Ops) to 5 s (`ending`).
The resident map is reused only for the same wardrobe. Campaign maps without multiplayer
bodies take their own soldiers as team kits.

Campaign skeletons lack multiplayer's `pelvis`, `torso_stabilizer`, `back_low` and `back_mid`;
played with multiplayer animations their torso folded backwards. `DObj` now evaluates those
tracks as virtual bones and composes them into `j_mainroot`, `j_spinelower`, `j_spineupper`
and `j_spine4` (`xmodel_runtime::dobj::SpineFold`), with multiplayer's bind poses derived from
the shared bones. First-person arms and hit boxes stay the team's. `IW4L_SKIN_DEBUG=1` logs each
posed body and head.

## Third-person free look

Hold Left Alt: the mouse turns only the camera (`ViewExtras::free_look`); in third person
(`thirdperson`, Faith's third person, Skate) it goes all the way round the player, so you can
see your skin from the front. Release and it eases back. `freelook <yaw> <pitch>` pins it.

## Spider-Man crawl and variety

The wall crawl holds each hand and foot where it landed on the wall (`Body::crawl_grips`); one
diagonal pair at a time steps once it falls 9 inches behind its rest place, lifting off the wall
in an arc to land ahead of where the body is going, and the hips bob with the step. The body
turns to face the way it crawls (head first going down or sideways), tipped 12 degrees chest-in;
the third-person camera stays at least 85 units off the wall, and any Faith third-person camera
is swept against the world so it never ends up inside a building. Each web picks a style (one
hand, both hands, a leg split), each release a trick (dive, spread, tuck, reach; off a fast web
a front flip, corkscrew or backflip), and a fall of 1.5 s or a trick ending near a stop lands in
a three-point superhero landing (`IW4L_SPIDER_LANDING_AFTER` overrides the fall, for tests).
`faith status` reports `Spider crawl` / `Spider wall run`; `IW4L_CRAWL_DEBUG=1` logs the posed
limbs in the body's frame.

## How a map becomes a world

`find_zone_file("sandbox…")` (`asset_transport::discover`) resolves to the host zone, keeping
the sandbox name. The host is walked (a reload reuses the resident walk), then
`assets::sandbox::build` (`match_load.rs`) replaces its world: `world.rs` meshes blocks on a
128-unit vertex grid, a one-cell DPVS (`nodes = [1]`) and a `wc/sky*` sky box; each vertex's
lightmap `u` is the sky it sees (48 rays, bounce for blocked ones) on a 64×4 gradient of the
host's open-ground texel, so rooms darken. `piece.rs` cuts pieces: host lit-opaque triangles
wholly in the box (own lightmap pages appended after the gradient) and brushes wholly in it,
moved. Faces buried in a solid block are dropped (a ghost block's at its centre), and tiles of one
material within ~100 m share one surface (`MERGE_CELL`; the renderer prepares per surface: Rooftops'
city went from 11.6k surfaces at ~60 FPS to 367 at ~110). `clip.rs` puts one brush per block, plus the pieces', in one leaf.
Only the host's sun survives; the row-less light grid always takes the sun-lit default.

## Props and the spawn menu

`props.rs` offers the map's xmodels that are not characters, view models or weapons;
`attach_props` (`match_apply.rs`) gives each a box brush + cmodel outside every leaf. A prop
is `sim::SandboxProp` in the snapshot (`meta_wire.rs`), a script mover drawn by `render_anim`
`sync_killstreak_scene_models` (eased toward each snapshot) and a linked brush
(`sim/src/sandbox.rs`). Every tab acts through `ClientAction::Sandbox`, so joined players
spawn too; NPC requests are logged in the sim and the host's bots serve them
(`serve_npc_requests`). Save, reload and map changes stay with the host.

Hold **Tab** (`+scores`) for the spawn menu (`console/src/sandbox_menu.rs`): PROPS /
WEAPONS / NPCS / ENTITIES / UTILITIES / MAPS. **Z** undoes your last prop. Skate is the
Skateboard tile or the N mod menu. Console: `sandbox prop|undo|clear|crate|map|save|
reload|new|unarm|carry|npc add|dummy|hold|here`; `r_renderscale <0.4..1>`,
`spawnmenu [open|close|auto|tab <name>|category <n>|click <n>]` (clicks run after --cmds).

## Performance notes (S.S.D.D. / big SP maps)

- The **Shadows** option also turns the sun shadow off (`sm_sunEnable`, checked in
  `render_frontend` `command_context.rs`): no sun caster bake, sun product or pass.
- Camera prepare lanes share the scene texture tables through an `RwLock` (hits only
  read-lock; they used to queue on one mutex per draw).
- `render_gpu::drawsurf::upload_belt`: prepare-time uploads (constant arena, pretess
  indices, HUD tess, skinned smodels, physgun) go through one `wgpu::util::StagingBelt`
  submitted right after `RenderSystems::Prepare`, instead of `Queue::write_buffer`,
  which makes wgpu create and free a staging buffer per call (a kernel round trip on
  macOS). `IW4L_NO_UPLOAD_BELT=1` turns it off.
- The Skate session load and map collision build run at utility QoS (macOS) while the
  player is in a map, so they don't take cores from the render thread; in the main
  menu, on the loading screen and while the player waits on the board they are boosted
  back to normal (`render_anim::skate::set_boost`, a QoS override on the worker).
  Terminal: preload 23 s, board ready about 2 s after spawning.
- `IW4L_STAGE_MARKS=1` logs a per-stage breakdown of every render frame over 25 ms.
- This AMD Metal GPU cannot time passes (no timestamp queries inside passes), so the
  bench's `gpu_*` rows stay MISS here; lower render scale is the GPU-side lever.

## MW3 files

`IW4L_GAMES` is the folder holding the game trees (here `assets/`, with `mw2_game_files_macos` and
`mw3_game_files`); each game is found by its own `common_mp.ff` version and reads its own `main/`.
MW3 needs only its `zone/` and `main/` (16 GB, copied from the Windows Steam install). With MW3
present every map also loads MW3's `common_mp` as a weapon bundle (MW3 guns anywhere): an MW2
map's load goes from ~10 s to ~19 s warm. `IW4L_IW5_WEAPONS=0` leaves it out. A map's first load
compiles its GPU pipelines cold (Seatown: about a minute), later loads hit the cache.

