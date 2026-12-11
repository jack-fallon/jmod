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
  is posed standing sideways on the board; chase camera in third person.
- Off the board: `ssx` again, death, a teleport, or leaving the world.

## Entry points

- Main menu **SSX**: loads Cliffhanger as Sandbox (`ssx:iw4:cliffhanger`
  through `begin_map_from_menu`) and starts you at the run in
  `frame::SSX_RUNS`: the top of the long open face north of the cliffs
  (-58180, -7100), facing down it. `ssx play` in the console does the same.
- SANDBOX tab: "SSX Snowboarding (on / off)" (`ssx`) on any map.
- `ssx [on|off|status|play|debug]`, `ssx_key <tuck|brake|left|right|jump|boost> <1|0> | off`.

## Controls

SSX's standard controls. W tuck, S brake, A/D carve (in the air the same
keys spin and flip), Space (hold, let go) jump, Shift = SSX's right trigger
(boost on the ground once the meter has some, which tricks fill; tweak a
grab in the air), arrows = the right stick (grabs), Q signature. Pad: left
stick, A, right trigger, right stick, both triggers for the signature.

## Debug panel and animation

`ssx debug` (on by default) adds the rider's state under the controls line:
ride state and airtime, the input SSX gets, the boost meter, the trick
phase and type and the last trick, spin and flip angles, score. The body is
posed in code, turned with SSX's board frame (`alignment`: x the nose, y up),
so spins and flips show: knees bend in a tuck or a jump wind-up, it sits
back braking and leans into carves, legs tuck in the air, and a grab puts a
hand on the board (Indy, Mute, Melon, Stalefish, nose, tail).

## Tools

- `JMOD_SSX_SCAN=1`: writes `Data/ssx/heights.csv` (the top surface every
  20 m with its normal) when the world builds, for finding runs.
- `JMOD_SSX_BOARD=1`: draws a snowboard mesh in the gun's place
  (`ExternalBodyPose::weapon_mesh`). Off by default: with it, the rider stops
  drawing (and frames can go black) once riding. Open.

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
