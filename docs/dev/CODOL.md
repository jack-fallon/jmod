# CoD Online (1.1.1.13) port

Goal: run Call of Duty Online on jmod's engine as a third edition (beside jmod
and Future Warfare), with its own app in `mac-launcher/`. The player supplies
their own CoD Online 1.1.1.13 install (with or without the offline patch);
nothing from it is shipped, the keys included.

## Status (2026-12-19)

Done: `crates/formats/fastfile_codol` reads every file container of the game,
and jmod's MW2 loader (`fastfile_iw4`) streams CoD Online zones in its
CoD Online mode (below): **159 of 195 zones load completely, including 51 of
58 multiplayer maps and 3 of 6 zombies maps** (asylum, prototype, zombie
training). Every weapon and weapon attachment in the install loads.

- **Zones** (`.ff`): both kinds decrypt and inflate. On the test install, all 195
  zones in `client_shipRetail/{patch,chinese}` decoded (stock signed ones with
  every block hash checked) and all their asset directories parsed: 129,415
  assets, no failures. mp_rust: 51 MB image in 0.4 s (release).
- **Packs** (`.iwd`): encrypted names and data decrypt; every entry of
  `iw_image_00`, `iw_model_00`, `iw_config_00`, `iw_sound_09` read with a good
  CRC. All 79 packs in `main/` open. `sh1x_svr_scripts.iwd` (the offline
  patch's) is a plain zip.
- **Keys**: found at run time in the player's `codoMP_client_shipRetail.exe`
  (stock and offline-patched exes have the same key), with no exe offsets in
  the code. The zone key is the one 2048-bit PKCS#1 private key in the
  exe; the IWD key is the 256-byte blob near it that the zone key opens to 24
  bytes. Both take under a second.

Tools (examples, not part of the game):

```bash
cargo run --release -p fastfile_codol --example codol_zone -- <game> <zone.ff>... [--out <dir>]
cargo run --release -p fastfile_codol --example codol_assets -- <dir>/<zone>.zone [--peek rawfile]
cargo run --release -p fastfile_codol --example codol_iwd -- <game> <pack.iwd>... [--check] [--out <dir>]
cargo run --release -p fastfile_codol --example codol_iw4_probe -- --game <game> <zone.ff>
cargo run --release -p asset_transport --example iw4_zone_check -- <mw2 zone.ff>...   # MW2 regression check
```

`codol_iw4_probe` streams a zone through the MW2 loader one asset at a time and
checks against CoD Online's directory that each asset ends exactly where the
next starts; on the first mismatch it prints the last allocations.

## The MW2 loader's CoD Online mode

`ZoneStream::set_codol(true)` (x86 only). Everything else is MW2's x86 layout.
`ZoneStream::layout3(x86, x64, codol)` gives the differing offsets; nothing
changes when the mode is off (checked: MW2 mp_rust, mp_terminal, common_mp and
patch_mp still stream to the end).

| What | MW2 (x86) | CoD Online |
|---|---|---|
| Asset table entry | 8 bytes (type, ptr) | 16 (type, offset, ptr, size); ptr at +8 |
| XModel | 304 | 360: `noScalePartBits` 8 words (+8); LOD info 56 (+12 each); fields after the LODs +56 |
| XModel LOD | 44 | 56: one more pointer at +12, a string streamed after the LOD's surfaces |
| XModelSurfs | 36 | 48 |
| XSurface | 64 | 84: a u16 at +2, counts at +4/+6, 32-bit base indices, tri indices +16, vert info +20, verts0 +32, vert list count +40, vert list +44 |
| GfxImage | 32, name at 28 | 36, name at 32 |
| Image load record + pixels | temp block | **virtual block** (both). Getting this wrong shifts every later back-pointer in the world asset; with it, each fully read zone's virtual block ends exactly at the header's size (154 of 160; the 6 that don't are menu/locale zones) |
| PhysPreset | 44 | 68 (same pointers) |
| GameWorldMp | 8 (name, glass) | 84: 76 bytes of unstreamed path-data-shaped fields, glass pointer at 80 |
| FxImpactTable | 15 rows | 16 rows |
| snd_alias_t | 100; curve 80, speaker map 96 | 108; curve 88, speaker map 104 |
| LoadedSound | 44; data at 40 | 48; data at 44 |
| FxElemDef | 252 | 260 (8 more at the end) |
| Code constants (technique arguments) | MW2's numbering | three extra constants: CoD Online's number is MW2's +1 from 0x16, +2 from 0x21, +3 from 0x3d; samplers unchanged. The loader rewrites them to MW2's (`codol_code_const`), checked on 33,604 arguments of same-named technique sets (`TECH_DUMP=1` on `codol_iw4_probe` and `iw4_zone_check`). Wrong numbers had materials refused (pink checker) and palm props drawn green |
| FX element types | trail 3 … runner 12 | two new types at 3 and 4; trail is 5, every type from trail on is MW2's + 2 |

Same as MW2: rawfile, stringtable, material, techset (with shaders and vertex
decls), com_map, fx_map, lightdef, gfx_map (the whole world: 41 MB on
mp_rust), col_map_mp, xanim, sound curves, PhysCollmap.

### Weapons

MW2 streams a WeaponCompleteDef (116 bytes) and a separate WeaponDef (1668).
CoD Online streams one flat **3068-byte record**; its pointer fields are
listed, in streaming order, in `fastfile_iw4/src/load/weapon_codol.rs`. In
short: four strings (name, display name and two more), nine models
(0x10–0x30), three lists of 48 animation names (0x80–0x2bc), view and world
muzzle flashes (0x35c, 0x360), 49 sounds (0x364–0x424), the bounce sounds
(one per surface type, 31 as MW2), four shell-eject effects, reticle,
heartbeat, HUD-icon and scope materials, ammo names, the dropped weapon's
PhysCollmap (0x758), the projectile model, effects and sounds, the AI
accuracy graphs (names, points, u16 counts at 0x9b0/0x9b2), turret hints,
rumbles, the tracer (0xaa8), the turret sounds (same order after the tracer
as MW2) and the D-pad icons (0xb90–0xb98). A pointer in any other field
stops the load with `ZoneError::UnmappedPointer`, so a missed field shows
up instead of misreading the stream.

**Weapon attachments** (CoD Online's asset type 43, loaded by
`fastfile_iw4::load_codol_asset_at`): a 12-byte header (name, count, list),
then `count` 12-byte overrides (weapon record field, kind, value). Every
inline value is text, such as `[=] 1.25`, `[+] -150`, `[r] <w> <w>_reflex` or
a sound or material name.

Effects: CoD Online's FxElemDef is 8 bytes longer and its last field (256)
is an effect name, streamed when set (seen on its new element type 4, e.g.
`dst_electronics_sparks_lg`). Element types 3 and 4 are new; 3 is still read
as a sprite, which is unchecked. Vehicles: MW2's VehicleDef with every field
from byte 400 on 8 bytes earlier (788 bytes; turret weapon 404, surface
sounds 572..692).

Menus: CoD Online's menuDef has 4 more bytes before the item count (MW2's
fields 172..280 sit 4 later; the window and the item list's itemDefs are
MW2's), and its Statement is 20 bytes (MW2: 24; count, entries and
supporting data at MW2's offsets). common_mp now reads to the end with every
block's size matching its header.

Survey (`codol_iw4_probe` over the install): 184 of 195 zones and all 61 MP
map zones read to the end. Open (where the other 11 stop): standalone
**xmodelsurfs** (8), **structureddatadef** (2), one zombies **weapon**. Fields jmod's *consumers* read from loaded
headers (image sizes, fx element fields, xmodel bits) still
use MW2 offsets: rendering CoD Online assets needs those checkers too.

**Translated in place (2026-12-19).** `weapon_codol::load_weapon` rewrites
the record into MW2's layout before streaming: the WeaponCompleteDef at +0,
the WeaponDef at +116, then the lists MW2 points at (gun and world models,
three animation lists, notetrack lists, bounce and location-damage floats)
and extra slots for CoD Online-only pointers. Each pointer then streams in
CoD Online's order into its MW2 slot, so `WeaponBuild::capture` and the
model catalogs read CoD Online guns unchanged. The byte runs were matched
over 90 guns both games have. CoD Online's 0x28 (magazine models such as
`mag_default_*_vmgun`) is not MW2's rocket model and sits in an extra slot.

**Guns in a match (CoD Online edition).** `walk_codol_weapon_bundle` reads
`common_gametype_mp` (its 187 MP weapons; common_mp has none) under the
`codol` namespace, and Create-a-Class lists CoD Online's guns, then MW2's.
`load_zone` reads past CoD Online's own asset types (attachments, 43).
Pieces that live elsewhere:

- **Streamed surfaces.** Most gun models keep no surfaces in the zone: a
  LOD's extra string names `models/<name>` in the `iw_model_*.iwd` packs
  (`asset_transport::CodolModelFiles`). The file: section rows (size,
  offset) at 0x08 + 20·k for the surface records, triangle indices,
  vertices and a tail; the records are an XModelSurfs with 84-byte
  XSurfaces whose pointers are offsets into those sections.
  `asset_model::capture_codol_surface_file` lays them out as zone blocks and
  reads them with the MW2 reader into `SharedXModelSurfaces`.
- **MW2's pieces.** Hands (`,viewmodel_base_viewhands`) and some materials
  (`,mc/mtl_weapon_ak47`) come from MW2's common zone: CoD Online rows fall
  back to the `iw4` namespace for them.
- **Images** are queued as a donor batch (`codol`), about 1.2 GB of CPU
  images for the whole zone: pruning to the guns' materials is open.

- **Shaders.** 443 of the zone's shaders are references with no program:
  their bodies are in CoD Online's `code_post_gfx_mp` and `common_mp`, which
  the walk reads first (about 100 ms) as the material seed, so the
  references link by name. Without them every gun surface drew nothing.
- **Hide lists.** CoD Online's weapon record has no hide-tag list (its game
  hides parts of one combined gun model from the attachments chosen). A gun
  whose MW2 namesake uses the same view model borrows MW2's list
  (`codol_mw2_hide_tags_of`); others show every attachment for now.
- **Dual wield.** MW2's `noDualWield` byte has no CoD Online source and is
  set on every gun (none of the 187 is akimbo); left as copied, every gun
  built a second, left-hand gun.

An XSurface's part bits sit at 52 in CoD Online (one more word after the
vertex lists), not 48.

Guns checked in game on `mp_rust_long`: AK-47, M4 and SPAS-12 draw and
animate. `usp_mp` does not equip: it names `wea_usp_usp_blk_vmgun`, one of
CoD Online's newer `wea_*` view models, which is not loaded.

### Gun parts and attachments (2026-12-19)

CoD Online builds its guns from parts, set out in string tables of
`common_gametype_mp` (the `codol_attach_dump` example of `assets` prints
them: `codol_attach_dump <zone.ff> coweapitems`):

- `mp/coweapitemswea.csv`: 54 guns, each with its slot (primary or
  secondary) and, from column 10, part slots as (slot, starting part, `y`
  when the gun has one) triples. Slots: `muz` muzzle, `sto` stock, `gri`
  grip, `rai` rail, `bas` under-barrel (grips, launchers, shotguns,
  lasers), `sco` optic, `hbs` heartbeat, `mag` magazine, `sra` side rail,
  `iro` iron sights, `cqc`, `bip` bipod.
- `mp/coweapitems/<slot>.csv`: part, gun, camo, world model, first-person
  model, gun tag. Each part model's root bone is that tag (`tag_clip`,
  `tag_ironsight`...), so `plan_fpv_mounts` hangs it there unchanged.
- `mp/coweapmodels/<gun>.csv`: the gun's bare body per camo
  (`wea_<gun>_<gun>_blk`). The weapon records of 8 guns name it; the other
  46 name MW2-style one-piece models with their parts built in.
- `mp/coweapitems<slot>.csv` (no slash): part names, icons and stats keys.

jmod reads the tables (`asset_game::CodolItemTables`, captured with the
class tables) and in `WeaponBuild::prepare_codol_configurations`:

- moves every gun whose body is loaded onto it (38 one-piece guns;
  `JMOD_CODOL_ONE_PIECE_GUNS=1` keeps the one-piece models) and dresses it
  in its slots' starting parts (39 guns);
- makes a row per offered part and per pair from different slots (1423),
  named `<gun>+<part>[+<part>]` since part names hold underscores
  (`ak47+muz_silencerakm+red_ak`; `give codol:<that>` works).

Create-a-Class lists CoD Online's guns from these families (38 primaries,
14 secondaries) with their parts as attachments, at most one per slot and
two per gun; part names read in English (`codol_part_caption`). Parts
whose first-person model is not in the zone (about half the table rows,
DLC optics and launchers among them) are not offered.

### What parts do (2026-12-20)

`mp/coweaponattachmenttable.csv` (gun, part, attachment record, a number),
in CoD Online's `client_shipRetail/patch/mp_weapons.ff`, names the
attachment record (type 43) each gun's part applies; `nop` changes nothing
(`ak47_mp,red_ak,reflex_ak47`, `m4_mp,muz_silencerar,silencer_m4`). That
zone also has newer copies of five part tables (`bas`, `bip`, `sco`, `sra`,
`sto`) and one body table, which replace the older ones.
`walk_codol_weapon_bundle` reads its string tables
(`lane::sink::zone_cac_tables`); the walk keeps every record
(`WeaponCatalog::capture_codol_attachment`).

A record is a list of (CoD Online weapon field, kind, value). Values are
text: `[=] x` sets, `[+] x` adds, `[*] x` scales, a name (`[a]`/`[fs]`
marks dropped) replaces. `fastfile_iw4::codol_weapon_field` gives MW2's
place for a field, through the same tables that translate the record.
`apply_codol_attachment` (in `prepare_codol_configurations`) applies, per
chosen part:

- animations (all three lists; lowercased, as the xanims are named): an
  optic's `ADS_up`/`ADS_down` aim through it;
- fire, empty, melee and reload sounds (a suppressor's silenced fire), the
  muzzle flashes and the scope overlay;
- zoom, magazine, max ammo, damage, penetration, hip and ADS spread, move
  speed and handling times (seconds in the record, milliseconds in jmod).

`<w>` in a record's names stands for the gun (`gl_<w>_mp` is
`gl_ak47_mp`), and `[r] from to` renames the gun's current animation
(`[r] <w> <w>_gl`: `viewmodel_m4_idle` becomes `viewmodel_m4_gl_idle`),
applied only when the animation holds `from`.

**Under-barrel weapons (2026-12-20).** A launcher or shotgun part's
record names the alternate weapon (MW2's Complete 0x3c: `gl_ak47_mp`,
`gl_m4_mp`, `m4_shotgun_attach_mp`, `shotgun_attach_mp`). Each
configuration naming one gets its own copy (`<config>#<alternate>`),
wearing the configuration's body and parts, in alternate mode (inventory
type 3) with ammunition of its own, as MW3's alternates are made; action
slot 3 switches to it and back. 170 configurations have one, all loaded.
Checked on `mp_rust_long`: `ak47+gre_gp25` and `m4+for_greswatm203` fire
a grenade; `m4+sho_mksb` fires the Masterkey
(`weap_shotgunattach_fire_plr`, 8 shells).

Create-a-Class offers one part per first-person model, so of parts that
share one (the M4's `gre_m203he` and `for_greswatm203`) only the first in
the table is offered, with its own record.

Also applied (2026-12-22): damage range and lowest damage, idle movement,
sway, gun and view kick, aim-in and aim-out times (0x950, 0x954: seconds,
kept by jmod as a rate), damage by hit location, `[%] x` (grows by the
fraction `x`), `[fr]` (as `[r]`), the suppressed flag (0xbda: the shot stays
off enemy minimaps) and the heartbeat sensor (0xbed), whose screen jmod's
MW2 motion tracker draws. Dual magazines (0xbc7, quick reload times 0x5cc,
0x5d8, 0x5e0, 0x5e8, animation slots 9 and 11) fill jmod's quick reload,
but no zone or pack holds the dual magazine models, so the parts are not
offered and this is untested.

Left out (listed by field in the report line `CoD Online parts without a
world model: ... record changes left out: ...`): the `tag_up` sight bone
(field 0x3c, CoD Online only), lasers (0xbf7), thermal sights (0xbe6), the
variable zoom's second step (0x948), the D-pad icon and fire rumble.

**Other players and the ground (2026-12-22).** World part models
(`mag_default_ak47ncm_blk`) are world guns to `model_kind`; before, only
`wea_` bodies were, and every other player's gun lacked its magazine, stock
and optic. Projectile models (`projectile_rpg7`) stream their surfaces from
the model packs as guns do: 183 of 187 weapons have theirs (26 before). The
M14 EBR's world body lacks the bones for bipods, optics and side rails, so
those parts show only in first person. Checked on `mp_rust_long`: M4, AK-47,
USP and RPG in others' hands, `m4+sra_hbs` on the ground, its sensor
screen, an RPG kill.

Checked in game on `mp_rust_long` (2026-12-20): `ak47+red_ak` and
`m4+red_normal` aim through the red dot (plain `ak47` through its iron
sights); `m4+muz_silencerar` fires `weap_m4silenced_fire_plr`.

Earlier, looks only: USP (iron sights, suppressor), M4
(body and parts, reload, red dot and suppressor), SCAR (red dot), AK-47
(side red dot). MW2's guns are unchanged.

### Room lights and crosshairs (2026-12-19)

- **Checkered rooms** (mp_fallen_sh, mp_nuked's garage): surfaces lit by a
  spot or omni primary light were refused (drawn as the checker) because
  the light had no falloff ramp width (`LIGHT_FALLOFF_PLACEMENT`). Two
  causes: light def names compared case-sensitively (mp_fallen_sh's light
  `Tungsten_lamp`, def `tungsten_lamp`), and the light def's image name read
  at MW2's GfxImage offset (CoD Online's is 4 bytes later). A light whose
  def image still cannot be named keeps the width read with the map. The
  map report line `primary lights without a falloff width` lists any left.
- **No crosshairs or scope overlays:** the first gun streams
  `,reticle_side_small` (a stand-in for common_mp's material) through an
  insert slot, and later guns point at that slot. CoD Online's weapon
  record lives in the temporary block, which the material catalog does not
  link, so the guns' slots resolved to nothing. Now the catalog keeps the
  names of uncaptured materials (`material_name_at`), and CoD Online weapon
  slots are followed to the pointer they hold while the zone is read
  (`codol_slot_target`); the HUD then finds the material by name in
  CoD Online's namespace or MW2's.

- **AA12, AT4, M79, frag, semtex, C4, claymore, throwing knife
  (2026-12-22):** each was the first weapon in the file to use its
  crosshair, so it carries the material inside itself and its slot holds no
  pointer to follow. The loader now keeps those names
  (`WeaponGeometry::inline_reticle_names`).
- **Co-op walls (2027-01-01):** multiplayer maps also hold their co-op
  mission's pieces, marked `script_specialops 1` (83 solid ones on
  `mp_crash_tropical`). `map_entities.rs` leaves them out of a match; they
  were invisible walls around some spawns.
- **Crosshair off centre (all editions, 2026-12-22):** the hip crosshair
  followed `CgViewweaponAim`, the gun's own direction while aiming, so it
  jumped with the gun's sway as each aim began and ended. It now stays at
  the centre of the view (`hud/src/reticle.rs`); only scope overlays follow
  the gun.
- MW3's under-barrel launchers and shotguns name no crosshair in their
  files; `fill_missing_reticles` gives them MW2's.

### Sounds

`snd_alias_t` is 108 bytes (MW2: 100): two more words after the flags (56),
so MW2's fields from 60 (slave percentage) on sit 8 later (probability 72,
falloff curve 88, speaker map 104); flags are MW2's. `LoadedSound` has one
more word after `channels` (samples 32, block size 36, data 44). Loaded
sounds are **IMA ADPCM** (WAVE format 0x11), mono, 4-bit, in 512/768/1024-
byte WAV blocks (`samples` = blocks × (1 + 2 × (block − 4))); jmod decodes
them in `audio/src/ima_adpcm.rs`. Streamed sounds are `sound/...` entries
of the encrypted packs, which `IwdSoundIndex` reads.

In a match the map walk keeps the map's aliases under `iw4` (CoD Online is
an IW4 game) so they replace MW2's of the same name; the audio side opens
the map's own zone file (`MatchLoadAccepted::codol_zone`, since the bare
name `mp_rust` would find MW2's) and CoD Online's packs, which an `iw4`
streamed file falls back to when MW2's packs lack it. mp_rust: 24 map
aliases, 31 loaded sounds, all bind (`asset_audio` examples `zone_sounds`
and `codol_bank` check a zone offline).

Guns keep the `codol` namespace, so their sounds are looked up there. For a
CoD Online map the bank also reads CoD Online's `common_mp` (2044 aliases,
837 loaded) and `common_gametype_mp` (1146, 682) under `codol`
(`CODOL_GUN_SOUND_ZONES`), and a gun whose alias CoD Online lacks plays
MW2's same-named one (`sound_alias_in_bank`). Before this (2026-12-19)
every CoD Online gun was silent.

## What the formats are

- **Envelope:** MW3-style preamble (`IWffu100`/`IWff0100`, version `0x14E`), then
  RSA-OAEP-SHA256 wrapped AES-192 key and IV. Unsigned: one zlib stream, only
  the first 0x40000 file bytes encrypted. Signed: 0x2000-byte AES-CTR blocks
  with per-block IVs and SHA-256s held in IV-table blocks. CTR counters count
  little-endian.
- **Zone image:** MW2's 0x28-byte XFile header (9 block sizes) and XAssetList.
  The difference is a **16-byte asset directory** (type, offset, ptr, size), so
  each asset body can be cut out alone. MW2's entry is 8 bytes.
- **Asset types:** MW2's list in MW2's order (0–42), plus
  `weaponattach` (43), `netconststrings` (44), `marketplacedata` (45). So the
  engine is IW4 (MW2's), jmod's home engine, not IW5. The map list mixes MW2,
  MW3 and zombies maps, but the zones are IW4-shaped.
- **Checked against MW2 layouts so far:** rawfile (name, compressed length,
  length, buffer; zlib body) and stringtable (name, columns, rows, values).
- **Pointers in bodies:** -1 = inline data follows, -2 = follows and is
  remembered for later references (MW2's "insert"),
  `(block << 28 | offset) + 1` = back reference into a block.
- **Images** are not in the zones: `.iwi` files in `iw_image_*`/`iw_sound_*`
  packs. IWi **version 9**, same header layout as MW2's v8 (flags, format,
  dimensions, picmip sizes; formats match: 0x0B = DXT1).
  `asset_iw4::iwi` rejects anything but 8 today.
- **Models:** `iw_model_*` packs hold loose files named
  `models/<name>_lod<n>`/`_vmgun<n>` (MW2 keeps model surfaces in the zone). Not
  read yet. They start `01 00 00 00`, then what looks like a hash.
- `ff0051.ff`, `ff0060.ff`, `ff0061.ff2` in the game root are Windows DLLs
  under another name, not zones.

## Playing it (2026-12-18)

- **Edition:** `JMOD_EDITION=codol` (`diag::edition::Edition::CodOnline`):
  CoD Online's maps only (key prefix `codol:`), title "CoD Online", local
  play (no master browser). jmod lists `codol:` maps too: originals first, then
  those remade (another layout or a whole new setting), modified (light,
  weather, signs, a few textures) and the plain duplicates, each labelled.
  Judged side by side with their first games on 2026-12-29 (`map_rank`).
- **App:** `mac-launcher/build.sh` builds `CoD Online.app` (edition `codol`,
  placeholder icon `icons/cod-online.png`). It finds the install beside MW2's
  folder or asks for it (games list key `codol`), offers Main menu or Map, and
  keeps its own settings in `jmod/CoD Online` like Future Warfare.
- **Maps:** the menu lists all 57 multiplayer maps, and since 2026-12-20
  the 6 Zombies maps (until 2026-12-19 it
  hid 10, among them mp_bog_sh and mp_rust_long, through `discover.rs`
  `UNLOADABLE_MP_MAPS`, a list meant for MW2 `zone/dlc` copies). mp_rust and
  mp_crash_tropical load through the app with collision, every surface's
  material, textures from the encrypted packs (IWi v9 is read as v8) and
  props: mp_rust 3513/3513 static models. The props are in the map zone;
  readers take CoD Online's surface offsets from
  `ZoneStream::xsurface_layout()`.
- **Props that live outside the map zone (2026-12-19):** a prop that did not
  draw kept its collision, so players hit invisible walls. Two kinds:
  - Many props' surfaces are not in the zone at all but in
    `main/iw_model_*.iwd` as `models/<lod surface name>`
    (`asset_transport::CodolModelFiles`). `MapXModelCatalog` reads them
    there (`build_xmodel_mesh_with_files`).
  - Props the map names by reference (`,com_bottle1`, `,me_electricbox1`,
    `,fx_glass_piece01`, clips and grenades) are defined in CoD Online's
    common zones: most in `common_mp`, the shell casings in
    `code_post_gfx_mp`, `fx_metal_piece02` in `common_gametype_mp`.
    `lane/iw4.rs` `codol_common_donor` walks those three once per install
    (about 2.6 s), skipping guns and gun parts, keeps the 507 prop meshes
    (`CodolDonorModels`) and adds only their materials to the map's
    catalog, so the props bind by material name.
  mp_abandon_sh_mk went from 87 unresolved models to 0, mp_killhouse_sh
  from 590 (its range's shell casings) to 0. The headless check
  (`codol_match`) finds no unresolved static models on the 58 MP maps
  except one on mp_nuked, which places `,viewmodel_base_viewhands` (view
  hands, left out of the donor). A map report line `map models without a
  mesh` names what still fails. In game (sandbox) the 43 maps from
  mp_abandon_sh to mp_radiation_sh were checked and all load.
  Every MP map is listed; `codol::UNREADABLE_MP_MAPS` (empty, kept in step
  with the launcher) can hide one that stops early.
- **Main menu (2026-12-20):** CoD Online's menus are Scaleform (Flash,
  ActionScript 3) movies kept as zlib raw files in its UI zones: the lobby
  is `scaleform/default/codo.gfx` (newer copy in `patch_ui_mp`), the
  login `codologin.gfx`, the HUD and in-game menus `codohud.gfx` and
  `codoingame.gfx` in `patch_common_mp`. Its screens are code-built from
  named sprites (`lobbyMenuPanel`, `playModeMPBtn`, `loginView`...) and
  talk to the online service, so they are not run. The edition draws its
  own main menu instead (`ui::screens::cod_online`), after the play-mode
  screen: the logo, a side list (Class, Character, My Career, Options, Quit
  Game, CoD Online's English labels) and the Multiplayer, Spec Ops and
  Zombies cards. Its pictures are ordinary images in the encrypted IWDs,
  named by hash (`menu_theme_art::CODOL_*`), and load like the other
  games' theme art. `menu_theme` gives the edition a fixed teal look (the
  selected tab's colour, 59 114 124).
  - Multiplayer creates a local match (the default map is the first
    `codol:mp_` one when no MW2 map is listed).
  - Spec Ops lists the four MP maps its missions play on, in Sandbox: the
    `coop_` zones hold no world, only a mission's additions to
    mp_crash_tropical, mp_estate_tropical, mp_fav_tropical or
    mp_killhouse_sh.
  - Zombies lists the six `zm_` maps, now in the edition's map list
    (`discover.rs`); each loads with world, collision and 4 spawns.
  - The lobby's 3D backdrop is a map of its own, `ui_viewer_vlobby_mp`
    (`codol:ui_viewer_vlobby_mp` loads in Sandbox). Its `script_origin`s
    name the cameras: `player_camera_center`, `_urb`, `_des`, `_arc`,
    `_woo`, `_zm`, with `player_pos_*` for the character and `s<n>_place<n>`
    for squad poses. jmod's menu runs with no map loaded, so it is not
    drawn behind the menu yet.
  - `cargo run --release -p assets --example codol_ui_dump -- <out>
    <install>/main <zone.ff>...` writes a zone's images as PNGs (from the
    IWDs when the zone holds no pixels) and its map entities.
- **Only CoD Online's guns (2026-12-20):** the edition's Create-a-Class
  gun pickers list only CoD Online's guns (`class_setup::picker_games_for`,
  `gun_offered`); grenades and equipment stay MW2's, as in every edition
  (other games' offhand items do not work in a match yet). It keeps its own
  classes in `classes-cod-online.txt`, starting from MW2's five classes
  with CoD Online guns (`class_presets::CODOL_DEFAULTS`); a saved class
  holding another game's gun gets the slot's default. Bots draw from CoD
  Online's guns only (14 primaries, 7 secondaries; their groups come from
  the gun's category, as CoD Online's guns name no item group). Gun Game's
  Classic and per-game orders, and an own list with no CoD Online gun,
  build its ladder from CoD Online's guns in the usual shape (pistols
  first, a launcher last); Random draws from them too.
- **Only CoD Online's things everywhere (2026-12-20):**
  - Player card: the calling cards (35 `pcb_*_item_icon`), emblems (27
    `pci_*_item_icon`), and rank icons (`cardicon_rank_*`) are CoD Online's own, read from the IWDs
    (`menu_theme_art::CODOL_*`, `codol_card`, `codol_emblem`,
    `codol_rank_icon`). CoD Online has no card title table, so cards carry
    no title. The kill card in a match swaps MW2's pictures the same way
    (`hud::playercard::codol_card`; not checked in a match yet). The
    profile is `player-cod-online.txt`, the look `appearance-cod-online.txt`.
  - Outfits: no other game's soldiers are offered (`outfit_catalog` is
    empty in the edition); players wear CoD Online's characters (below).
  - Sandbox: weapons lists CoD Online's guns with no game filter (Physics
    Gun and Empty Hands stay; the skate, Faith, swing and portal toys go),
    maps lists CoD Online's (All, Multiplayer, Zombies), the Modes tab and
    other maps' outfits are gone, and a Sandbox load borrows nothing.
  - The HUD's weapon icons come from CoD Online's IWDs (`namespace_trees`
    now discovers the `codol` tree).
- **Characters (2026-12-20):** CoD Online has no whole soldier models. A
  character is built from parts, one per slot: `hea_` head, `fja_`
  jacket, `fpa_` trousers, `han_` gloves, `boo_` boots, and the optional
  `ves_` vest, `bar_` rig, `heg_` headgear, `eye_`, `elp_`/`knp_` pads.
  Each part is a model in `common_gametype_mp` whose surfaces are in the
  model packs, skinned only to the bones it uses (its other bones' nearest
  present ancestor stands in as parent, often `tag_origin`).
  `mp/cocharitems/<slot>.csv` rows read `item,model,<gender> <side> <env>,
  <model>[,<first-person model>]`: gender `m`/`f`/`s` (shared), side `tf`
  (Task Force) / `sc` (Shadow Company) / `zm` / `ss` (shared), environment
  `arc`/`des`/`urb`/`woo`/`sss` (any).
  - `assets::codol_characters` captures all 536 parts during the prop
    donor's walk of `common_gametype_mp` (once per install), joins their
    bones into one hierarchy (a bone's true parent is the candidate all
    its other candidates descend from: it resolves to MW2's player
    skeleton plus CoD Online's `back_low`/`back_mid` spine helpers) and
    merges each character's parts into one body model: bones by name, bind
    pose from the first part that has the bone, local poses worked out from
    the bind pose (they match the parts' own to 0.009 rad / 0.006 units),
    every part's surfaces LOD by LOD with their vertex bones and part bits
    remapped. The face keeps its bind pose (`face_from_anims` off).
  - Per environment and side it takes the first fitting row of jacket,
    trousers, head, gloves, boots, vest, rig (an assault one) and headgear:
    8 characters named `mp_body_complete_codol_<side>_m_<env>` (Sandbox
    shows "Task Force (Woodland)"). A CoD Online map gets its environment
    from its name (`map_environment`: CoD Online keeps it in map scripts
    jmod does not run), and its team kits are the two characters for it
    (`CodolDonorModels::dress_soldiers`); their materials join the map's
    catalog with the props'.
  - Checked: a team match on mp_crash_tropical shows Task Force teammates
    and a Shadow Company enemy, posed and animated; Sandbox lists both.
  - Weapon class: each vest family's assault rig has a sibling per class
    (`bar_spcsassault_…` → `bar_spcssmg_…`, `…lmg`, `…sniper`,
    `…shotgun`, `…shield`), so every character also gets a variant per
    class (`…_woo_smg`; 48 bodies in all, ~0.25 s more donor time), set as
    the map's class kits. CoD Online guns have no stats-table item group,
    so `WeaponRegistry::kit_class_of` reads their own weapon class
    (riot shields by name). Checked: bots in a war match wore the LMG,
    shotgun, sniper and SMG variants for their guns.
  - First-person arms: the jacket and glove rows' fifth column names
    their first-person models (`fja_…_vmchar_<skin>_…` sleeves with bare
    hands in a skin tone, `han_…_vmchar_…` gloves over them), 125 in
    `common_gametype_mp`, captured in the same walk. Each side and
    environment's sleeves and gloves merge into
    `viewhands_codol_<side>_m_<env>`, joining the map's first-person
    models as every kit's `arms`. Their tags sit up to 16.6 units from
    their bind pose, so a merged model keeps each part's stored local pose
    where the part has the bone under the same parent and works out only
    the rest from the bind pose.
  - Character screen (2026-12-20): in the edition the Appearance screen is
    `screens/cod_online.rs::look_menu`: a look per side (Task Force on
    Allies, Shadow Company on Axis, one for FFA and Sandbox), a row per
    slot (head, headgear, eyewear, jacket, vest, rig, gloves, trousers,
    boots) stepping through DEFAULT, NONE where a slot may be empty, and
    the items the side's men may wear (zombie items left out). Names are
    the item names tidied (`fja_ghost` → GHOST): their `SF_UI_*` names
    live in Scaleform text jmod does not read.
    - A look is the outfit key `codol:<tf|sc>:<item>,...` (only the slots
      changed from the default), saved in `appearance-cod-online.txt`.
      `codol_characters::register_look` makes its ID known to the host
      (`outfits::permit_extra`, on the key's side) and to the loader.
    - The wardrobe (tables and every captured part, `Wardrobe`) is kept by
      the donor. The menu starts the donor walk on a worker
      (`menu_wardrobe_ready`, redrawing once it is read), which also spares
      the first match that walk. Each CoD Online map builds the registered
      looks for its environment (`build_looks`): rows for the chosen items
      (any environment's row when the map's has none), the rest as the
      defaults, the rig following the vest's family. Their materials join
      the map's catalog before the walk (`look_materials`).
    - Each look's kit is `BodyMeshCatalog::outfit_kit(id)`; the renderer
      wears it for that outfit, and an outfit without an audit record and
      no built kit wears the class or team kit (never MW2's fallback).
      The local player's look for each side also gives first person its
      arms (`hands_kit`).
    - A change shows from the next map load. Checked: the screen lists 13
      heads, 25 headgear, 18 jackets... for Task Force; a ghost-jacket,
      no-headgear look was worn in Sandbox in third person, with its arms
      in first person.
    - Preview (2026-12-20): the screen shows the side's look (or its team
      soldier) turning, through `outfit_preview` like MW2's screen: a
      `codol:` key is built by `codol_characters::look_preview_body` from
      the menu's wardrobe in an urban environment, and its colour maps are
      decoded from CoD Online's archives for that look alone. SPIN: ON/OFF
      is the same saved setting as MW2's.
    - Presets (2026-12-22): the PRESET row steps through whole characters
      (15 Task Force, 14 Shadow Company, men and women) from
      `assets::codol_presets`, built around items the game names alike. One
      whose items the installed game lacks is left out. Some items are in
      the tables without a model (`eye_combat`, `fpa_basic`, `heg_techno`).
    - Favourites: FAVORITE: YES/NO keeps the look worn on that side in
      jmod's favourites list (`outfit_catalog::toggle_favourite`, the same
      file), and a FAVORITES row steps through the side's kept looks,
      named by their items (`NO HEADGEAR · GHOST`).
    - The default soldiers' rig now follows the vest's family too
      (Shadow Company: IOTV), a class without that family's rig wearing
      the base one (`bar_baseshield`).
  - Women (2026-12-22): the SOLDIER row picks MAN or WOMAN. A woman's look
    starts with the pseudo item `gen_f` (`codol:tf:gen_f,hea_eve,...`) and
    is built from the parts tagged `f`, first-person arms included.
  - New looks during a match (2026-12-22): a map load joins the whole
    wardrobe's materials to the map, those no look uses marked `deferred`
    (their images are not decoded). When a pick has stood for a moment,
    `prepare/scene/look_change.rs` has a worker build the body and arms
    (`assets::codol_looks`), bind them to the installed materials and decode
    their images, then swaps them in; the log says `look change: ...` with
    the number of unbound materials, which should be 0. Prepared team kits
    carry over (`PreparedRemoteKits::carry_to`). The held gun is hidden
    while its hands are prepared again (about half a second).
  - Open: no zombie characters.
- **Chinese or English (2026-12-20):** the main menu's top-right button
  switches language (`GameSettings::codol_chinese`, saved as
  `codol_language=zh|en`). The Chinese labels follow CoD Online's own menu
  where it names the same thing (多人竞技, 武器改装, 人物, 我的游戏生涯,
  游戏设定; its strings are GBK in `localized_code_post_gfx_mp`); Spec Ops,
  Zombies, Play and Quit have no Chinese string there, so they are ours.
  In Chinese every menu draws in CoD Online's own Hei font:
  `assets::codol_font` reads `scaleform/fonts_ingame.gfx` (a zlib raw file
  in `code_post_gfx_mp`), takes the `FZLanTingHei-R-GBK` DefineFont3
  (21805 glyphs) and writes it out as a TrueType font in memory (about
  0.3 s on a worker), which `font_choice` sets as the menu font. A picked
  font now follows a widget's alignment (centre, right, middle, bottom).
- **Hitch log (2026-12-20):** during a match any frame over 50 ms on the
  main thread or 25 ms in the renderer logs `main hitch` / `render hitch`
  (`render_gpu::diag::stage_marks`; `JMOD_STAGE_MARKS=1` logs on every
  screen). A reported stall on a CoD Online gun's first use could not be
  reproduced (give, fire, aim, reload, melee, grenade, parts; Sandbox and a
  bot match): pipelines build on a pool, sounds are queued at match start
  and textures upload before spawn. The log should name it next time.
- **Effects (2026-12-22):** an FxElemDef is 260 bytes, 8 more than MW2's.
  The loader stepped by that but the effect catalog by MW2's 252, so every
  effect with more than one element read garbage from the second on. One
  garbage count (805 million particles in `props/credit_card_touchpad_exp`)
  froze the game when a prop was destroyed (21 s on mp_boomtown).
  `fastfile_iw4::{fx_elem_def_size, mw2_elem_type}` are now shared by both,
  and one element never spawns more than the pool holds. Element types,
  proven by the 389 effects MW2 also has: 2 rotated sprite and 4 line are
  new, 3 is MW2's tail (2), and 5 up is MW2's + 2.
- **Minimaps:** no map names its picture in a script jmod reads, so none had
  a minimap. `MapCompassSource::use_own_picture` takes `compass_map_<map>`, or
  the name without its endings; five more use another name
  (`CODOL_RENAMED`). The six zombies maps have none.
- **Weapon records share an address:** every CoD Online weapon unpacks to the
  same place, so sharing sounds and effects between records "at the same
  address" (right for MW2) gave empty slots another gun's: the Ranger's shot
  on the last round of a magazine. CoD Online entries carry no address now.
- **Fire type 5** is the Ranger's double barrel, a shot per pull.
- **Names:** `codol_gun_caption` names guns whose own name is missing, shared
  or wrong for the model (`tar21` is the MTAR-X; `tavor` the real TAR-21).
  SCAR SAPR, Type 95, SPBC, FF58 and M14 EBR have no body of their own in the
  files and borrow an older model. Lock-on launchers (Stinger, Javelin) are
  left out of every list until jmod has lock-on (`codol_needs_lock_on`).
- **Teams:** every match is Task Force (allies) against Shadow Company
  (axis), on any map. `codol_characters::team_settings` gives their names,
  badges (`faction_128_taskforce141`, `faction_128_arab`) and colors to the
  scoreboard, the spawn splash and the end-of-match screen.
- **Prestige:** CoD Online has none. Its ten `cardicon_prestige_N` pictures
  are leftovers (seven of MW2's size, three newer medals), so this edition
  has no Prestige row and its bots wear no badges.
- **Check a map headless:** `cargo run --release -p assets --example codol_match -- <install> <map>`
  (or `--mw2-dir <mw2 zone.ff>` for the MW2 version), which prints the
  world/collision/spawn report and traces down from three spawns.

### Perks and killstreaks (2026-12-22)

- `asset_game/src/codol_perks.rs` is the one table of perks and wildcards:
  tier, name, text, picture, and `ready`. The class editor greys what is not
  `ready` (`class_setup::option_ready`), so building one means writing its
  rule and flipping that word.
- A class has one wildcard, in jmod and CoD Online (not Future Warfare).
  `ClassSlotState::has_row` says which rows it adds or takes away, and
  `settle` drops what a change no longer allows. The class file gets two more
  fields (wildcard, Greed perk) only for a class that has one.
- In a match a Greed's perk is the fourth of `sim::ClassPerks`, and Danger
  Close and Tactician are `ExtraOffhand`: one more of that grenade, none of
  the other.
- `LoadoutRules::for_gun` holds the Gunfighters. CoD Online guns go from two
  attachments to three, each trio being a prepared configuration (3706 in
  all). The other games' guns come with two at most, so in jmod a Gunfighter
  gives the second without Bling.
- The perks are ids 24 to 32 of the class catalog (`match_apply.rs`) and bits
  in `ps.perks` (`sim/src/match_state.rs`, `PERK1_GHOST` and on).
- Killstreaks: `gamemode_iw4::killstreaks::StreakSet` says which edition's
  list, costs and names apply; `sim::streak_set()` is the running one. Three
  streaks have no laptop of their own: Mortar Team borrows the Stealth
  Bomber's, Advanced Mortar Team the Harrier's and Orbital VSAT the nuke's.
  The other five borrow the Predator's (RC-XD), UAV's (Hunter Killer),
  sentry's (SAM Turret), Counter-UAV's (Attack Dogs) and EMP's (Juggernaut).
- Dogs, RC-XDs and Hunter Killers are `sim::Creature`s (`sim/src/creatures.rs`):
  the host moves them, dogs along the bots' own path graph, and publishes them
  in the snapshot; `render_anim/src/occupancy/creatures.rs` draws them. The SAM
  turret and the Juggernaut are in `sim/src/killstreaks_codol.rs`.
- Models come from whichever game has them (`STREAK_MODELS`): dogs and car from
  CoD Online or BO1, the drone from BO2, the suit from MW3. Without them a
  minigun turret and a tiny Little Bird stand in, and the dogs and the car are
  greyed out (`assets::streak_playable`), so MW2 alone still works.
- Classes saved with MW2's perks move over when read
  (`codol_perks_from_mw2`), and the file is saved again with them.
- `levels.rs` `CODOL_MISSIONS` lists the MW2 levels in Sandbox's Campaign tab.

## In-match HUD

The CoD Online edition draws its own HUD (`hud/src/codol_hud/`). The 2014
files still carry an MW2-shaped one (`codohud.gfx` only holds the scoreboard,
chat and pause screens), so the layout follows pictures of the later game; the
fonts (`assets::codol_font::HudFace`: FZLanTingHei, FZZongYi and Agency FB
from its font movie), weapon, perk, killstreak and map icons are CoD Online's.

- `mod.rs::update` runs after the MW2 HUD systems and replaces the quads they
  set in `HudTessPass`; they keep the state and decide when to hide. The
  other editions and Minecraft's HUD are untouched.
- `paint.rs` places everything on a 2000x1125 layout that keeps its distance
  to the screen's edges, and rasterises one glyph atlas per face and size.
- Assists are not shown: the sim does not count them.
- Five guns name only their class for an icon; `gun_picture` has theirs.
- With a controller, prompts and the ready killstreak show its buttons; the
  grenade slots show keys only. The HUD's text is English in both languages.

The language button is in the main menu and the pause menu
(`screens/cod_online.rs::switches_language`) and names the other language in
its own letters.

## Spawns compared (2026-12-28)

All 51 CoD Online maps with an original keep its Team Deathmatch spawn points nearly unchanged (Overwatch 15 of 16;
Village, Killhouse, Shipment Long and Rust Long have new ones). Spawn camping came from jmod: team spawns never
asked who could see the spot. They now do, on every map.

CoD Online's and NX1's characters are in jmod's Appearance menu.

## Placeholder spawns

Tunisia, Jardin, Quad, AWP Arena, Boomtown, Offshore and Mideast were made for
some modes only and hold one placeholder spawn for each of the others, often
outside the map: players fell out of the world and died.
`asset_world::dm_spawn_points_codol` gives those modes the map's real spawns.
Modes that need objects the map lacks still do not start (Capture the Flag on
Offshore: no flags).

Jardin, Tunisia, AWP Arena and Quad have real spawns for the two sides only,
in a cluster at each end. Their modes that spawn anywhere (Free-for-all, Team
Deathmatch, Domination) get up to 24 spots spread over the ground a player can
walk between the ends (`spread_spawns`): on the minimap, not far off the way
between the sides, out of hurt triggers and AWP Arena's radiation, each facing
its longest open view. `codol_match` prints a map's Free-for-all spawns;
`codol_zone --entities <dir>` writes a map's entity text.

## Buttons and prompts

An action holds two buttons (`KeyBinds::add`); a third starts it over and
Backspace clears it. The mouse wheel binds as `mwheelup` / `mwheeldown`: a
notch is one press, and so is a trackpad swipe. Binds keep the order they were
given in, also in `settings.cfg`. Prompts name a keyboard key before a mouse
button (`KeyBinds::prompt_name`). In the PS3 and Xbox 360 styles they show the
button the chosen layout gives the action (`pad_glyph`), for grenades too.
This is shared by all three editions.

## Voices, music and ambience

`CODOL_SOUND_ZONES` (`asset_audio/src/sound_load.rs`) load after MW2's sounds, and 2,585 of CoD
Online's stand in for MW2's of the same name (`sound_catalog.rs`, `stand_in`): soldiers, announcer,
music, interface. They are Chinese in both languages: its files hold no English ones.
Female characters speak with its female lines (`codol_looks::is_woman`). It recorded no mode names,
so none is announced. Where it has no sound of a name, MW2's plays.

Ambience was far too loud on every map in every edition: see `game/audio/src/ambient.rs`.

## Chinese in a match

`assets/src/codol_text.rs`, on when `codol_language=zh`:

- CoD Online's own string zones (GBK) answer for MW2's string names (`LocalizeCatalog::set_language`).
- `OWN_TEXTS` holds the Chinese of text jmod writes itself: add a line there for a new English text,
  and draw it through `tr` or `shown`. `OWN_STRINGS` overrides a string by name.
- Its three fonts are also in the font picker of every edition ("CoD Online - Text/Titles/Numbers", keys
  `codol:text`, `codol:title`, `codol:digits`), for the menus too; "Determined by map" uses them on its maps.
- Fonts: MW2's have no Chinese, so `hud/src/font_swap.rs` adds the letters a frame needs from CoD
  Online's Hei font.
- Still English: gun names, bot names, console and Sandbox tools, and maps CoD Online never named
  (Quad, Jardin).

## MW2 pieces left in this edition

Compared by model on 2026-12-23. CoD Online keeps its own copy of MW2's grenades, C4, Claymore,
throwing knife, killstreak laptop and Stinger, and each model it holds has the same vertex count and
size as MW2's, so swapping the shapes would change nothing (textures and projectiles were not
compared). Really MW2's or another game's:

- throwing knife's world model, base hands under a character with none, some reticles, sounds CoD
  Online has no version of, hide lists of one-piece guns
- Combat Axe (BO2)
- bots' callsign card numbers and the layout of the card for whoever earned something

Its files also hold a record for the RC-XD (its models were not found loaded), which stays greyed
out in the menus.

## Its own lethals and tacticals

Bouncing Betty, Nova Gas (`tabun_gas_mp`), EMP Grenade and Scrambler use CoD Online's records,
models, pictures and effects; the scripts that ran them are not in its files, so the rules come from
the games they were taken from:

| Item | Rules from | In short |
|---|---|---|
| Bouncing Betty | MW3 | trips within 100 units, jumps 64, bursts as a flat ring that passes over anyone prone |
| Nova Gas | BO1 `_tabun.gsc` | 13 damage a second for 8 s, so it kills only someone who stays in; walls split the cloud |
| EMP Grenade | MW3 | 3 to 10 s without radar by distance, a third of that on its thrower; fries enemy equipment |
| Scrambler | BO1 | jams the radar of enemies near it for 30 s |

Tactical Mask keeps the gas out and Hard Wired the EMP; Flak Jacket does nothing against gas. Code:
`sim/src/tacticals.rs` (gas, EMP) and `sim/src/equipment.rs` (placed items).

Two traps met on the way:

- CoD Online's weapon records are streamed one after another at the same temporary address, so an
  effect or picture looked up after the walk is always the last weapon's. `name_last_fx` names them
  while the record is still there.
- A thrown item's scene slot and effects go by its entity number (`PresentedProjectile::entnum`),
  never by its `ProjectileId`: that counts up from 1 through the players' numbers, and the first
  throws of a match vanished whenever that player was out of view, in every edition.

## Zombies

`HostGameModeSelection::ZOMBIES` (token `zombies`) plays rounds on the six `zm_` maps. The menu's
Zombies cards start it; "Explore in Sandbox" keeps the old walk-around.

- `sim/zombies_map.rs` reads the map's entity text: starts, spawners, windows and their boards, doors,
  debris, wall guns, perk machines, the mystery box's spots, Pack-a-Punch, power switches and path nodes.
- `sim/zombies.rs` is the mode: rounds and their numbers (Black Ops'), dogs every fifth round, tearing
  and rebuilding boards, points, power-ups, going down, reviving, paths that open with the doors. Zombies
  themselves are `creatures.rs` bodies. `ZombiesView` is what goes to clients.
- `common_gametype_zm` brings the guns (with their upgrades), zombies and clips. Its weapons have fields
  the multiplayer zones never use: `load/weapon_codol.rs`.
- Doors and boards that are brushes are drawn from `WorldScene::zombie_doors` / `zombie_boards`: their
  vertices are set down in the world at load, as nothing draws script brushes otherwise.
- Sumpf, Factory and Theater name their wall guns only in the glowing outline's effect
  (`wall_gun_glow`): `ZombiesMap::hang_guns` makes a buyable gun of each and hangs its model there.
- The knife does at least 150 damage (one stab in round 1), a second gun joins the pistol, and the
  announcer calls power-ups, dog rounds and the box moving (`zmb_vox_ann_*`). Multiplayer's music,
  announcer, classes and team names stay out of it.
- What a map lacks is so in its files: Theater has no perk
  machines, Prototype, Asylum and Training no Pack-a-Punch. Training starts past its scripted lesson,
  whose rooms have no paths for zombies.
- A clip made for a body's own skeleton must skip `apply_folds` (`xmodel_runtime/dobj.rs`), or the torso
  bends double.
- To test: `sandbox zombies points <n> | round <n> | open | drop <0-4> | perks`.

## Its maps in jmod

jmod lists CoD Online's maps beside the other games' (CODOL tab; its Zombies maps under ZOMBIES, to
walk around in Sandbox: rounds are played in CoD Online). Players there wear the other games' outfits,
so its character parts are not built (`iw4.rs::codol_common_donor`). The launcher's CoD Online box
turns maps and guns off together.

## Pausing

The pause menu stops a match whose host is alone (`net::SoloPause`; bots do not count): simulation,
effects and match sounds stand still, menus and the console run on real time.

## Radiation's doors

`mp_radiation_sh` runs the script of BO1's `mp_radiation` (`gamemode_iw4::is_radiation`). Its switches
are trigger hulls where BO1's are brushes. The doors open by themselves at the start of a match and
the switches are unavailable for a while after each move. Aiming within 16 units of a switch counts.

## Kill card

`codol_hud::kill_card` draws "You Killed", "Killed By" and the final killcam's "Final Kill" from CoD Online's
calling cards, emblems and rank icons, laid out to match the rest of its HUD.
Its layout is jmod's own: the files hold no kill card. Bots carry MW2's card
numbers, which wrap around CoD Online's shorter lists. The top right card of
whoever earned something is still MW2's, with CoD Online's pictures.

## Next steps

2. **xmodelsurfs and structureddatadef** in the zones that still stop early.
3. **Guns:** CoD Online's weapons load, equip and draw, built from their
   parts, and Create-a-Class offers their parts as attachments (see "Gun
   parts and attachments"); a part's attachment record now applies (see
   "What parts do"), under-barrel launchers and shotguns included. Open:
   sway/kick/damage ranges; one-piece guns borrowed MW2's hide lists, which
   are now used only with `JMOD_CODOL_ONE_PIECE_GUNS=1`.
4. **Sounds:** map sounds play; gun sounds play CoD Online's own aliases
   (`JMOD_AUDIO_TRACE=1` shows `codol:weap_ak47_fire_plr`).
6. **mp_rust:** CoD Online's own Rust is `mp_rust_long`; the 165-asset
   `mp_rust.ff` shows MW2's Rust.
5. **Menus:** the main menu has CoD Online's look (see "Main menu").
   The pickers show CoD Online's own loading pictures and map names
   (`asset_transport::codol::{map_title, map_picture}`), and the shared
   screens (lobby, map picker, game setup, class, options, pause) take its
   look and Chinese text from `screens/cod_online.rs::dress`. Open: Spec
   Ops missions; a few maps (`zm_theater_sh`, most
   `coop_*`) have no picture. The lobby stays 2D.

## Sources and licence

The container layouts were learned from the CoD Online offline patch
(github.com/nucleur16/cod-offline-1.1.1.13): `zonekit/container.py`,
`zonekit/zoneimage.py`, and its match server's `online/assets/iwd_crypto.c` and
`tests/test_iwd_crypto.py` (whose cipher test vectors are used in our unit
tests). Most of that repository has no licence; its match server is
AGPL-3.0. `fastfile_codol` is our own implementation and copies no code. Credit
for the research belongs in `NOTICE` when this ships.
