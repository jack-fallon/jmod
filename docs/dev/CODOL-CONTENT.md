# CoD Online: maps, weapons and modes

What our files hold (version 1.1.1.13, about 2014), what plays in jmod, and
what the later game had that we don't. The game ran until August 2021. The
"missing" lists compare our files with the
[Chinese Wikipedia page](https://zh.wikipedia.org/wiki/使命召唤Online), so
they are only as complete as that page. Written 2026-12-22; compared the same
day with the English [Call of Duty Wiki
article](https://callofduty.fandom.com/wiki/Call_of_Duty_Online) too.

## At a glance

| | In our files | Plays in jmod | Missing (needs newer files) |
|---|---|---|---|
| Multiplayer maps | 58 | all 58 | at least 8 |
| Zombies maps | 6 | explore in Sandbox only | 2 cyborg maps |
| Spec Ops missions | 9 | no (their maps can be explored) | 6 of the 10 campaign missions |
| Weapons | 54 | 50 | about 50 |
| Modes | 19 named | 8, plus Gun Game and Sandbox | battle royale and others |

## Maps

### Multiplayer: have, all playable (58)

| Name | File |
|---|---|
| Afghan | `mp_afghan` |
| Ambush | `mp_ambush_sh` |
| Arkaden | `mp_arkaden_sh` |
| Awp Arena | `mp_awp_arena` |
| Backlot | `mp_backlot_sh` |
| Bakaara | `mp_mogadishu_sh` |
| Bloc | `mp_bloc_sh` |
| Bog | `mp_bog_sh` |
| Boomtown | `mp_boomtown` |
| Bootleg | `mp_bootleg_sh` |
| Carbon | `mp_carbon_sh` |
| Carnival | `mp_abandon_sh` |
| Carnival (Mk) | `mp_abandon_sh_mk` |
| Cha Quad | `mp_cha_quad` |
| Crash Intro | `mp_crash_intro` |
| Crossfire | `mp_cross_fire` |
| Derail | `mp_derail_sh` |
| District | `mp_district` |
| Dome | `mp_dome` |
| Fallen | `mp_fallen_sh` |
| Firing Range | `mp_firingrange` |
| Foundation | `mp_foundation_sh` |
| Hardhat | `mp_hardhat_sh` |
| Highrise | `mp_highrise` |
| Interchange | `mp_interchange_sh` |
| Invasion | `mp_invasion_sh` |
| Jardin | `mp_sd_jardin` |
| Killhouse | `mp_killhouse_sh` |
| Liberation | `mp_liberation_sh` |
| Lockdown | `mp_lockdown_sh` |
| Mideast | `mp_mideast` |
| Mission | `mp_mission_sh` |
| Nuketown | `mp_nuked` |
| Oasis | `mp_qadeem_sh` |
| Offshore | `mp_offshore` |
| Overgrown | `mp_overgrown` |
| Overwatch | `mp_overwatch_sh` |
| Piazza | `mp_italy_sh` |
| Radiation | `mp_radiation_sh` |
| Resistance | `mp_resistance_sh` |
| Rust | `mp_rust` |
| Rust (Long) | `mp_rust_long` |
| Seatown | `mp_seatown` |
| Shipment (Long) | `mp_shipment_long` |
| Showdown | `mp_showdown` |
| Skidrow | `mp_nightshift_sh` |
| Storm Spring | `mp_storm_spring` |
| Strike | `mp_strike_sh` |
| Sub Base | `mp_subbase_sh` |
| Terminal | `mp_terminal_cls` |
| Tropical Crash | `mp_crash_tropical` |
| Tropical Estate | `mp_estate_tropical` |
| Tropical Favela | `mp_fav_tropical` |
| Tunisia | `mp_tunisia` |
| Underpass | `mp_underpass` |
| Village | `mp_village` |
| Wasteland | `mp_wasteland_sh` |
| Wet Work | `mp_cargoship_sh` |

Capture the Flag can't start on Offshore: that map has no flags in it.

### Zombies: have, Sandbox only (6)

Nacht der Untoten, Verruckt, Shi No Numa, Der Riese, Kino der Toten, Zombie
Training. The maps load; the zombies rules aren't built.

### Spec Ops: in the files, not playable (9 missions)

They are add-ons to multiplayer maps, and the mission rules aren't built:

- Tropical Crash: `coop_defense`, `coop_spec`
- Tropical Estate: `coop_spec`, `coop_take`
- Tropical Favela: `coop_spec`, `coop_take`
- Killhouse: `coop_spec1`, `coop_training`
- Crash Intro: `coop_prolog`

### Campaign missions

The campaign came out after our files. What the files hold for each mission
(matching the wiki's names to the files' is our own reading):

| # | Mission | Name in the files | What we have |
|---|---|---|---|
| 1 | Identity Unknown | `coop_prolog_mp_crash_intro` | map (Crash Intro) and mission file |
| 2 | The Pickup | `coop_take_mp_fav_tropical` | map (Tropical Favela) and mission file |
| 3 | Safehouse | `coop_take_mp_estate_tropical` | map (Tropical Estate) and mission file |
| 4 | Crash | `coop_defense_mp_crash_tropical` | map (Tropical Crash) and mission file |
| 5 | Infiltration | `coop_evasion_mp_con_spring` | ending movie only |
| 6 | Sniper Fi | `coop_sniperfi_mp_con_spring` | ending movie only |
| 7 | Deadly Mist | `coop_escape_mp_storm_spring` | map (Storm Spring) |
| 8 | Betrayal | `coop_ac_mp_hunted_spring` | name only |
| 9 | Distant Bridge | `coop_suspension_mp_bridge` | name only |
| 10 | Countdown | `coop_chopper_mp_suburbs` | name only |

Sandbox's Campaign tab offers the MW2 levels that 5, 6, 8, 9 and 10 were made
from (`iw4:contingency`, `iw4:co_hunted`, `iw4:so_bridge`, `iw4:invasion`),
when MW2 has them. They are to explore: no enemies or objectives, and MW2's
season and lighting, not CoD Online's.

### Missing: not in our files

- **Named by the English wiki:** Cistern, Dark Shipment, Doomsday Drilling,
  Dwarf, Lookout, Nuclear Arena, Raid, Royal Gardens (likely our Jardin),
  Sandbox, Skyline Plaza, Standoff, Summit, Underground, Western Funland,
  Western Training Ground, Forgotten City, Spring Chinese New Year. The
  originals of Summit (BO1), Raid and Standoff (BO2) play in jmod.
- **Zombies, by the same wiki:** its cyborg maps are remakes of four we have
  (Nacht, Verruckt, Shi No Numa, Der Riese); Death March, Sunset City, Zombie
  Arena, Zombie Island and Zones 7 and 18 are not in our files
- **Multiplayer:** Spire (BO3), Skyrise (Advanced Warfare), Snow Peak, Energy
  Base, Resort, District 18 and District 7 (the last two are battle royale),
  and the New Year amusement park
- **Zombies:** Cyborg Research Lab, Cyborg Factory
- **Not matched either way:** Monastery, Brawl Dock, Oil Depot, Ruins. They
  may be ones we have under another name.

## Weapons

### Have and playable (50)

- **Assault rifles:** ACR, AK-47, AK-104, F2000, FAL, FAMAS, FF58, M14 EBR,
  M16A4, M4A1, M4A1 Tech, MTAR-X, SCAR-H, SCAR SAPR, SPBC, Type 95
- **SMGs:** Mini-Uzi, MP5K, P90, UMP45, Vector
- **LMGs:** AUG HBAR, L86 LSW, M240, MG4, RPD
- **Snipers:** AS50, Barrett .50cal, Intervention, M21 EBR, WA2000
- **Shotguns:** AA-12, M1014, Model 1887, Ranger, SPAS-12, Striker
- **Pistols:** .44 Magnum, .44 Magnum (second version, `magnumncm`), Desert
  Eagle, M9, USP .45
- **Machine pistols:** G18, M93 Raffica, PP2000, TMP
- **Launchers:** AT4, M79, RPG-7
- **Shield:** Riot Shield

SCAR SAPR, Type 95, SPBC, FF58 and M14 EBR have no body of their own in the
files and borrow an older model.

Grenades and equipment in classes come from MW2, plus one BO2 axe. Bouncing
Betty, Nova Gas, EMP Grenade and Scrambler are CoD Online's own; jmod's
Create a Class offers those four as well, and its guns. In its own edition
they follow the later game's two groups:

- **Lethal:** M67 Grenade, Throwing Knife, Combat Axe, Semtex, Bouncing
  Betty, C4, Claymore
- **Tactical:** Flashbang, Smoke Grenade, Nova Gas, Stun Grenade, EMP
  Grenade, Scrambler

### In the files, not offered (4)

- **Stinger, Javelin:** jmod has no lock-on yet
- **M79 variants:** `m79sem`, `m79wp`

### Missing: not in our files

- **Assault rifles:** AAC, AK117, AKBP, AN94, G37H, M1 Garand, MK14 (may be
  our M14 EBR), MR23, R5RGP, TAR-21 Tech, Type 97, X51
- **SMGs:** AKS-74U, MP7, silenced SMG5, Skorpion, Thompson, Vepr
- **LMGs:** M4LMG
- **Snipers:** L115A3, MSR, OTs-03, P06, Type 85 Evolution
- **Shotguns:** CSG-12, GPAS-12, Remington 870
- **Pistols:** M1911, FA1911 (automatic)
- **Launchers:** SMRS, EGM, explosive crossbow
- **Melee:** eight, including a military knife, a spring knife, three
  swords, dual blades, the Monkey King staff and the Green Dragon blade
- **Transforming guns:** all nine

## Perks, killstreaks and wildcards

The class editor lists the later game's, from the wiki. Those marked * are
greyed out as "Not built yet".

- **Perk 1:** Blind Eye, Flak Jacket, Ghost, Hardline, Lightweight, Medic*
- **Perk 2:** Cold-Blooded, Fast Hands, Hard Wired, Recon, Toughness,
  Scavenger
- **Perk 3:** Awareness, Dead Silence, Dexterity, Engineer, Marathon, Tactical
  Mask, Tactical Roll*
- **Killstreaks:** UAV Recon and RC-XD (3); Counter-UAV, Hunter Killer
  Drone and SAM Turret (4); Care Package, Predator Missile and Sentry Gun
  (5); Precision Airstrike and Mortar Team (6); Attack Helicopter and Chopper
  Gunner (7); Advanced Mortar Team and Orbital VSAT (8); Pave Low (9); Attack
  Dogs (10); Juggernaut (11); AC-130 (12); EMP (15); M.O.A.B. (25). jmod
  has them all too
- **Wildcards** (one a class, in jmod too): Primary Gunfighter, Secondary
  Gunfighter, Overkill, Perk 1, 2 and 3 Greed, Danger Close, Tactician

The wiki gives no numbers, so strengths and timings are jmod's own.

## Modes

### Playable now

Team Deathmatch, Free-for-All, Search & Destroy, Domination, Capture the
Flag, Headquarters, Sabotage, Demolition; and jmod's own Gun Game and
Sandbox. They run on jmod's rules, not CoD Online's scripts.

### In the files, not built

| Mode | Name in the files |
|---|---|
| Hardpoint | `hp` |
| Kill Confirmed | `conf` |
| Infected | `infect` |
| VIP | `vip` |
| One Flag | `oneflag` |
| Global Thermonuclear War | `gtnw` |
| Arena | `arena` |
| Combat | `combat` |
| Clan Wars | `clanwars` |
| Spec Ops | `coop` |
| Zombies | `zm` |

The files name these modes (`gametypes/<name>.txt`). Whether their full rules
are there too hasn't been checked; each would have to be written for jmod.

### Missing: added later

The English wiki also lists Leader TDM, Ground War, Search and Rescue,
Assimilation, Uplink, Sticks and Stones, Prop Hunt, One in the Chamber,
Techno-blast, Ray Gun Only and Machine Battlefield.

Battle royale (solo, duo, Escape), Werewolf, Hide and Seek, Rescue Squad,
Gold Rush, Boss TDM, the party modes (Chicken, One Shot, Sniper Only, Pistols,
Primal War), and the later survival and zombies modes.
