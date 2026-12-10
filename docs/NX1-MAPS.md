# NX1 maps in the Future Warfare fork

All 28 local MP fastfiles are in the map picker. Pitstop, Lockdown v2, DeadZone,
Sandstorm, Border and Skylab are human-playtested; Asylum 2, Blank1, Galleria,
Stasis, Streets, Lockdown, Fallout, Import, Seaport, Meteor and Sandstorm UGV
have run scripted or test matches. Never loaded: bom, contact, leg_crash,
leg_over, leg_term, monorail, shipyard, subyard, ugvcontact, ugvhh, whiteout.
Direct launch: `map nx_<name>` (e.g. `nx_galleria`) or `map nx1:mp_<stem>`.
Existing MW2 gameplay remains the runtime; no recompiled Xbox process runs.
`JMOD_NX1_ASSETS` points to the original `.ffm` or `.ff` files (`.ffm` wins).
`JMOD_NX1_HOST` picks an MW2 donor map (`iw4:mp_rust` by default), which provides
gameplay assets and temporary material shaders. NX1 geometry, base collision,
spawns and breakable glass replace the donor level in the normal install.

BC1-3 colour textures stay block-compressed at up to 512 pixels per side; other
supported formats expand at up to 256, within a 128 MiB world-and-prop budget.
Images referenced from common_mp are resolved from that shared zone.
Equivalent colour-only materials share MW2 templates with neutral donor
normal/specular maps. Camera alpha/cull fields select compatible native colour
shaders; cutouts keep source thresholds and two-sidedness. Unlit prop effects
use matching unlit donor families. Exposure planes, tool materials and blends
without a donor shader (depth-feathered beams, flares) are hidden, not drawn.
Baked lightmaps become native ambient, directional and sun masks with source
pages/UVs and the NX1 sun; unbaked surfaces take their nearest baked
neighbour's averaged light. Unsupported lighting reports a donor fallback.
Camera-NONE materials with supported shadow states draw as shadow-only casters.
Each map's own sky cubemap is decoded onto the donor's sky shader.
Local spot/omni lights use MW2's linear falloff. Exact sky, source normal/specular
maps, multiply decals, glows, godrays, animated screens and vertex modulation stay
simplified or missing. Static props and unconditional scripted objects use
IW4L's model path at their first LOD, lit from a bounded source SH volume;
uncovered points keep reported donor lighting. LOD selection and full prop
collision remain open; some visible props are not solid yet. Bullets hit props'
render triangles inside the source collision boxes (solid boxes made invisible
walls in scaffolds and door frames); props without a drawn mesh do not block.
Scripted objects stay at authored poses with no destruction or animation;
mode-owned objects (bomb sites, bombs, flags, HQ radios) appear in their mode. Visibility uses a single-cell root and per-prop
frustum bounds, not source portals. Source film/glow and basic fog are
supported; non-neutral fog multiplication stays a gap.
Factions per map: Lockdown v1/v2 JSWC vs EC Space; Skylab, Meteor the same in
lunar suits; Border, Pitstop US vs Mexican Army; Sandstorm, Sandstorm UGV, Fallout
Rebels vs EC; Import, Seaport US vs Jakarta SWAT; all others US vs EC.
The compass image uses up to 1024 pixels per side with authored map corners;
score/ammo layouts and minimap frames are NX1's, while state, contacts and fonts
stay native. Radar-jam stencil layers are not imported.
DM, TDM and objective spawns and triggers are imported; template spawns use TDM's.
The lobby offers objective modes only where laid out; CTF and HQ stay greyed.
Imported maps launch local matches only; relay content admission is not supported.
Source files are read-only; an import error fails the map, never starting the
donor. `play.sh` stops above 10 GiB (big maps unchecked); no 60 FPS guarantee.
