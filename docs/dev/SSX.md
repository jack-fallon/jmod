# SSX snowboarding

`render_anim::ssx` rides SSX (2012)'s own rider physics on a jmod map. The
physics comes from Project Avalanche (MnkyArts/ProjectAvalanche, commit
f51e61f, MIT): its crates are vendored in `ssx/` (their own workspace, like
`skate/`), with the few files they embed (`ssx/assets`, the Luau API defs).

## Files from the player

The tuning (`data/common/anim/anim_all.cba`: carving, air, landing, tricks,
surfaces) is read from the player's own Xbox 360 SSX files. Set
`JMOD_SSX_DISC` in `.env` to the folder holding `cache0.big`. The member is
unpacked and decompressed once into `Data/ssx/cache0/...`. Nothing of the
game ships with jmod. Without the files, SSX says so in the bottom bar.

## How it runs

- On the client that hosts the match, like Skate and the vehicles.
- The map's player collision (`skate::collision::triangles`) becomes SSX's
  `CollisionWorld` in its frame (y up, metres): clusters of 85 triangles,
  oriented so most flat faces face up. Built on a thread (about 0.3 s on
  Cliffhanger, 1.76M triangles).
- `rider::step_with` at SSX's 30 Hz (`DT_TICKS` 2), drawn between steps.
- The player is under external motion and put where the rider is; the body
  is posed standing sideways on the board (`ExternalBodyPose`).
- Chase camera (`third_person::set_chase_camera`): always facing downhill,
  16 degrees above the slope being ridden (12-65), looking ahead down the
  line. Its yaw follows the rider's travel while that goes downhill, else the
  fall line (averaged over a few seconds, so a halfpipe's walls cancel out);
  it holds in the air unless the travel still goes forward, and turns at
  most 140 degrees a second, so spins, riding switch, bails and sliding
  back never swing it round to face the rider uphill. It writes the view
  angles itself: the mouse and the right stick don't move it (the stick is
  for grabs, as in SSX). In the air it frames the rider rather than the run:
  the aim eases from the look-ahead back onto the rider, and the target is
  the drawn body's middle (`CAMERA_BODY_UP` of its height follows the body's
  up), so a flip, with the body hanging below the board, doesn't drop the
  rider to the bottom of the screen. Kept steady: the slope comes from the ground's normal along the view
  (held in the air) and eases slowly; the target moves with the rider's
  velocity and eases onto the rider (fast across, slow up and down), so 30 Hz
  steps and bumps don't shake it; a pull-in by the ground behind is instant
  but the way back out eases; the landing roll wobble and FOV punch are
  small. MW2's own third-person camera sits at most 22 degrees up, inside
  a 30-45 degree slope, and its pullback put it in the rider's head.
- Getting on waits for the player's first movement frame: pmove does not run
  under external motion, and a player whose legs animation was never written
  is not posed at all (the rider was invisible from the main menu's SSX).
- Off the board: `ssx` again, death, a teleport, or leaving the world.

## Entry points

- No bots: the lobby adds none to the SSX course (`ui::menu_load`, by zone),
  whichever way it is loaded.
- Main menu **SSX**: when the player has MW2's snowmobile races, a screen
  (`ui::screens::ssx_maps`) offers SSX Peak and each installed race
  (`frame::SSX_RACES`); with neither race it loads the course at once.
  Either way the pick is `ssx:<map>` (`ssx:sandbox_ssx` for the course)
  through `begin_map_from_menu`, which loads it as Sandbox and puts you on the board at its spawns,
  the top of the run, facing down it. `ssx play [race1|race2]` in the
  console does the same. A map in `frame::SSX_RUNS` (Cliffhanger: the open face north of the
  cliffs) is moved to its run first instead.
- The course (`assets::sandbox::ssx_course`, `map sandbox_ssx`, "SSX Peak"),
  with seven grind rails (`RAILS`: steel fins 8 units wide whose tops run
  12-30 units above the snow, on the plateau, either side of the kicker
  line, before the pipe and on the runout),
  always built from code over Cliffhanger (sky, fog, snow and rock materials,
  pines, boulders, flags). One height function sampled into 4800-unit
  terrain tiles (40 cells a side): a start plateau with an orange gate, a
  32 degree face with low rollers, a kicker line (lips 70, 130, 210 units;
  ramp blocks set into the slope), a big jump (300) onto a 35 degree
  landing, rollers, a 13000-unit halfpipe (flat bottom 1000 wide, 900
  quarter circles) and a runout that climbs to a stop. Berms either side and
  the mountainside past them keep the rider in. About 150k triangles; SSX
  builds its world in under 0.1 s. Tune it in `ssx_course.rs` (`PROFILE`,
  `KICKERS`, `PIPE`); the file in `Maps/` is only a copy.
- The course dressing (`assets::sandbox::ssx_dressing`, about 1100 props
  and 60 blocks, all outside the riding line): a summit village (start arch,
  booths, tents, snowmobiles, snowcat, helipad with a CH-46, comm tower,
  dish), orange safety fence and sponsor boards along the berms, painted
  kicker lips, streetlights, a judges' tower and spectator camp at the big
  jump, wrecks on the mountainside (Hind, MiG, satellite, UAZ), helicopters
  in the sky, a halfpipe arch and deck banners, a finish arch and camp, and
  Cliffhanger's distant mountains past the finish and either side. Banners,
  posts and boards near the run are drawn only (no collision), and
  `the_riding_line_stays_clear` fails if any solid block or ground prop
  lands in the run (s 700-58000, |y| < 2320).
- SANDBOX tab: "SSX Snowboarding (on / off)" (`ssx`) on any map.
- `ssx [on|off|status|play [race1|race2]|debug]`, `ssx_key <tuck|brake|left|right|jump|boost|grind|grab_up|grab_down|grab_left|grab_right> <1|0> | off`.

## The snowmobile races

`so_snowrace1_cliffhanger` (Race) and `so_snowrace2_cliffhanger` (Time
Trial, between flag gates) are only entities on top of Cliffhanger.
`assets::snowrace` reads the start, checkpoints, line, flags and finish from
the player's own mission zone at map load; `render_anim::ssx` rides them
(`RaceRun`). What differs from the SSX course:

- **Push.** The run was made for snowmobiles: a valley climb and a long
  frozen lake lie between the slopes, where a board would stop. On a race
  the board is pushed along its heading up to `RACE_CRUISE` (90 km/h) unless
  you brake; downhill SSX's own physics goes faster.
- **Vehicle snow.** The jump's ramp, the canyon's walls and some of the snow
  are solid only to vehicles (`CONTENTS_VEHICLECLIP`), so races add those
  triangles to SSX's world.
- **The canyon jump** near the finish: MW2 throws its snowmobile over at 150
  mph. Its run-up pushes to `JUMP_CRUISE`, leaving the ramp at speed gives a
  lift (`JUMP_LIFT`), and air drag is off until you land.
- **Checkpoints.** Falling well below the course, or R / the top face button, puts you back
  at the last checkpoint passed. The clock keeps running; the controls bar
  shows it, and crossing the line shows FINISH and the time.
- **Camera.** It follows your travel everywhere: "down the hill" points
  backwards on the lake and the climbs.
- Race 2's flags have models only in its own zone, so that zone is lent to
  the loader for them (`snowrace::is_race_flag`).

`JMOD_SSX_AUTO=1` rides a race by itself, for checks. The same autopilot
rides both without the game, against the real zones:

    JMOD_PROBE_RACE=iw4:so_snowrace1_cliffhanger \
      cargo test --profile play -p render_anim ride_the_snow_races -- --ignored --nocapture

## Controls

SSX's standard controls. W tuck, S brake, A/D carve (in the air the same
keys spin and flip), Space (hold, let go) jump, Shift = SSX's right trigger
(boost on the ground once the meter has some, which tricks fill; tweak a
grab in the air), arrows = the right stick (grabs), Q signature, F = SSX's
left trigger (grind: holds the board to a ridge). Pad: left stick, A, right
trigger, right stick, left trigger, both triggers for the signature.

## Rails and grinding

SSX grinds on ridges its surface analysis finds in the collision, and its
rail class (`RAIL_CLASS` 2, which its rail test passes and the ground
tests still ride on) catches the board on its own, without the grind
button. `build_world` puts the triangles on top of the course's rails
(`ssx_course::rails()`) into rail-class clusters; everything else is class
0, where a ridge grinds only while F or the left trigger is held. The log
says `ssx: grinding at ... (rail true)` and `ssx: off the grind at ...`.

## Debug panel and animation

`ssx debug` (off by default) adds the rider's state under the controls line:
ride state and airtime, the input SSX gets, the boost meter, the trick
phase and type and the last trick, spin and flip angles, score. The body is
posed in code, turned with SSX's board frame (`alignment`: x the nose, y up),
so spins and flips show: knees bend in a tuck or a jump wind-up, it sits
back braking and leans into carves, legs tuck in the air, and a grab puts a
hand on the board (Indy, Mute, Melon, Stalefish, nose, tail). Everything is
eased (`Feel`): the board's turn is smoothed past SSX's own between-step
blend, knees, lean and tuck ease in, the arms rise and spread in the air and
swing ahead of a spin, a grab's hand reaches down over a moment and lets go
the same way (the fist closes with it), and a landing sinks the knees on a
damped spring, deeper after a longer drop. The upper body moves too
(`ExternalBodyPose::spine`, a turn of `back_low` and above): it twists into
a carve and ahead of a spin and bends over a tuck, a grab or a flip.
Riding fast, the board chatters over the snow and the arms sway slowly,
out of step.

The board is placed first and the limbs fit to it: the ankles are aimed at
the bindings and the grabbing hand at the board's edge, as points in body
space (`ArmReach` with `relative` 0), so the boots stay on the board
whatever the animation does with the hips (aimed from the hip before, they
went through the board in the air). Trick flourish on top:

- Grabs tweak the board under the feet (nose or tail up for nose and tail
  grabs, the board pushed out on its edge for Indy, Mute, Melon and
  Stalefish), partway at once and fully while SSX's tweak (Shift / right
  trigger) is held; the legs bend or bone out to stay on it. The free arm
  is thrown up and out, hand open.
- Spins wrap the arms in and lead with them; flips curl the body up.
- A landing flings the arms wide as the knees soak it up.
- Grinding swings board and body across the rail (a boardslide), arms out
  along it, upper body turned back down the rail.

The board is drawn with the body (`ExternalBodyPose::weapon_mesh`, appended
to the posed body's geometry by `remote_body::append_rigid_mesh`) in one of
the body's own materials, a dark one if it has one. Before, it took the
held gun's place, and in Sandbox you spawn unarmed, so it never showed.

## Tools

- `JMOD_SSX_SCAN=1`: writes `Data/ssx/heights.csv` (the top surface every
  20 m with its normal) when the world builds, for finding runs.
- `JMOD_SSX_AT="x y"`: get on the board at that point on the SSX course
  instead of the player's spot (tests: `-16300 -1000` is just above a rail).

## Trick feedback

Like the pilot's view, the ride is meant to feel fast and reward tricks:

- The view widens with speed (from 60 km/h, +12 degrees at 140) and more while
  boosting, with speed lines.
- In the air the trick builds in gold at the centre of the screen
  ("540 · BACKFLIP · INDY  1350"), with a swish for every half turn and a
  tick for each grab.
- A clean landing pops the trick and its points up in white, gold for a big
  one (1500 or more), with a sound, an FOV punch and a short camera wobble.
  Landing with the board far off the slope shows BAILED in red and scores
  nothing.
- Points: 150 a half spin, 400 a flip, 200 a grab, times (1 + half the
  seconds in the air). Every landing is logged (`ssx: landing after ...`).

Sounds are MW2's own aliases (`melee_swing_large`, `ui_pulse_text_type`,
`mp_card_slide`, `mp_obj_captured`) played through `frame::UiPlaySound`.
