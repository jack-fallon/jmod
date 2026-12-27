# Weapon camos

A camo belongs to a class's gun: Create a Class picks it, `classes.txt` saves it as
`<game>:camo/<key>`, and the match carries its number (protocol 96). In jmod any gun wears any
game's camos, CoD Online's included when it is installed. The CoD Online edition has its own only,
Future Warfare none. WaW has no camos of its
own, only CoD4's menu pictures left in its files, but its guns wear the others'.

- `asset_game/src/weapon_camo.rs`: each game's table (number, key, title, menu picture), and the
  name of a worn material. **Numbers are saved and sent: add to the end, never reorder.**
- `assets/src/gun_camos.rs`: a game's own camos on its own guns, and the BO1 and BO2 copies.
- `assets/src/cross_camos.rs`: every other pairing.
- `render_frontend/src/prepare/scene/camo_slots.rs`: puts the worn pictures in the shared slots.
- `render_anim/src/occupancy/camo.rs`: which camo the gun in someone's hands wears.
- `assets/src/menu_theme_art.rs` (`load_camo_art`): the pictures in the picker.

A camo is a swap from a gun's plain materials to worn ones, so a gun is loaded once and its
camos cost materials, not models.

| game | camos | where a worn material comes from |
|---|---|---|
| MW2 | 8 | the gun's own camo models, paired with the plain one |
| CoD4 | 6 | `<material>_<key>` |
| MW3 | 13 | `<material>_<key>` |
| BO1 | 14 | a copy, `<material>@<key>`, with another pattern image |
| BO2 | 45 | a copy, `<material>@<key>`: another pattern, or a whole other material |
| CoD Online | 23 | `<material>_NN`, gold `_gld` |

## BO1

Gun materials have a camo slot (texture `0xbdba9390`), empty as `camo_off`. A worn copy puts the
pattern there, or its solid colour on the parts that take one. Gold takes the colour and specular
maps' place instead.

## BO2

`fastfile_t6/src/weapon_camo.rs` reads the camo asset a gun (or attachment) names. It holds:

- *Sets*: a pattern and a solid image, with a position and scale for that gun. The worn copy has
  the image in the same slot, and the numbers in `weaponParam2` (x, y, scale, strength).
- *Materials* (carbon, gold, diamond, the glowing packs): for each of the gun's materials, one that
  replaces it, which may take the gun's normal and specular maps. Eight numbers go to
  `weaponParam6` and `7`.

BO2 sets those parameters for each gun as it draws. jmod's worn materials hold them as constants.
The later camo packs are in `common_patch_mp`, which is read only for this. Whole materials get
their reflection raised (`REFLECTION_GAIN`): jmod reads reflection maps without the brightness
BO2 packs in their alpha, and gold is nearly all reflection.

## Any camo on any gun

There are too many guns and camos for a material of each pair (ids are 16-bit: 65,535 materials
at most, and a big map has about 25,000). So:

- Each gun material gets `CAMO_SLOTS` (10) spare copies, `<material>@slotN`. All copies of a slot
  show one shared picture. A worn camo from another game takes the slot used longest ago, and the
  renderer swaps that picture. More than 10 such camos in view at once would share.
- Camos that are more than a picture (gold, diamond) are few, so they get real copies,
  `<material>@camo<number>`.
- A gun that never had a camo (WaW's, MW2's pistols) gets the shader set of one that has.
  Guns share parts, so look at each of a gun's materials, not only whether one has a slot.

MW2's shader draws `(colour + (picture - 0.5) * alpha) * tint`, squared. Guns painted for camos
hide the pattern where alpha is low. The others, and every CoD4 gun, have full alpha: a dark
picture over their dark metal goes below zero and the square turns it bright (BO1's tiger drew
purple). Their copies use a *grey undercoat*, a BC1 copy of the colour map with only its shading,
made at load (`grey_undercoat`).

The picker lists the games first, then that game's camos.

CoD Online's 22 patterns (`weapon_detail_NN`) reach the other games' guns straight from the image
packs (`cross_camos::codol_looks`), so they are there even with its guns switched off
(`JMOD_CODOL_GUNS=0`). Its gold stays on its own guns: each has a gold skin of its own shape.

## Fixed on the way

- BO1's image header byte 7 is not MW2's sRGB flag. Reading it so made some BO1 guns almost black.
- A BO2 shader value packed late in a row was also taken as the next row (diamond drew red).
- BO2 lists no reflection maps for some map cells. Models there used map 0, which is black; they
  now use the nearest.
