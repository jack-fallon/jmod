# Native NX1 weapons

Future Warfare imports these base weapons from the local NX1 fastfiles:

See the [native gun roster](NX1-WEAPON-ROSTER.md) for names, keys and magazines.

In Create-a-Class, choose Primary or Secondary → an nx1 weapon category,
select a weapon, then pick up to two of its attachments (pick one, reopen the
list and pick another; picking a chosen one removes it). The class saves
automatically; select it when spawning.

Attachments are NX1's own: each gun offers the attachments in NX1's
`mp/statstable.csv`, named and described from `mp/attachmenttable.csv`, and
each choice is NX1's source variant weapon (`ecr_acog_mp` and so on), which
shows its attachments by the gun's hide tags. As on the Xbox, every NX1 gun
takes two attachments, as if Bling were always on; pairs follow
`mp/attachmentcombos.csv`, and their variants list the attachments
alphabetically. In the console, give a variant by its key, for example
`give nx1:weapon/ecr_acog_mp` or `give nx1:weapon/ecr_acog_silencer_mp`. Underbarrel grenade launchers,
the adjustable stock and KSG slugs are alternate modes, toggled with D-pad left
(`+actionslot 3`) as on the Xbox. Thermal scopes switch to a thermal view while aimed. Pistols, machine pistols and launchers use Secondary.
Existing MW2 equipment remains available as separate choices.
Shotguns currently use base buckshot; alternate ammunition is not enabled.
Pulse Rifle and ESR recharge their magazines while held or holstered.
Their source base definitions have no reserve ammunition or magazine reload.
Laser Rifle also recharges its 64 cells. It uses source M16 prototype assets;
its beam is not visible yet. The beam reaches the draw plan with correct geometry
and its source material (`gfx_laserrifle_laser`, an additive round glow from
`code_post_gfx_mp`), but nothing appears on screen even at ten times its width; the
next step is the code-mesh draw itself. The glow image also needs sampling across the
beam rather than along it, or the beam is dark everywhere but its midpoint.
The Ares minigun's grey look is authored: its material's only colour image
(`opfor_turks_juggernaut_upper_body_col`) is a flat placeholder in this build, as is
the AJAX missile's.
M320 uses source XCR/M203 prototype assets, one loaded grenade and two reserve.
It has no ADS; grenades arm after travelling 375 units. Closer direct hits can kill
without splash. Source projectile motion/damage use the native simulation.
CDD has two loaded rounds and 18 reserve. XM25 and Noisy Cricket base definitions
have no reserve; their airburst, smoke and reward-granting mechanics are deferred.
Needler has five loaded needles and 15 reserve. Needles stick to players or the
world and detonate after 1.25 seconds; player attachments follow the struck bone.
It uses source Striker prototype assets; explosion effect fidelity remains partial.
RPG-7 starts with one loaded rocket and one reserve; source gun, held rocket and
flying rocket models use the native missile path. Smoke-trail fidelity is partial.
AJAX has one missile and no reserve. Source-supported free fire works; optional
lock-on and homing remain unfinished. Mandatory-lock launchers are not admitted.
G3 Grenadier is a semi-automatic rifle with 20 rounds and 280 reserve. Its
underbarrel launcher is an alternate mode with 20 grenades and no reserve; they
fly free and explode on impact. Programmed airburst distance is not implemented.

After a map loads, `give nx1:weapon/scar2_mp` equips the SCAR directly.
A scripted launch can use `--cmds 'wait world; spawn assault;
force_match_start; give nx1:weapon/scar2_mp'`.
Configure the asset paths and native launcher as in [Future Warfare](FUTURE-WARFARE.md).
XMA audio requires FFmpeg on PATH or the `JMOD_FFMPEG` environment variable.

The importer owns source definitions, gun/hands/world models, supported source
clips, colour images, HUD icons, sounds, muzzle effects and tracer definitions.
Shared material stubs resolve against NX1's graphics archive. Shared sound
references resolve their source dependencies before decoding the requested aliases.
Per-weapon hide tags select visible surfaces; shared models retain surfaces
needed by either weapon. Materials use compatible native shaders, including
premultiplied additive output for transparent lit-source stencil masks.

Full NX1 shader behavior remains incomplete. Source heat distortion,
some ECR world-flash layers, shell ejection and the ECR fire-screen flipbook
are not fully imported. Some generic pickup/putaway sound aliases are unavailable.
Source sound falloff curves and shared graphics-archive references are imported
for positional explosion playback.
These are native IW4L weapons; no original process or UDP renderer is used.
