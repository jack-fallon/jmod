# Campaign: what's in place and what's left

Upstream IW4L is starting MW2 campaign support (#117, #119). Here is where jmod is.

## In place

- **SP maps load** as worlds (Sandbox already plays them; see "Performance notes" in
  SANDBOX.md for S.S.D.D. and the big ones).
- **Bink videos**: `crates/formats/bink` decodes the retail `.bik` cinematics and loading
  movies (video and audio). Tested on `IW_logo.bik` and `airport_load.bik`.
- **SP weapons**: BO1's campaign weapons (`fullahead`: PPSh, STG-44, MP40, Mosin, Panzerschreck)
  load as weapons (see SANDBOX.md). MW2's SP weapons come with each SP map's zone.

## Left to do, in order

1. **Cinematic player**: draw `bink` frames into a full-screen UI image, play the audio
   through the game's mixer, skip on a key press. Start with the logo and loading movies.
2. **Level flow**: a mission list (map, loading movie, next mission) read from the SP
   `.csv`/`.str` tables in the zones, with `map <sp_map>` starting at the map's player start.
3. **Scripts**: SP missions are run by GSC (objectives, triggers, AI spawners, friendly
   squads). jmod has no GSC VM. Upstream builds missions by hand in Rust. Do one mission
   (e.g. `trainer` or `airport`) the same way: spawners from the map's entities, triggers as
   volumes, objectives on the HUD.
4. **AI**: the SP enemies need the bots' navigation with SP behaviours (cover, flanking, the
   `ai_*` animations from the map's zone).
5. **Saves**: checkpoints as a sim snapshot (the netcode already serializes the world).
