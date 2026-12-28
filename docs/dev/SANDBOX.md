**SANDBOX** on the main menu first offers four groups (`ui::screens::sandbox_categories`):
Sandbox maps, Campaign & Spec Ops (`asset_transport::list_sp_maps`, names in
`sp_map_title`), MW2 Multiplayer (base + DLC), MW3 Multiplayer (`iw5:` maps, when MW3's
files are under `JMOD_GAMES`) and Other (every other map the menu lists). A group's list (`sandbox_list_*` screens) picks a map on the first click
(`GameSetupDraft::sandbox_pick`, previewed); START or clicking it again loads it in
the `Sandbox` mode. `map sandbox_<name>` loads
`Maps/<name>.json` (`map sandbox` = flatgrass; built-ins write theirs). The folder is
`JMOD_MAPS_DIR` (the launcher's: `Maps` beside the apps), else `Maps` in the working folder;
pictures are `Maps/Thumbnails/<name>.png`, a game map's edits `Maps/Edits/<zone>.json`
(`asset_transport::discover::sandbox_map_path`). Maps in Public Alpha 1's
`Data/sandbox/maps/` move there at start (`migrate_legacy_sandbox_maps`, and the
launcher's `moveOldMaps`).
Sandbox mode: no timer, score limit or class select; players spawn empty-handed
(`sim::SANDBOX_UNARMED_CLASS`). Map scripts don't run, so SP maps have no enemies; they
spawn at `info_player_start`. Also `sandbox map <zone>` / `JMOD_GAMETYPE=sandbox`.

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
- Debug: `blocking` names what stops you walking where you look; `JMOD_PERF=1
  JMOD_REFUSAL_LOG=1` logs refused draw classes and missing code constants.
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
[faith-runner](../../faith/README.md) controller (`render_anim::faith`): external motion like Skate,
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

Built-in map `ssx` (`map sandbox_ssx`, the main menu's SSX) is a snowboard course built from code
over Cliffhanger (`assets/src/sandbox/ssx_course.rs`): terrain tiles sampled from one height
function, ramp-block kickers, grind rails (narrow ramp blocks falling with the slope),
Cliffhanger's pines and boulders, and the event dressing in `ssx_dressing.rs`; see [SSX.md](SSX.md).
`JMOD_SANDBOX_LIST_PROPS=1` logs every prop a host offers with its size (like
`JMOD_SANDBOX_LIST_MATERIALS` for materials), to pick a new map's dressing.

Skate parks (`assets/src/sandbox/skatepark.rs`): a map's `parks` (`skate`, `origin`, `yaw`) place
converted Skate 3 maps (`<JMOD_SKATE_ASSETS>/../maps/<name>.skate`). Their visible triangles become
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
`crop_walls` that follow the ground along each side. ~480k visible / 507k solid triangles. `JMOD_SKATE_FULL_MAP=1` drops the crop and walls: the whole district, hill and ridge as bare dirt (no trees), ~720k visible / 768k solid, edges open to the void. Faith's step-up does not climb mesh kerbs and stairs yet (mesh traces stay capsules). `faith check` there compares IW4's answers with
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
hides. `faith third [degrees]` puts the camera over the shoulder, orbited round the body. `JMOD_FAITH_DEBUG=1` logs bones, arm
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

## Movement styles (`movestyle`) and the grapple (`grapple`)

`movestyle <mw2|pilot|kz|bhop>` (cheats; N menu, spawn menu > Utilities) sets
`PhysicsTweaks::style` for the whole match (networked in `SetPhysics`, reset by `physics_reset`).
The code is `movement_iw4/src/styles.rs`, hooked into `pm_move` ahead of the retail air and walk
moves. Per-player state is `ClientMatchState::move_style` (`StyleState`), carried across ticks by
`sim::step`. Aliases: `titanfall`/`tf2`, `cs`/`csgo`, `surf`/`autobhop`, `default`/`retail`.

- **Pilot** (Titanfall-like; the numbers follow pilotframe's behaviour, our own code): runs 1.3x,
  jumps 1.4x higher, one double jump in the air, strong air control. Wall run: in the air with
  forward held, over 140 u/s, 16+ units off the ground and within 24 units of a wall to your side.
  It runs up to 360 u/s for up to 1.8 s, sinking more as it goes. Jump kicks off the wall and gives
  the double jump back; crouch or letting go of forward drops off, and the same wall cannot be
  caught twice in a row. Crouch at a run slides (a speed boost once every 2 s), and jumping out of a
  slide keeps the speed. The camera tilts away from the wall (`render_anim/src/style_cam.rs` into
  `ViewExtras::style_roll`; host only, since it reads the authority world).
- **KZ** (CS-like; numbers from CSMovementRust's behaviour, our own code): 250 u/s, Source-style
  friction and acceleration, air strafing (cap 30, accel 100), 57-unit jump, a fresh press for
  each jump. No sprint, mantle or fall damage, and landing keeps your speed. The sprint key walks
  instead (`MoveStyle::walks_on_sprint`, `StyleState::walk_key`, read before sprint is masked):
  130 u/s and no footsteps, as CS's shift.
- **Bhop**: KZ, but holding jump hops again on landing. Steep ramps surf.
- **MW2**: retail.

Counter-Strike mode (KZ and Bhop) also: no aiming down sights except with a scoped weapon (a
sniper; `MoveStyle::allows_ads`, masked in `sim::step` unless the weapon has an overlay reticle);
Counter-Strike's accuracy (`weapon_iw4::counter_strike_spread_factor`: 45% of the hip spread
standing still, 30% crouched, the full spread at a run, 2.5x in the air; a sniper from the hip
1.6x; `counter_strike_spread_degrees`: scoped, dead on standing still and opening up to the hip's
widest at a run), the same in the shot (`sim::combat`) and the dynamic crosshair; Counter-Strike's crosshair
(`frame::Crosshair::COUNTER_STRIKE`, in place of the player's own); the gun further out, right and
low (`CS_GUN_OFFSET` in `fpv_present.rs`); and a steady camera (`ViewExtras::cs_view`): no view
bob or landing dip, and the hands bob only on the ground. Retail bobs on a slope too steep to
stand on (`almost_ground_plane`); every style but MW2 counts that as air, so surfing is still.

Pilot mantle (`styles.rs`, `find_mantle` and `mantle_step`): in the air with forward held, facing
a wall within 20 units whose top is 20 units above the feet to 28 above the head, with room to
stand on it and a clear way up and across: the pilot rises at 620 u/s (gravity off) to the top,
then goes over it with the speed it came in with (at least 240 u/s). Any surface, unlike MW2's
own mantle, which needs a ledge the map marks (`SURF_MANTLE_*`) and stays on too.

Pilot feel (`render_anim/src/style_cam.rs`, host only): the view widens up to 10 degrees from 260
to 480 u/s (`ViewExtras::style_fov_add`) and punches out 6 degrees on a double jump, wall jump or
slide (3 on a mantle); a slide tilts the view 4 degrees; speed lines rush in at the screen's edge over 330 u/s
(`console/src/speed_lines.rs`). A wall run takes footsteps and bobs the hands as a run does (its
steps sound like concrete), and the double jump and wall jump make the jump sound (the jump kit
as metal).

`grapple [on|off]` (N menu, spawn menu > Utilities) turns on `PhysicsTweaks::gear` for everyone
(`movement_iw4/src/gear.rs`, Just Cause 2-like). Q, mouse 4 or the right stick click
(`buttons::GRAPPLE`, `frame::GearInput`) fires a hook up to 4000 units where you aim; it reels you
in at up to 1150 u/s. Arriving on a floor sets you down; on a wall it pops you up over the top.
Press again to let go and keep the speed, or jump off. Jump while falling opens a parachute (a
pilot's double jump and wall run come first): it sinks at 170 u/s and glides where you look
(faster with forward held); crouch cuts it away and landing packs it. The grapple tows you while
the chute is open. `gear_key grapple 1|0` holds the key for scripts (hold it 0.1 s or more), and
`movestyle status` prints the state.

The look (`render_anim/src/gear_view.rs`): while the hook is out or the chute is open, and 0.8 s
after, the camera goes over the shoulder (`ViewExtras::force_third_person`, 150 units back, 260
under the canopy) and the body is posed through `ExternalBodyPose` (gun hidden): reeling, the
body leans along the rope, the right arm thrown at the hook and the legs trailing; under the
canopy both hands are up on the risers and the legs hang and sway. The rope
(`console/src/rope_line.rs`) is a dark steel cable, as thick on screen as a 2-unit cable at its
distance, that shoots out in 0.12 s, sags a little and pulls tight, with a three-pronged hook. The
canopy (`console/src/chute_line.rs`) is a red-and-white ram-air wing, 240 units across, drawn as
rows of strokes each as thick as its share of the chord, with six risers to the hands.

Built-in map `movement` (`map sandbox_movement`, "Movement Playground"): a wall-run corridor
(plaster walls along +x either side of y = 0), alternating wall-jump walls to the south, a surf
wedge and tower to the south-west, a slide hill to the north-west, all on an 8192-unit floor.

Built-in map `skidrow_run` (`map sandbox_skidrow_run`, "Skidrow Run (Movement)", spawn menu >
SANDBOX): all of Skidrow (`mp_nightshift`, one whole-map piece, host models kept) with a course
over the solid city blocks south-west of it: start on the 1232 block at x -7232, y -4480 (two stacked boxes north of the
spawn to mantle up); a billboard east to run along; a girder ramp south; a brick chimney to wall-jump up the 1488 tower;
a slide bridge east onto a roof with a surf wedge; billboards over the streets south and east;
and a 2400-unit grapple tower at the crossroads (x -6336, y -5184) to parachute from. The blocks
north of the river are scenery with no collision, so the course stays south-west. Roof heights
came from `heightmap [step] [x0 y0 x1 y1]` (a console layout aid: the first solid height down
over a grid, logged); `JMOD_SANDBOX_LIST_MATERIALS=1` logs a host's world materials to pick looks
from. A built-in map is copied into `Maps/` the first time it loads and read from there after:
delete the copy after changing it in code.

The spawn menu's SANDBOX tab gathers the modes: Titanfall, Counter-Strike (KZ, Auto-Bhop / Surf),
Skateboarding, Faith Runner, Web Swinging, Just Cause, the portal and physics guns, a snowmobile
(`sandbox prop vehicle_snowmobile`: on a map that has one, such as cliffhanger, also on the tab),
and the movement maps.

Snowmobiles (`render_anim/src/vehicle.rs`): any model named `snowmobile` drives with jmod's own
`Handling::snowmobile` (320 kg, 125 km/h, quick, low grip mostly at the back so it slides, long
soft suspension) instead of a plain car, leans up to 16 degrees into turns with speed, and draws
its driver (`VehicleMode::rider_visible` lets the local body draw in
`occupancy/remote_body.rs`): seated, posed through `ExternalBodyPose`, hands on the bars, feet on
the boards, with a little engine bounce. A car still hides its driver.

Known gaps: `StyleState` is not in snapshots, so a remote LAN client predicts a pilot's wall run
and the grapple without it (expect corrections); the tilt, rope and chute are drawn only for the
host's own player.

`movement_iw4/src/ground.rs`: the kickoff branch of the ground trace was empty in the inherited
code. With ~1 ms ticks a running jump never left the ground on Sandbox maps (the next tick's
trace re-grounded it). It now clears the ground when moving up off it
(`sim/src/move_style_tests.rs::running_jump_with_short_ticks`).

Campaign maps in Sandbox (`sim::spawn::ground_spawn`): a player start buried in the world
(cliffhanger's sits in the cliff) is searched around in rings out to 512 units for room, instead of
refusing every spawn and leaving the player frozen. Falling 4096 units below the lower of the
world's floor and the lowest spawn kills the player (`kill_client` in `sim::step`), so a fall off
a campaign map respawns rather than falling forever.

## Map files (`assets/src/sandbox/layout.rs`)

JSON, one entry per line: `host` (MW2 zone lending sky, sun, materials; `JMOD_SANDBOX_HOST`
overrides), `blocks` (`min`, `max`, `look`: `grass`, `concrete`, `plaster`, `metal`, `brick`,
`wood`, `asphalt`, `dirt`, `water` or a host material; `ramp: "+x"|…` slopes the top),
`props` (`model`, `origin`, `yaw`), `spawns`, `pieces` (`from`, `to`, `offset`: a box of
the host's world) and `host_models` (keep the host's static models in the pieces). Maps are edited as files; in game you place
props (PROPS → Structures for walls, fences, barriers) and `sandbox save` writes them.
Props keep their tilt and size in the file (`pitch`, `roll`, `scale`; left out when 0/0/1).

### Map editor (`console/src/map_editor/`)

A traditional editor over a Sandbox match: `jmod-game editor [map]` (Flat Grass by default; sets
`JMOD_GAMETYPE=sandbox` and opens the editor on spawn), or F6 / `editor` in a Sandbox match. The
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

While the editor is up (and from launch with `jmod-game editor`, and through rebuilds)
`frame::EditorMode.active` mutes match sounds and music (`audio` drops alias plays, UI sounds and
menu music) and keeps the map's ambience at the editor's level (View → Ambience, the 🔊 slider; 0
while a play test runs); the game's HUD is off (`UiDraw(false)`, restored when the editor closes);
Esc never opens the pause menu (`retail_menu`). The camera catches the mouse where it is (no
centring warp, and the first three frames of motion are ignored), so taking hold never turns the
view. Alt + left drag orbits the selection (or what is in the middle of the view), the wheel zooms
the orbit; View → "Right mouse orbits the selection" (toolbar Orbit) makes right mouse orbit when
something is selected. The field of view (toolbar FOV, horizontal degrees) drives `FpvLens`.
Preferences (FOV, speed, ambience, grid, angle step, snap, orbit, outlines, spawns) are kept in
`Data/sandbox/editor.cfg`.

Play (F5, ▶) saves and starts a second game process on the map (`jmod-game map sandbox_<name>`,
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

Retail maps themselves (`in_place.rs`): `jmod-game editor mp_rust`, or File → New → "Edit an MW2 map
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
  the modes read, so a sandbox map plays as dom/dd/sd (`JMOD_GAMETYPE` on a sandbox zone; the
  launcher's Sandbox start has a mode). Weapon pickups respawn (max 10). Kill, teleport and jump-pad
  volumes; ladder blocks (`SURF_LADDER`); spawns with a team. On an MW2 map edited in place, 2+ flags
  or 2 sites replace the map's own; fewer join them.
- **Lights** (`layout::Light`, `render_fx::MapDlights`): omni lights drawn as dynamic lights, live
  while editing; the 4 nearest show (MW2's limit).
- **Shapes**: `shape` stairs / cylinder / arch, per-side looks (`sides`), `texture_scale`.
- **Prefabs**: `Data/sandbox/prefabs/<name>.json`, Edit → Save selection as prefab, Assets → Prefabs.
- **Thumbnails**: `Data/sandbox/thumbs/<model>.png`, made by photographing each prop in game
  (Make thumbnails; "every map" opens each MW2 map in turn). Shared by all maps.
- **Edits in place with blocks**: blocks draw as models with collision added to the existing map.
- **Test / Play**: Test (F5) opens a second window in Sandbox rules, no countdown, cheats on;
  Shift+F5 or right-click → Test from here spawns there (`force_spawn at`). Play uses the toolbar's
  mode and bots. Both start muted unless View → Sound in Test / Play windows (`JMOD_MUTE=1`).
- **Selections**: wires (long thin faces) are pieces of their own; a piece wider than 1024 units is
  cut on a 1024 grid (G takes in the next part). Older edits of map geometry named for the old
  pieces are skipped.
- **Outliner**: Groups (folders, Ctrl+G / Ctrl+Shift+G; `group` in the file), Gameplay, Lights,
  Spawns, Blocks, Props, Map geometry, then map models by type or by area; lock (Ctrl+L) makes a
  piece unclickable in the view.
- **No Build button needed**: Auto builds 2 s (View: delay) after changes to blocks or map
  geometry rest; lights, props and gameplay pieces were already live.
- **Autosave** every 60 s of unsaved work to `Data/sandbox/autosave/`; a newer autosave is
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
- **Shapes**: `sphere`; **tint** (`tint: [r, g, b]`, the world vertex colour, packed BGRA as IW4 reads it).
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
- **Sharing maps**: a map is its `.json` (and its picture); File → Open Maps folder shows them.
- **Top view** (T): straight down on the selection. **Map pictures**: View → "Use this view as
  the map's picture" writes `Thumbnails/<map>.png` in the maps folder; jmod.app shows it beside the map list.
- **LAN map sharing** (`sandbox/share.rs`): a LAN host serves its current match snapshot on port 4434.
  The guest verifies the host certificate and loads the snapshot in memory. Models borrowed from other
  maps need the guest's own prop index (built when its editor first opens).

#### Editor additions, round 4 (2026-11-25)

- **Fix: big maps quit while loading** (Boneyard, Abandon with every game on): Bevy's GPU pass
  timing allocated Metal counter sample buffers until the device was lost. On Metal, timestamp and
  pipeline-statistics queries default to off. Set `JMOD_GPU_TIMING=1` to enable them (`bootstrap/src/plugins.rs`).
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
- **NX1 campaign maps in the editor**: `jmod-game editor nx1:nx_<stem>`; their edits are
  `edits_nx1sp_<stem>.json` (a file name has no `:`, and `edits_nx_<stem>` is the multiplayer
  map's). `in_place::zone_of` maps the name back. Future Warfare.app's Map editor lists them under
  "Campaign maps".
- `editor thumbs maps <zone> …` photographs the props of the maps listed; an every-map run skips
  a map whose load fails (`frame::MapLoadFailed`) at once instead of waiting out its 150 s.
- **Prop pictures**: `editor thumbs nx1` / `nx1sp` run over Future Warfare's multiplayer / campaign
  maps; the every-map run waits for the new map's own prop list and skips a map not loaded in
  150 s. Long runs can wedge after a failed load; one game launch per map (`editor thumbs` with the
  map opened directly) is the reliable way. All NX1 multiplayer maps are done.
- **Faster editor loads**: `jmod-game editor` leaves MW3's and BO2's weapon bundles out
  (`JMOD_IW5_WEAPONS=0`, new `JMOD_T6_WEAPONS=0`) unless they are set; Test and Play windows get
  them back (`JMOD_EDITOR_GUNS_OFF` marks it). With every game on they were most of a big map's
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
- **Other games' maps in place**: `jmod-game editor t5:mp_cracked` (and `iw3:`, `t4:`, `iw5:`, `t6:`).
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

"Host edits, others watch": launcher Start in → Map editor with LAN → Host runs `jmod-game editor <map>`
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

- `jmod-game editor nx_<stem>` (or `nx1:mp_nx_<stem>`) edits an NX1 map in place, like an MW2 map:
  `edits_nx_<stem>.json`, applied after `nx1_map::build` in every mode (`match_load.rs`).
- The map's own static models become live props (`asset_world::nx1_rigid_skel`: the drawn mesh as
  a rigid one-bone model with its map-local materials), so the asset browser lists them beside the
  MW2 donor's and they can be placed, copied and moved (Pitstop: 267 added, 346 in all). An NX1
  objective model the donor lacked now draws with the map's own model.
- Future Warfare.app: Start in → Map editor lists every NX1 map (marked "(edited)" once it has
  edits) and runs `jmod-game editor nx_<stem>`; the map picture shows beside the list.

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
The tools still work if their models are unavailable. `JMOD_PHYSGUN_MODEL` and
`JMOD_PORTALGUN_MODEL` can point to optional local OBJ folders.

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
`Data/sandbox/skin.txt` and worn again in each Sandbox match (`sync_skin`).

Soldiers from elsewhere (`assets::sandbox::skins`): each MW2 zone carries only its own factions,
so the index (`Data/sandbox/skin_index.json`, built once in the background by
`sandbox skin index` or the SKINS tile: 73 zones, 291 bodies, ~75 s) says which zone holds each
model. Picking one adds it to the wardrobe (`wardrobe.txt`, newest first, six at most) and
reloads the map; a Sandbox load then walks each model's smallest source zone beside the map
(`lane::iw4::walk_soldier_donor`, seeded with the common material pool), keeps that body and
its matching head, prunes the zone's materials to theirs (`MaterialCatalog::retain_materials`),
decodes those images from the IWDs and adds the models as catalog extras (never a team kit).
A donor costs its zone's walk in parallel with the map's: 0.15 s (Spec Ops) to 5 s (`ending`).
The resident map is reused only for the same wardrobe. Campaign maps without multiplayer
bodies take their own soldiers as team kits.

Other games' soldiers come from a second index (`Data/sandbox/outfit_index_other.json`:
MW3, Black Ops, COD4, World at War and Black Ops II, ~40 s once) and are worn as `game:body`
(`sandbox skin t6:c_zom_tomb_dempsey_fb`). COD4 and WaW zones are walked by
`lane::iw3::walk_soldier_donor_iw3` (soldier models only; WaW's `char_*` names), Black Ops II by
`lane::t6::walk_soldier_donor_t6`: its multiplayer soldiers live in `faction_*_mp` zones, Transit's
and Buried's cast in the `so_z*` mode zones, which borrow their map zone's materials. WaW keeps no
player models in its multiplayer zones; its outfits come from the campaign and
Zombies zones. A body is borrowed from the smallest zone that also has a head for it.

The SKINS groups after Outfits are the catalog's sections: Soldiers, Characters, Zombies,
Civilians. Every outfit list has a GAME filter (L3 on a pad; `spawnmenu skingame bo2`).
Favourites live in the Appearance menu, not Sandbox: its FAVORITE button toggles the worn outfit
and TYPE: FAVORITES lists them (`outfit_catalog::{favourites, toggle_favourite}`, kept in
`Settings/Sandbox/favourites.txt`).

First-person sleeves follow the body worn in every mode. `skins::worn()` names each side's body:
Sandbox's SKINS pick on both, else the side's Appearance outfit (the free-for-all one on both where
there are no teams; `publish_appearance_wardrobe`). `skins::sleeves_for` picks a pair among all its
game has, by `asset_model::arms_for_body`: BO2's multiplayer classes as its class scripts dress them
(`t6_class_arms`), then the table of bodies whose name does not say (`DRESSED_ARMS`; add a row there
when a pair looks wrong), the closest name, and a stand-in (`STAND_IN_ARMS`). A game without a
usable pair takes MW2's of that unit (COD4's Marines, MW3's SEAL divers). Every one of the 1,319
offered bodies has a pair. The donor walk brings it in its own game's namespace, from the smallest
zone with it, whether or not that zone lends the body too. `viewhands_player_*` (scripted scenes) and
pairs with a gadget modelled on are never worn. The indexes (`skin_index.json` version 4,
`outfit_index_other.json` version 7) list each zone's sleeves (`IndexedZone::arms`), leaving out
those whose materials the zone only names (`sleeves_have_textures`): a gun held in them is not drawn.
Worn sleeves hold every game's guns, BO2's with their own clips too; for the dual wield of Black Ops
and Black Ops II they get the left-gun tag of those games' hands (`give_left_gun_tag`).
BO2's pairs are two weapons, `X_dw` and `X_lh` (`pair_t6_dual_wield`, five pairs). In both games'
pairs the left gun moves with the right on one trigger: one bullet a shot, one magazine, and the
muzzle flash at the right gun. The load logs `skin allies <game:body>: sleeves <pair>`.
Sleeves come at load: in Sandbox a body with other ones loads the map again
(`skins::body_changes_arms`), and an outfit picked mid-match has its own from the next map.

Scripted effect animations (`fxanim_*`) carry no bullet or grenade collision
(`bullet_collision::is_effect_animation`): Nuketown's dust devils had bone boxes 2000 units
across that ate every shot and grenade in three backyards.

The HUD's nearby-grenade indicator (`hud::grenade_indicator`) marks live frag, semtex, sticky,
Molotov and stick grenades within 256 units, by weapon name, since semtex shares an offhand
class with C4 and claymores. Cmd+Q exits through `ExitOnTeardown` (`bootstrap::launch`) when
winit tears the app down without an `AppExit`, instead of joining every worker on the way out.

Bots (Game Setup's bot options, or NPCS → Outfits / Pack tiles, `sandbox bots
default|any|soldiers|characters|zombies|civilians|pack <n|name>`) draw from
`outfits::bot_pool`: games, faction, a type (`BOT_POOL_KINDS`), or a team pack
(`BOT_PACKS`: COD4 Marines vs OpFor … BO2 ISA vs PLA, Zombies Survivors vs Undead). In a team
match each team wears its side of the pack; in free-for-all the bots wear either. A pack replaces
the other filters. Changing the pool dresses the bots again and, in Sandbox, loads the map to borrow
the new outfits.

Campaign skeletons lack multiplayer's `pelvis`, `torso_stabilizer`, `back_low` and `back_mid`;
played with multiplayer animations their torso folded backwards. `DObj` now evaluates those
tracks as virtual bones and composes them into `j_mainroot`, `j_spinelower`, `j_spineupper`
and `j_spine4` (`xmodel_runtime::dobj::SpineFold`), with multiplayer's bind poses derived from
the shared bones. Hit boxes stay the team's. `JMOD_SKIN_DEBUG=1` logs each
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
a three-point superhero landing (`JMOD_SPIDER_LANDING_AFTER` overrides the fall, for tests).
`faith status` reports `Spider crawl` / `Spider wall run`; `JMOD_CRAWL_DEBUG=1` logs the posed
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
  macOS). `JMOD_NO_UPLOAD_BELT=1` turns it off.
- The Skate session load and map collision build run at utility QoS (macOS) while the
  player is in a map, so they don't take cores from the render thread; in the main
  menu, on the loading screen and while the player waits on the board they are boosted
  back to normal (`render_anim::skate::set_boost`, a QoS override on the worker).
  Terminal: preload 23 s, board ready about 2 s after spawning.
- `JMOD_STAGE_MARKS=1` logs a per-stage breakdown of every render frame over 25 ms.
- This AMD Metal GPU cannot time passes (no timestamp queries inside passes), so the
  bench's `gpu_*` rows stay MISS here; lower render scale is the GPU-side lever.

## MW3 files

`JMOD_GAMES` is the folder holding the game trees (here `assets/`, with `mw2_game_files_macos` and
`mw3_game_files`); each game is found by its own `common_mp.ff` version and reads its own `main/`.
MW3 needs only its `zone/` and `main/` (16 GB, copied from the Windows Steam install). With MW3
present every map also loads MW3's `common_mp` as a weapon bundle (MW3 guns anywhere): an MW2
map's load goes from ~10 s to ~19 s warm. `JMOD_IW5_WEAPONS=0` leaves it out. A map's first load
compiles its GPU pipelines cold (Seatown: about a minute), later loads hit the cache.


## Environment, photo mode, Gun Game order, Minecraft Zombies (2026-12-13)

- `console/src/studio.rs`: the Environment panel (`env`) and photo mode (`photomode`).
  Time of day is a colour grade on the map's film vision (`FilmVisionView::select`) plus
  `MapFrameFog`, keyed by hour (`DAY_KEYS`). Maps have baked lighting and the sky is in the
  world's drawsurfs, so the sky is not swapped. Weather is a UI overlay: up to 420 particles
  projected from a 700-unit cylinder around the camera. Each 96-unit cell is traced upward once
  (`trace_world`, open if it hits SURF_SKY) to keep rain out from under roofs. Settings per map:
  `settings/Environment/<map>.txt`. Photo mode detaches the camera like the editor
  (`SimCamera.enabled=false`, local cmds off, `UiDraw(false)`) and pauses through
  `net::HostTimeScale`, which also backs `timescale`.
- `console/src/gungame.rs`: the Gun Game order window. Keys are saved in `settings/gungame.txt`
  and resolved to registry ids into `SimState::set_gun_game_ladder` (authority and
  prediction). `sim::modes::ladder()` uses that ladder when it is set, otherwise
  `GUN_GAME_LADDER`.
- BO1 extra weapons: `session_load/common_walks.rs::walk_t5_extra_weapon_zones` walks
  `common_zombie`, `zombie_theater`, `zombie_cod5_factory`, `zombie_pentagon`, `zombie_moon` and
  `fullahead` with the MP lane after BO1's own common walk; the material seed is passed along.
  163 weapons on a full install (probe: `cargo test -p assets --lib t5_extra_weapon_probe -- --ignored --nocapture`).
  The SP and zombies WeaponDefs parse with the MP layout. `WeaponFamilies::synthesize_t5_extras`
  makes each playable one (`is_t5_extra_weapon`) a family with no attachments. Their names
  come from `en_common_zombie` and `en_common` (`find_t5_localized_zones`). Bots skip them
  (`bot_loadout.rs`).
- Minecraft Zombies: `render_anim/src/minecraft_zombies.rs` (rounds, spawns through
  `ServerHandle::summon`, kills counted as hostiles near the player dropping) and
  `console/src/mczombies.rs` (`mczombies`, `mc`, Mystery Box / Pack-a-Punch via `give`, HUD).
  Not done yet: zombies digging through blocks, perks, wall buys, hellhounds as their own mob
  (spider rounds stand in).

### Follow-ups (2026-12-13, second pass)

- Snow and ash keep to a 360-unit cylinder 220 units up and 160 down around the camera, with
  flakes of 2 to 14 px (rain keeps the wide one); up to 700 particles.
- Player-clip trim (`sandbox/player_clip.rs`) counts script models (destructible cars and
  trucks, toys) by their placed boxes, so the clip round them stays: 82 more brushes kept on
  mp_complex.
- BO1 extra zones are sound sources (`asset_audio` `T5_EXTRA_SOUND_ZONES`): the weapon walk
  captures their aliases, and the bank takes them as donors.
- `WeaponFamilies::synthesize_t5_extras` leaves out `x_zm` / `zombie_x` when `x` is already a
  family or a campaign `x_sp` (`t5_zombie_repeat_stem`).
- `WeaponBuild::match_flashbangs_to_mw2`: non-MW2 flashbangs (explosion type 2) take MW2's
  radii and fuse; BO1's get `wpn_flash_grenade_explode`, which BO1 plays from script.
- BO1 guns with no sprint anims (zombies, campaign) play idle under a procedural sprint pose
  (`resolve_sz_xanim_edges`).
- BO1 campaign guns with campaign hands that aren't loaded wear BO1 MP hands
  (`resolve_fpv_mesh_edges`).
- `sim/src/wonder.rs`: Wunderwaffe chain (96-unit hit, 300-unit arcs, 4 arcs), Thunder Gun
  cone (1050 units, cos 0.82, knockback), 300 damage each hit; Winter's Howl cone (600, cos
  0.9, 55 damage); Wave Gun nearest player in a narrow cone (1500, cos 0.985, 300). PaP
  versions are the same.
- Balance (`WeaponBuild::balance_t5_extras`, run after `match_flashbangs_to_mw2`): BO1
  `_zm`/`_sp`/`zombie_` rows carry AI-scale damage (Sten 100, x4 head; zombies Python 1000).
  Each copies damage, falloff, hit multipliers, blast and pellets from its BO1 MP namesake
  (`t5_extra_donors`, MW2 fallback); WWII guns without one use `t5_extra_own_damage`
  (class donor + own near/far). Then each `upgraded` row copies all of that plus fire time,
  pellets, clip and ammo from its plain row (`t5_pap_base_names`). 123 rows, 49 PaP matched.
- Wave Gun / Zap Guns: Moon names their models `t5_weapn_raygun_moon_*_vm` / `_world`
  (BO1's misspelling); `asset_model::model_kind` now accepts the `t5_weapn_` prefix and the
  `_vm` suffix, so they load and can be given.
- Zombies dual wield: `pair_t5_dual_wield` only paired a left-hand partner ending `lh`/`lh_mp`,
  so `_zm` pairs (Zap Guns, zombies dual CZ75) drew no left gun; it now strips `_zm` and
  `_upgraded`. `retarget_t5_upgraded_models` also moves a PaP dual gun's left model onto its
  `_pap` variant.
- Ground snow: `render_frame::ground_snow` (set by Studio, eased in `update_weather`) feeds the
  `snow` field of the pass-shader hook in `render_gpu/src/drawsurf/minecraft_light.rs`;
  `mc_snow` whitens up-facing world pixels (normal from derivatives, view model excluded) with
  noise drifts, keeping the lit brightness. Blizzard fog/grade toned down.
- Pack-a-Punch camo (`apply_pap_camo` in `session_load/common_cache.rs`): BO1 gun materials
  with a camo slot (`0xbdba9390`) are copied as `<name>_pap` with colour and specular maps set
  to `camo_packapunch_spec` (BO1's `camo_packapunch_c` is near black; its look is in the
  gloss), and each `_upgraded` gun gets `<model>_pap` view/world models
  (`insert_variant` on the FPV and world weapon builds). 124 materials, 51 guns.
- Open: body/weapon lighting mismatch (not reproduced).

## Xmas Rust and vibemapping (2026-12-14)

`Maps/xmas_rust.json` is a retail copy of mp_rust (one whole-world piece, `host_models`)
dressed for Christmas. It was laid out by script, not by hand in the editor:

- **A map's own Environment**: `settings.environment` holds the `env` panel's `key = value`
  pairs as strings (`weather`, `intensity`, `ground_snow`, `overcast`, `fog_*`, `grade_*`, …).
  `studio::apply_environment` uses them when the player has no
  `Settings/Environment/<map>.txt` of their own (`map_own_environment`).
- **Overcast sky** (`env overcast`, `Environment::overcast`): `render_frame::overcast` →
  `McLight.snow.y` → `mc_overcast` in the pass-shader hook (`minecraft_light.rs`). Pixels past
  3500 units and above the horizon go to a grey cloud deck that keeps the clouds' light and dark.
  The sky is drawn on the far plane, so `mc_enter` also gives the pixel's direction and a
  `far` flag (the clip-space point is at infinity there).
- **Photo mode by script**: `photomode at x y z [yaw] [pitch]` (pitch up is positive) and
  `photomode shot <name>`. The shot now hides the panels for ~10 frames and queues
  `screenshot <name> !`: before, the screenshot waited behind any `wait` in `--cmds` and caught
  the Photo Mode window.
- **Spawn points**: `JMOD_LOG_SPAWNS=1` logs every spawn point at match install, to keep
  decorations off them.
- Layout: the decorations come from `mp_crash_snow` (`candy_cane`, `foliage_xmas_tree`,
  `giftbox_01`..`05`, `snow_tree_lights01`, `snowman`), borrowed through the prop library. The
  palms (`foliage_tree_palm_tall_2_static`) and tropical plants are hidden with `host_edits`
  (index = static model slot, as in `export-gltf`'s `#slot-` names) and replaced by Rust's own
  `foliage_cod5_tree_pine05_sm`. Ground heights came from the `export-gltf` world triangles.
  Shots are in `Screenshots/xmas_rust/`.

### Xmas Rust, second pass (2026-12-14)

- Retail copies keep each host script model's `gameobject`, `targetname` and `script_exploder`
  (`host_models::restore`), so the mode filter in `match_apply` drops bomb-site crates and other
  mode pieces outside their modes, as on the retail map.
- Prop collision: `PropDef::parts` (`props::fitted_parts`) cuts a prop into 4 height bands, each
  boxed round its own vertices, used when they fill under 80% of the whole box (a snowman's body
  over its wide base). `clip::append_props` writes one cmodel per scale with those brushes.
- `settings.multiplayer: true` lists a Sandbox map in Create Game / PLAY (the SANDBOX tab) as
  `sandbox:<name>`; `screens::launch_zone` turns it into its zone for every launch path.
- The Environment also applies on the class menu (`AppScreen::ClassSelect`).
- Layout rule: big decorations stand outside the perimeter fence; inside, only gifts under step
  height (18) at the foot of walls, 220+ units from spawns.

- Contrast pass: ground snow is `lum * 1.55 + 0.03` capped at 0.86 with drift shading (it used to clip
  to white), the overcast only greys the sky box (12000+ units or the far plane), not real hills, and
  ground snow starts settled when a map loads instead of building up from bare ground.
  Photo-mode shots skip the colour grade, so check grades with a plain `screenshot`.
- Steep faces get a patchy frost (`frost` in `mc_snow`), so far cliffs read as snowy rock.
- Inside dressing: candy canes (walk-through, `WALK_THROUGH`) flat to the wall beside each gift pile,
  and three dead-end corners with a small tree (scale 0.32, trunk-only collision), gifts and a glow.

## Xmas Nuketown, roof map, hold breath (2026-12-14)

- **Other games' maps as copies**: a Sandbox map whose only piece is the whole world, with
  `host_models`, over a non-MW2 host (`"host": "t5:mp_nuked"`) loads that map in place and puts
  the file's edits, props, lights and look on top (`sandbox::build_map` hands it to
  `in_place::apply`). Cutting pieces still needs an MW2 host (the paste used to leave an empty world
  and panic in `CM_AreaEntities`).
- `JMOD_DUMP_MAP_LAYOUT=<file>` writes an in-place map's world faces and placed models as JSON
  (layout planning where `export-gltf` is MW2-only).
- **Roof map** (`sandbox::roof`, `render_frame::roof_map`): at every match load the opaque world is
  rasterised from above into 512² heights round the spawns (+2500). With ground snow on and
  Minecraft off, it is packed into the snow pass's idle light volume and `mc_under_roof` keeps snow
  off floors indoors (see Xmas pass 3: carports and porches are snowed).
- Ground snow is `0.3 + lum * 1.2` (0.2–0.86), so dark ground (a lawn's bed) still snows white.
- Xmas Nuketown: 1040 host models hidden (lawn grass, flower beds, potted plants), leafy yard
  trees swapped for pines, a town tree down the south street, pines/snowmen/lit trees past the
  fences, candy-cane front walks, porch presents and a small tree in each house.
- **Hold breath**: `+sprint` also drives `+holdbreath` (MW2's "Sprint / Hold Breath"), so Shift and
  L3 steady a scope: `view_kick::hold_breath_scale` takes the idle sway to 0 for up to 4.5 s, then a
  1 s gasp (sway up to 3×) until the key is let go. Measured on the Intervention: frame-to-frame
  scope difference ~1000–1400 free, 28–103 held, ~1000 after the gasp.

## Xmas pass 2 (2026-12-14, after a playtest)

- Renamed: `Maps/xmas_rust.json`, `Maps/xmas_nuketown.json` ("Xmas Rust", "Xmas Nuketown");
  pictures in `Screenshots/xmas_<map>/before_after/`.
- **Props lit by the sun indoors**: BO1's grid hands every model the sun as its primary light, so a
  present in a garage was lit like one in the yard. `model_lighting_cache` drops the sun for any
  model the roof map covers (`RoofMap::covers`).
- **Snow on BO1 surfaces**: Black Ops' world shaders come from the DX translator (`DxVaryings`),
  which `minecraft_light::inject` did not know, so 64+ pass shaders had no snow (lawn squares stayed
  green). `inject_dx` patches them (directives such as `diagnostic(...)` kept on top).
- **Roof map**: a 3×3 grey opening drops thin things overhead (wires, branches) that kept snow off
  lawns in dots, and the test is 48 units (a lawn can lie 25 under paving beside it).
- Snow shading: low gain on the ground's lit colour (0.5 + lum × 0.7), blue-tinted shade, ripples
  and grain, so a lawn reads as snow and not white grass.
- Nuketown dressing: canes out of the front walks, into the planters, by the mailboxes and at the
  town sign; porch sconces lit; presents and a coloured glow at each yard pine; a third indoor pile.
- Bots no longer wear `t5:c_zom_snow_camo_fb_zt` (Call of the Dead's ice-climber zombie, drawn
  giant over a player-sized hitbox): in `OWNER_DROPS`.

## Xmas pass 3 (2026-12-14): snow on every outdoor surface, a festive neighbourhood

- **Snow indoors only stays off**: the roof map now keeps a second layer, `RoofMap::snow`, set only
  for texels that are *indoors*, and the shader's `mc_under_roof` reads that. Carports, porches,
  decks and patios are snowed edge to edge (no blocky roof-shadow edge). `roof::build` decides
  indoors per texel: roofed (48+ units under the top surface) and walled in, i.e. looking out
  along 8 directions at most one reaches open sky before a wall (a doorway). A wall is a steep
  triangle 40+ units tall whose foot is 64+ units below the roof over it (a roof's fascia or a
  beam does not close a carport). `tidy` then fills one-texel gaps and the texels a room's own
  walls stand in, and drops indoor scraps under 36 texels. `upload_roof` sends `snow`; `heights`
  (top surface) still serves model lighting (`covers`).
- **Props from MW3 and Black Ops**: the prop library looks a name up in the MW2 index, then in
  the MW3/Black Ops index (`other_index().source_of_prop`), and the donor walker lends it from that
  zone (it already walked IW5/T5 zones for bodies). Xmas Nuketown borrows `bw_christmas_light`
  (a string of bulbs, Boardwalk), `p_dsc_icicles_256` (Discovery), `dcburning_wwii_memorial_wreath`,
  and snowy pines from Contingency/Compact and `foliage_pine_bush_snow`.
- **Nuketown dressing**, all generated:
  - Eave lights: roof edges traced from the roof map (texels 90+ over the floor beside one 60+
    lower), straight runs fitted per house (RANSAC + least squares, gables keep their slope as
    `pitch`), a 1.5× string every ~150 units 6 out from the edge and a coloured light every ~160;
    icicle strips under the level eaves.
  - Wreaths in the front windows (window centres from the shutter hinges).
  - Hedges: strings along both sides of each boxy hedge, two rings of rising strings round each
    round one, a coloured glow inside.
  - A string on every picket and backyard fence panel.
  - A snowy pine wood (70 trees) out in the desert on every side, set on the terrain's top.
- The Boardwalk bulbs are the unlit model (Boardwalk lights them with effects), so they read warm
  white; colour comes from the map lights beside them.
- `extract_gpu_load_progress` logs a pipeline still waiting after 600 frames, and
  `consume_gpu_load_progress` lets the load through once the map's own set is warm and drawing and
  only stray pipelines have waited 5 s (the Winter Crash 90 s hang after a Nuketown match).


## Xmas pass 4 (2026-12-14, after a playtest)

- **Roof map on other maps**: Studio's snow had stopped settling on mp_estate (a skybox lid, not
  flagged as sky, roofed every texel) and on mp_dome (a layer under the whole map made every
  texel "roofed"). `roof::build` now ignores triangles wholly 2500+ (`CEILING`) over the
  highest spawn. A texel's floor (`low`) is the highest surface 48 to 600 (`STOREY`) units under
  its top, not its lowest surface. A look-out ray that runs its full reach under cover without
  meeting a wall counts as open, so wide canopies and layered plains are not rooms.
- **No snow on models**: snow from a pixel's facet normal made soldiers look faceted. Pass shaders
  for packed (model) vertices get `MC_SNOW_ON = false` (`minecraft_light::hooked`). World
  surfaces and the static models drawn with them (trees) keep it.
- **Walk-through decorations**: `christmas_light`, `icicle` and `wreath` props have no collision
  (`props::WALK_THROUGH`).
- Xmas Nuketown dropped the strings wound round its round hedges. The boxy-hedge strings ("Hedge
  lights") and the fence strings ("Fence lights") stay, walk-through, in their own outliner
  groups, so the editor's "Select all of 📁 group" plus Delete removes a set at once. The map is
  now hand-tuned in the editor, so the generator is no longer re-run over it.
- **Minimap on whole-host copies**: a pieces-built map whose single piece is the whole host at
  zero offset (Xmas Rust) keeps the host's minimap corners, north and compass.
- `JMOD_MUTE=1` sets Bevy's `GlobalVolume` to silent at app build, before settings are applied.

## Xmas Shipment (2026-12-15)

- `Maps/xmas_shipment.json`: a whole copy of `iw3:mp_shipment` (one piece covering everything at
  zero offset, `host_models`), loaded in place like Xmas Nuketown, with Nuketown's snowy
  Environment. Pictures in `Screenshots/xmas_shipment/before_after/`.
- Everything inside the arena is on the containers: strings round each roof edge that faces open
  air, icicles under the long sides, wreaths on the ends, strings across the two middle lanes
  roof to roof, presents/snowmen/two lit trees on the roofs. Lights along the arena wall, the
  depot tree, snowmen and lit pines outside the north fence, a snowy pine wood on open ground
  past the walls. The 529 green `foliage_litegrass_squareclump` are hidden (`host_edits`); the
  dry grass stays as stalks in the snow.
- The containers were measured off the world from above (`JMOD_DUMP_MAP_LAYOUT`): ground 192,
  roofs 298 (one high) and 406 (two high), the arena wall top 272.

## Map Environment defaults (2026-12-15)

- Environment panel → **Save as the map's default** / `env save map`: writes the Environment into
  `settings.environment` of the Sandbox map's file and drops the per-machine override
  (`Settings/Environment/<map>.txt`), which would otherwise win (`studio::save_env_to_map`).
- The map editor's save keeps the file's `settings.environment` (`Editor::file_now`); the editor
  never sets it.
- The colour grade stacks on the host's own film vision (contrast multiplies). Rust's vision is
  contrast 1.45 / brightness +0.15, so Xmas Rust uses contrast 0.75 / brightness -0.10.
- Fixed: the match intro's return to the map vision at the end of the countdown dropped the
  Environment's grade for the rest of the match. `FilmVisionView::preset()` lets the studio see it
  and put its own back.
- A Sandbox map that places props waits for the prop indexes (`skins::wait_for_indexes`) before
  choosing what to borrow. Without it a new install's first load of an Xmas map had no
  decorations: the index was still building in the background (~25 s, once).

## Starter maps in a release (2026-12-15)

The maps a release ships are `mac-launcher/defaults/sandbox/maps/*.json` and `Thumbnails/*.png`
(in git). The ones you edit in the game are in `Maps/` (git-ignored). `package.sh` runs
`mac-launcher/sync-starter-maps.sh` first, which refreshes every shipped map from `Maps/` when
yours differs (invalid JSON and maps rebuilt from code are left alone); `--check` only reports.
