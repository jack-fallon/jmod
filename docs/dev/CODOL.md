# CoD Online (1.1.1.13) port

Goal: run Call of Duty Online on jmod's engine as a third edition (beside jmod
and Future Warfare), with its own app in `mac-launcher/`. The player supplies
their own CoD Online 1.1.1.13 install (with or without the offline patch);
nothing from it is shipped, the keys included.

## Status (2026-12-18)

Done: `crates/formats/fastfile_codol` reads every file container of the game.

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
```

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
- **Pointers in bodies:** -1 = inline data follows, -2 = asset reference,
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

## Next steps

1. **Map zone through the IW4 loader:** feed a CoD Online zone image to
   `fastfile_iw4`'s stream loader (same header and blocks; asset table
   rebuilt from the 16-byte directory) and find where each asset type's layout
   differs. Order: rawfile/stringtable (done by hand) → material/techset →
   gfx_map, col_map_mp, com_map, game_map_mp → xmodel → weapon.
2. **IWi v9:** accept version 9 in `asset_iw4::iwi` (check flags and format
   values on more images).
3. **Loose models:** work out the `iw_model_*` file format.
4. **Game discovery:** recognise a CoD Online folder (exe + `client_shipRetail`),
   find keys once and cache the decoded files under `Data/`. Its zones must not
   clash by name with MW2/MW3 zones (`common_mp`, `code_post_gfx_mp`, …).
   Today `assets/codol-classic` is skipped because of its zone version.
5. **First map:** mp_rust (also in MW2, so it can be compared) or
   mp_crash_tropical.
6. **Edition:** `IW4L_EDITION=codol`, as Future Warfare does, with CoD Online's
   maps, modes and menus.
7. **Launcher:** a third app in `mac-launcher/build.sh` (`CoD Online.app`).

## Sources and licence

The container layouts were learned from the CoD Online offline patch
(github.com/nucleur16/cod-offline-1.1.1.13): `zonekit/container.py`,
`zonekit/zoneimage.py`, and its match server's `online/assets/iwd_crypto.c` and
`tests/test_iwd_crypto.py` (whose cipher test vectors are used in our unit
tests). Most of that repository has no licence; its match server is
AGPL-3.0. `fastfile_codol` is our own implementation and copies no code. Credit
for the research belongs in `NOTICE` when this ships.
