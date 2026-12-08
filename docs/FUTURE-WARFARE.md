# Future Warfare development

This is a separate native Future Warfare project based on IW4L/JMOD. This
checkout (`future-warfare-maps`, branch `nx1-maps`) was cloned from
`jmod-nx1-maps` `codex/future-warfare`; Codex's NX1 weapon imports there are
merged in. Regular JMOD is independent and receives completed changes only
through deliberate integration, not through a shared executable or config.

The runtime is one native IW4L window, titled Future Warfare. No Xbox process,
UDP renderer bridge, or separate geometry viewer is required. Recompiled NX1
and the diagnostic viewer remain reference tools, not this game's runtime.

Current state: NX1 maps with IW4L movement, HUD and bots in local matches.
All 28 local MP maps are listed; 17 have run a match ([NX1-MAPS.md](NX1-MAPS.md)).
Modes: FFA, TDM, Sandbox and native ports of MW2's
Domination, Demolition, Search and Destroy, Sabotage, CTF and Headquarters.
36 base NX1 guns and their attachment variants are imported natively
([NX1-WEAPON-ROSTER.md](NX1-WEAPON-ROSTER.md), [NX1-WEAPONS.md](NX1-WEAPONS.md)).
Create-a-Class offers NX1's attachments (two per gun), MW3-style perk tiers and
deathstreaks, a D-pad-up equipment slot (claymore, C4, tactical insertion) and
three killstreaks, including NX1's Exosuit, Night Raven and remote mortar.
Each map fields its regional factions in NX1 suits and sleeves, named on the
scoreboard and spawn splash. NX1 maps use source score/ammo layouts and minimap
artwork with native match state; the HUD has PC, Xbox 360 and PS3 styles.
New profiles start with five loadouts based on NX1's multiplayer class table.
Remaining: online NX1 lobbies, NX1 perk Pro upgrades,
radar-jam layers, NX1-WEAPONS.md's weapon gaps, and killstreak stand-ins
(borrowed held items and missiles, no thermal or laze HUD, Night Raven circles
instead of its path). Campaign levels load in Sandbox only ([SANDBOX.md](SANDBOX.md)).

The native front end loads NX1's logo, soldier background, mode cards, FW fonts
and map loading artwork from the local fastfiles. Its layout follows the NX1
menus, but its actions run IW4L's local lobby flow, not the Xbox menu scripts.
Campaign shows as unavailable; Special Ops' card opens Sandbox. The original animated
carousel and Xbox LIVE services are not implemented.

Configure `IW4L_GAMES` for the MW2 donor data and `IW4L_NX1_ASSETS` for NX1
fastfiles. XMA weapon audio needs FFmpeg on PATH or `IW4L_FFMPEG`; decoded PCM
is cached locally. A failed source import is reported and keeps the MW2 loadouts.
Keep local `.env`, `IW4L_SETTINGS_PATH` and `iw4l-artifacts` in this checkout,
independent of JMOD. Game data may be shared read-only.

Build: `cargo build --profile play -p launcher --jobs 2`.
Run: `./play.sh` (menu, memory guard, bundled FFmpeg) or the Dock app in
[fw-launcher](../fw-launcher/README.md). Choose Multiplayer → Create Local Lobby;
Game Setup selects the map, mode and bot count. Create-a-Class: Primary →
nx1:ASSAULT RIFLES → ECR Phoenix, then up to two attachments.
Escape / controller Start → Return to Lobby preserves the local match setup.
Direct launch: `./play.sh galleria` (ECR and two bots) or `target/play/iw4l map
nx_sandstorm --cmds 'wait world; spawn assault; force_match_start; give
nx1:weapon/ecr_mp'`. Map support and limitations: [NX1-MAPS.md](NX1-MAPS.md).
