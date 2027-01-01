use crate::draw2d::{Draw2dCmd, Draw2dList, Draw2dOp, Draw2dProvenance, tessellate_fonts};
use crate::gaps::{GapCause, HudPresentationGaps};
use crate::gpu_list::{HudTessPass, TessJob};
use crate::images::HudImages;
use assets::{MenuCatalog, PreparedWeapons};
use bevy::prelude::*;
use net::{CgFrameClock, LocalPresentClient, PresentedSnapshot};
use std::collections::HashMap;

#[derive(Component)]
pub(crate) struct UseHintRaster;

/// The icon ratio of a picture twice as wide as it is tall, as kill icons are.
const WIDE_ICON: i32 = 1;

#[derive(Default)]
pub(crate) struct HintMemory {
    caption: Option<(
        String,
        String,
        Option<(assets::AssetNamespace, String, i32, bool)>,
    )>,
    last_seen: f64,
}

pub(crate) fn update(
    surface: Res<crate::surface::Hud2dSurface>,
    catalog: Option<Res<MenuCatalog>>,
    strings: Option<Res<assets::PreparedLocalizedStrings>>,
    presented: Res<PresentedSnapshot>,
    local: Res<LocalPresentClient>,
    cg_clock: Res<CgFrameClock>,
    input: Res<frame::HudInputView>,
    mut pass: ResMut<HudTessPass>,
    cameras: Query<(&Camera, &GlobalTransform), With<Camera3d>>,
    weapons: Option<Res<PreparedWeapons>>,
    mut gaps: ResMut<HudPresentationGaps>,
    mut hud_images: ResMut<HudImages>,
    mut images: ResMut<Assets<Image>>,
    time: Res<Time>,
    mut memory: Local<HintMemory>,
    (view, teams): (
        Option<Res<frame::ViewSubject>>,
        Option<Res<assets::SessionTeamSettings>>,
    ),
) {
    pass.use_hint = TessJob::Hide;
    if !surface.is_ready() || input.menu_open || view.as_ref().is_some_and(|v| v.hides_hud()) {
        memory.caption = None;
        return;
    }
    let Some(snapshot) = presented.snapshot() else {
        memory.caption = None;
        return;
    };
    if let Some(catalog) = catalog.as_deref() {
        let previous = presented
            .interpolation_pair()
            .map(|(before, _, phase)| (before, phase));
        let quads = crate::objectives::draw(
            &surface,
            catalog,
            strings.as_ref().map(|s| &s.0),
            snapshot,
            previous,
            local.0,
            cg_clock.time(),
            cameras.iter().find(|(c, _)| c.is_active),
            teams.as_deref().map(|t| &t.0),
        );
        if !quads.is_empty() {
            pass.use_hint = TessJob::Quads(quads);
        }
    }
    if snapshot.meta.phase != sim::MatchPhase::Playing {
        memory.caption = None;
        return;
    }
    let Some(ps) = presented.alive_player(local.0) else {
        memory.caption = None;
        return;
    };
    // MW2: a landed care package tells whoever stands at it what it holds
    // and which key takes it, until they start taking it.
    let near_crate = snapshot.meta.care_packages.iter().find(|package| {
        cg_clock.time() >= package.ready_at_ms
            && package.capture_ms != sim::CRATE_TAKEN
            && package.capturer != Some(local.0)
            && package
                .origin
                .iter()
                .zip(ps.origin)
                .map(|(a, b)| (a - b) * (a - b))
                .sum::<f32>()
                <= gamemode_iw4::killstreaks::CRATE_USE_RADIUS.powi(2)
    });
    let result = (|| {
        if let Some(package) = near_crate {
            let bind = input
                .use_key
                .as_deref()
                .or_else(|| strings.as_ref()?.0.text(hud_iw4::KEY_UNBOUND))
                .ok_or_else(|| "KEY_UNBOUND localization missing".to_owned())?;
            let what = match package.contents {
                gamemode_iw4::killstreaks::CrateContents::Ammo => "Ammo",
                gamemode_iw4::killstreaks::CrateContents::Streak(streak) => {
                    streak.title(sim::streak_set())
                }
            };
            return Ok(Some((
                assets::codol_text::tr("Hold ^3&&1^7 for &&2")
                    .replace("&&1", bind)
                    .replace("&&2", &assets::codol_text::shown(what)),
                "jmod_care_package".to_owned(),
                None,
            )));
        }
        if let Some(view) = &snapshot.meta.zombies {
            let Some(hint) = view.players.iter().find(|p| p.id == local.0).and_then(|p| p.hint) else {
                return Ok(None);
            };
            let bind = input
                .use_key
                .as_deref()
                .or_else(|| strings.as_ref()?.0.text(hud_iw4::KEY_UNBOUND))
                .ok_or_else(|| "KEY_UNBOUND localization missing".to_owned())?;
            let gun = |weapon: u32| {
                if weapons.as_ref().is_some_and(|w| w.0.name_of(weapon).starts_with("bowie_knife")) {
                    return "Bowie Knife".to_owned();
                }
                if weapons.as_ref().is_some_and(|w| w.0.name_of(weapon).starts_with("tazer_knuckles")) {
                    return "Galvaknuckles".to_owned();
                }
                if weapons.as_ref().is_some_and(|w| w.0.name_of(weapon).starts_with("sickle_knife")) {
                    return "Sickle".to_owned();
                }
                if weapons.as_ref().is_some_and(|w| w.0.name_of(weapon).contains("cymbal_monkey")) {
                    return "Monkey Bombs".to_owned();
                }
                weapons
                    .as_ref()
                    .zip(strings.as_ref())
                    .and_then(|(weapons, strings)| gun_name(&weapons.0, &strings.0, weapon).ok())
                    .unwrap_or_default()
                    .to_owned()
            };
            let text = zombie_text(hint, bind, gun);
            // Black Ops 2's is a stronger drink.
            let text = if view.black_ops_2 { text.replace("Double Tap", "Double Tap II") } else { text };
            return Ok(Some((text, "jmod_zombies".to_owned(), None)));
        }
        if ps.cursor_hint <= 4
            && !snapshot
                .meta
                .map_doors
                .as_ref()
                .is_some_and(|d| d.hints.contains(&local.0))
            && !snapshot
                .meta
                .objectives
                .bombs
                .iter()
                .any(|b| !b.destroyed && b.view.users.contains(&local.0))
        {
            return Ok(None);
        }
        let bind = input
            .use_key
            .as_deref()
            .or_else(|| strings.as_ref()?.0.text(hud_iw4::KEY_UNBOUND))
            .ok_or_else(|| "KEY_UNBOUND localization missing".to_owned())?;
        if let Some(doors) = &snapshot.meta.map_doors
            && doors.hints.contains(&local.0)
        {
            let (text, key) = if doors.unavailable(snapshot.tick.0.saturating_mul(50)) {
                (
                    "Door Switch is Unavailable".to_owned(),
                    "MP_HOLD_DOOR_SWITCH_UNAVAILABLE",
                )
            } else {
                (
                    assets::codol_text::tr("Hold ^3&&1^7 to Operate Doors").replace("&&1", bind),
                    "MP_HOLD_TO_OPERATE_DOORS",
                )
            };
            return Ok(Some((text, key.to_owned(), None)));
        }
        if snapshot.meta.kind.is_bomb_mode()
            && let Some(site) = snapshot
                .meta
                .objectives
                .bombs
                .iter()
                .find(|b| !b.destroyed && b.view.users.contains(&local.0))
        {
            if site.user == Some(local.0) {
                return Ok(None);
            }
            let key = if site.planted_at_ms.is_some() {
                "PLATFORM_HOLD_TO_DEFUSE_EXPLOSIVES"
            } else {
                "PLATFORM_HOLD_TO_PLANT_EXPLOSIVES"
            };
            let template = strings
                .as_ref()
                .and_then(|s| s.0.text(key))
                .ok_or_else(|| format!("missing {key}"))?;
            let unbound = strings
                .as_ref()
                .and_then(|s| s.0.text(hud_iw4::KEY_UNBOUND))
                .ok_or_else(|| "KEY_UNBOUND localization missing".to_owned())?;
            let text = hud_iw4::replace_directive(template, |cmd| {
                if matches!(cmd, "+activate" | "+usereload") {
                    bind.to_owned()
                } else {
                    hud_iw4::unbound_directive(unbound, cmd)
                }
            })
            .replace("&&1", bind);
            return Ok(Some((text, key.to_owned(), None)));
        }
        if ps.cursor_hint <= 4 {
            return Ok(None);
        }
        let weapon = (ps.cursor_hint - 4) as u32;
        let weapons = weapons
            .as_ref()
            .ok_or_else(|| "weapon catalog missing".to_owned())?;
        let strings = strings
            .as_ref()
            .ok_or_else(|| "localized strings missing".to_owned())?;
        let primary_count = ps
            .weapons
            .iter()
            .filter(|&&w| {
                w > 0
                    && weapons
                        .0
                        .facts_of(w as u32)
                        .is_some_and(|f| f.inventory_type == 0)
            })
            .count();
        let offhand = weapons
            .0
            .facts_of(weapon)
            .is_some_and(|f| f.offhand_class != 0);
        let key = if offhand || primary_count < 2 {
            "PLATFORM_PICKUPNEWWEAPON"
        } else {
            "PLATFORM_SWAPWEAPONS"
        };
        let template = strings
            .0
            .text(key)
            .ok_or_else(|| format!("missing {key}"))?;
        let name = gun_name(&weapons.0, &strings.0, weapon)?;
        let text = format!("{} {}", template.replace("&&1", bind), name);
        // A gun without a picture of its own (many of CoD Online's, COD4's
        // and WaW's name only a kill icon) still gets its prompt.
        let icon = weapons
            .0
            .pickup_icon_of(weapon)
            .or_else(|| {
                weapons
                    .0
                    .kill_icon_image_of(weapon)
                    .or_else(|| {
                        (weapons.0.namespace_of(weapon) == Some(assets::AssetNamespace::Codol))
                            .then(|| crate::codol_hud::gun_picture(weapons.0.name_of(weapon)))
                            .flatten()
                    })
                    .map(|image| (image, WIDE_ICON))
            })
            .zip(weapons.0.hud_icon_namespace_of(weapon))
            .map(|((image, ratio), namespace)| {
                (
                    namespace,
                    image.to_owned(),
                    ratio,
                    ps.cursor_hint_dual_wield != 0,
                )
            });
        Ok::<_, String>(Some((text, key.to_owned(), icon)))
    })();
    match result {
        Ok(Some(caption)) => {
            memory.caption = Some(caption);
            memory.last_seen = time.elapsed_secs_f64();
        }
        Ok(None) => {}
        Err(reason) => {
            gaps.raise(GapCause::CursorHintMissing { reason });
            memory.caption = None;
            return;
        }
    }

    let alpha = (1.0 - (time.elapsed_secs_f64() - memory.last_seen) / 0.1).clamp(0.0, 1.0) as f32;
    let Some((text, key, icon)) = memory.caption.as_ref().filter(|_| alpha > 0.0) else {
        return;
    };
    // A picture that will not load costs the prompt its picture, not its text.
    let icon = icon.as_ref().filter(|(namespace, image, ..)| {
        let loaded = hud_images.get(*namespace, image, &mut images).is_some();
        if !loaded {
            gaps.raise(GapCause::CursorHintMissing {
                reason: format!("image {image}: {:?}", hud_images.miss_reason()),
            });
        }
        loaded
    });
    let Some(catalog) = catalog else {
        gaps.raise(GapCause::NoFontCatalog);
        return;
    };
    let Some(item) = catalog
        .get("hud_fullscreen")
        .and_then(|m| m.items.iter().find(|i| i.owner_draw == 72))
    else {
        gaps.raise(GapCause::CursorHintMissing {
            reason: "hud_fullscreen ownerDraw 72 missing".into(),
        });
        return;
    };
    let font_name = hud_iw4::ui_get_font_handle(
        item.font_enum,
        surface.scale_virtual_to_real()[1],
        item.text_scale,
    );
    let Some(font) = catalog.font(font_name) else {
        gaps.raise(GapCause::FontMissing {
            name: font_name.to_owned(),
        });
        return;
    };
    let nscale = hud_iw4::r_normalized_text_scale(font.pixel_height, item.text_scale);

    let width = crate::chrome::ui_text_width(font, text, item.text_scale)
        - if icon.is_some() {
            crate::chrome::ui_text_width(font, " ", item.text_scale)
        } else {
            0.0
        };
    let height = hud_iw4::ui_text_height(item.text_scale);
    let horz = i32::from(item.rect.horz_align);
    let vert = i32::from(item.rect.vert_align);
    let rect = surface.apply_rect(
        -width * 0.5,
        item.rect.y + height * 0.5,
        nscale,
        nscale,
        horz,
        vert,
    );
    let mut color = item.fore_color;
    color[3] *= alpha;
    let mut cmds = vec![Draw2dCmd {
        material_namespace: crate::images::HUD_CHROME_NAMESPACE,
        x: rect.x,
        y: rect.y,
        w: rect.w,
        h: rect.h,
        s0: 0.0,
        t0: 0.0,
        s1: 1.0,
        t1: 1.0,
        color,
        material: assets::AssetRef::bare_name(&font.material).to_owned(),
        op: Draw2dOp::TextRun {
            font: font_name.into(),
            scale: nscale,
            text: text.clone(),
            loc_key: key.clone(),
            style: item.text_style,
            fx: None,
            glow: None,
        },
        provenance: Draw2dProvenance::CgDraw { site: "use_hint" },
        layer: 1,
    }];
    if let Some((namespace, image, ratio, dual)) = icon {
        let (sx, sy) = match ratio {
            0 => (1.0, 1.0),
            1 => (2.0, 1.0),
            _ => (2.0, 0.5),
        };
        let (w, h) = (item.rect.w * sx, item.rect.h * sy);
        let y = item.rect.y - h * 0.5 + height * (if *dual { sx } else { 1.0 }) * 1.5;
        let placement = if *dual {
            let offset = (h - w) * 0.5;
            vec![(-h + offset, w), (h - offset, -w)]
        } else {
            vec![(-w * 0.5, w)]
        };
        for (x, w) in placement {
            let rect = surface.apply_rect(x, y, w, h, horz, vert);
            cmds.push(Draw2dCmd {
                material_namespace: *namespace,
                x: rect.x,
                y: rect.y,
                w: rect.w,
                h: rect.h,
                s0: 0.0,
                t0: 0.0,
                s1: 1.0,
                t1: 1.0,
                color,
                material: image.clone(),
                op: Draw2dOp::StretchPic,
                provenance: Draw2dProvenance::CgDraw { site: "use_hint" },
                layer: 1,
            });
        }
    }
    let mut fonts = HashMap::new();
    fonts.insert(font_name.to_owned(), font);
    let (mut quads, _) = tessellate_fonts(&Draw2dList { cmds }, &fonts);
    if icon.as_ref().is_some_and(|(_, _, _, dual)| *dual) {
        let start = quads.len().saturating_sub(2);
        for (q, sign) in quads[start..].iter_mut().zip([1.0, -1.0]) {
            let center = [
                (q.xy[0][0] + q.xy[2][0]) * 0.5,
                (q.xy[0][1] + q.xy[2][1]) * 0.5,
            ];
            for point in &mut q.xy {
                let x = point[0] - center[0];
                let y = point[1] - center[1];
                *point = [center[0] - sign * y, center[1] + sign * x];
            }
        }
    }
    if let TessJob::Quads(existing) = &mut pass.use_hint {
        existing.extend(quads);
    } else {
        pass.use_hint = TessJob::Quads(quads);
    }
}

/// What a gun is called in a prompt.
fn gun_name<'a>(
    weapons: &'a assets::WeaponRegistry,
    strings: &'a assets::LocalizeCatalog,
    weapon: u32,
) -> Result<&'a str, String> {
    if let Some(name) = crate::weapon_name::codol_name(weapons, weapon) {
        return Ok(name);
    }
    let key = weapons
        .display_name_key_of(weapon)
        .ok_or_else(|| format!("weapon {weapon}: display name missing"))?;
    Ok(weapons
        .identity_namespace_of(weapon)
        .map_or_else(|| strings.text(key), |ns| strings.text_in(ns, key))
        .unwrap_or_else(|| weapons.name_of(weapon)))
}

/// What the thing in front does in a Zombies match, and its price.
fn zombie_text(hint: sim::ZombieHint, bind: &str, gun: impl Fn(u32) -> String) -> String {
    use assets::codol_text::{shown, tr};
    use sim::ZombieHint as Z;
    let cost = |text: String, cost: i32| format!("{text} {}", tr("[Cost: &&1]").replace("&&1", &cost.to_string()));
    let text = match hint {
        Z::Door { cost: c } => cost(tr("Hold ^3&&1^7 to Open Door").to_owned(), c),
        Z::Debris { cost: c } => cost(tr("Hold ^3&&1^7 to Clear Debris").to_owned(), c),
        Z::Gun { weapon, cost: c } => cost(tr("Hold ^3&&1^7 for &&2").replace("&&2", &gun(weapon)), c),
        Z::Ammo { weapon, cost: c } => cost(tr("Hold ^3&&1^7 for &&2 Ammo").replace("&&2", &gun(weapon)), c),
        Z::Perk { perk, cost: c } => {
            let title = sim::zombies_map::ZombiePerk::ALL
                .into_iter()
                .find(|p| *p as u8 == perk)
                .map_or("", |p| p.title());
            cost(tr("Hold ^3&&1^7 for &&2").replace("&&2", &shown(title)), c)
        }
        Z::Box { cost: c } => cost(tr("Hold ^3&&1^7 for a Random Weapon").to_owned(), c),
        Z::TakeGun { weapon } => tr("Hold ^3&&1^7 to Take &&2").replace("&&2", &gun(weapon)),
        Z::Pack { cost: c } => cost(tr("Hold ^3&&1^7 to Pack-a-Punch Your Weapon").to_owned(), c),
        Z::Power => tr("Hold ^3&&1^7 to Turn On the Power").to_owned(),
        Z::NeedsPower => tr("You must turn on the power first").to_owned(),
        Z::Repair => tr("Hold ^3&&1^7 to Rebuild Barrier").to_owned(),
        Z::Trap { cost: c, kind } => {
            let what = match kind {
                1 => "Hold ^3&&1^7 to Activate the Fire Trap",
                2 => "Hold ^3&&1^7 to Activate the Flogger",
                3 => "Hold ^3&&1^7 to Activate the Fan Trap",
                4 => "Hold ^3&&1^7 to Activate the Acid Trap",
                5 => "Hold ^3&&1^7 to Activate the Tower Trap",
                _ => "Hold ^3&&1^7 to Activate the Electric Barrier",
            };
            cost(tr(what).to_owned(), c)
        }
        Z::Suit => tr("Hold ^3&&1^7 to Take a Space Suit (P.E.S.)").to_owned(),
        Z::Hacker => tr("Hold ^3&&1^7 to Take the Hacking Device").to_owned(),
        Z::Hack { what: 255, .. } => tr("Excavator Control: Needs the Hacking Device").to_owned(),
        Z::Hack { cost: price, what, done } => {
            let about = tr(match what {
                0 => "Hold ^3&&1^7 to Stop the Excavator",
                1 => "Hold ^3&&1^7 to Hack the Door",
                2 => "Hold ^3&&1^7 to Hand Back the Perk",
                3 => "Hold ^3&&1^7 to Hack the Pack-a-Punch Machine",
                4 => "Hold ^3&&1^7 to Hack the Barrier",
                5 => "Hold ^3&&1^7 to Change the Power-Up",
                6 => "Hold ^3&&1^7 to Spin Again",
                7 => "Hold ^3&&1^7 to Sell the Weapon",
                8 => "Hold ^3&&1^7 to Halve the Ammo Price",
                10 => "Hold ^3&&1^7 to Hack the Console",
                11 => "Hold ^3&&1^7 to Hack the Terminal",
                _ => "Hold ^3&&1^7 to Call the Mystery Box",
            });
            match (done, price) {
                (1.., _) => format!("{}  {done}%", tr("Hacking")),
                (_, 0) => about.to_owned(),
                (_, ..0) => format!("{about} [+{}]", -price),
                _ => cost(about.to_owned(), price),
            }
        }
        Z::Bench { thing, step, done } => {
            use sim::bench_step as s;
            let title = sim::zombies_map::THINGS.get(usize::from(thing)).map_or("", |t| t.title);
            let button = "Hold ^3&&1^7";
            match step {
                s::PART if title == "Cell Key" || title == "Booze" || title == "Candy" => {
                    format!("{button} {} {}", tr("to Take"), tr(title))
                }
                s::PART => tr("Hold ^3&&1^7 to Pick Up Part").to_owned(),
                s::BUILD if done > 0 => format!("{} {}  {done}%", tr("Building"), tr(title)),
                s::BUILD => format!("{button} {} {}", tr("to Build"), tr(title)),
                s::LACKS => tr("Additional Parts Required").to_owned(),
                s::TAKE => format!("{button} {} {}", tr("to Take"), tr(title)),
                s::DIP => tr("Hold ^3&&1^7 to Turn the Blundergat into the Acid Gat").to_owned(),
                s::DIPPING => tr("Working...").to_owned(),
                _ => tr("Hold ^3&&1^7 to Take the Acid Gat").to_owned(),
            }
        }
        Z::Alert => tr("Hold ^3&&1^7 to Activate the DEFCON Switch").to_owned(),
        Z::Lift { cost: 0, what } => tr(match what {
            2 => "Hold ^3&&1^7 to Activate the Zip Line",
            5 => "Hold ^3&&1^7 to Call Lunar Lander",
            6 => "Hold ^3&&1^7 to Launch Rocket",
            7 => "Rocket Launch Is Waiting for Authorization",
            10 => "Hold ^3&&1^7 to Take Hell's Retriever",
            11 => "Fire at It to Power It",
            12 => "Hold ^3&&1^7 to Enter Afterlife",
            14 => "Hold ^3&&1^7 to Call the Gondola",
            15 => "Hold ^3&&1^7 to Unlock",
            16 => "The Warden's Key Is Required",
            17 => "Hold ^3&&1^7 to Start the Dryer",
            18 => "Hold ^3&&1^7 to Board the Plane",
            19 => "Hold ^3&&1^7 to Sit in the Electric Chair",
            21 => "Hold ^3&&1^7 to Unlock the Cell",
            22 => "The Cell Key Is Required",
            23 => "Hold ^3&&1^7 to Give Booze",
            24 => "Hold ^3&&1^7 to Give Candy",
            25 => "Hold ^3&&1^7 to Open Door",
            26 => "Hold ^3&&1^7 to Close Door",
            27 => "Knife It to Get Free",
            28 => "Hold ^3&&1^7 for Blundergat",
            29 => "Hold ^3&&1^7 to Sink the Spoon",
            30 => "Hold ^3&&1^7 to Stir the Tub",
            31 => "Hold ^3&&1^7 to Take the Golden Spork",
            39 => "Hold ^3&&1^7 to Take the Remington 870 MCS Drawing",
            40 => "Hold ^3&&1^7 to Take the AN-94 Drawing",
            41 => "Hold ^3&&1^7 to Take the SVU-AS Drawing",
            42 => "Hold ^3&&1^7 to Take the Galvaknuckles Drawing",
            43 => "Hold ^3&&1^7 to Take the AK-74u Drawing",
            44 => "Hold ^3&&1^7 to Take the PDW-57 Drawing",
            45 => "Hold ^3&&1^7 to Draw the Remington 870 MCS Here",
            46 => "Hold ^3&&1^7 to Draw the AN-94 Here",
            47 => "Hold ^3&&1^7 to Draw the SVU-AS Here",
            48 => "Hold ^3&&1^7 to Draw the Galvaknuckles Here",
            49 => "Hold ^3&&1^7 to Draw the AK-74u Here",
            50 => "Hold ^3&&1^7 to Draw the PDW-57 Here",
            32 => "Hold ^3&&1^7 to Call the Elevator",
            51 => "Hold ^3&&1^7 to Climb onto the Tank",
            52 => "Hold ^3&&1^7 to Start the Tank",
            53 => "The Tank is Cooling Down",
            55 => "Hold ^3&&1^7 to Leave the Robot",
            56 => "Hold ^3&&1^7 to Place the Gramophone",
            57 => "Hold ^3&&1^7 to Pick Up the Gramophone",
            58 => "The Gramophone and the Right Record Are Required",
            59 => "Hold ^3&&1^7 to Open the Portal",
            60 => "Hold ^3&&1^7 to Pick Up the Shovel",
            61 => "Hold ^3&&1^7 to Dig",
            62 => "A Shovel Is Required",
            63 => "Hold ^3&&1^7 to Pull the Lever",
            64 => "Hold ^3&&1^7 to Turn the Switch",
            65 => "Hold ^3&&1^7 to Place the Staff",
            66 => "Hold ^3&&1^7 to Take the Staff",
            67 => "Hold ^3&&1^7 to Open the Reward Box",
            68 => "Hold ^3&&1^7 to Take the Reward",
            69 => "Challenge: Kill 115 Zombies With Headshots",
            70 => "Challenge: Start 6 Generators",
            71 => "Challenge: Spend 30,000 Points",
            72 => "Challenge: Fill the 4 Soul Boxes",
            73 => "Every Challenge Is Complete",
            74 => "Hold ^3&&1^7 to Take the Muddy Tablet",
            75 => "Hold ^3&&1^7 to Wash the Tablet",
            76 => "Hold ^3&&1^7 to Take the Tablet",
            77 => "Hold ^3&&1^7 to Place the Tablet",
            78 => "Hold ^3&&1^7 to Take the G-Strikes",
            79 => "Hold ^3&&1^7 to Press the Button",
            80 => "Hold ^3&&1^7 to Pick Up the Maxis Drone",
            81 => "Hold ^3&&1^7 to Enter Agartha",
            82 => "Hold ^3&&1^7 to Add Part",
            83 => "Hold ^3&&1^7 to Take the Lantern",
            84 => "Hold ^3&&1^7 to Hang the Lantern",
            85 => "Hold ^3&&1^7 to Use the Guillotine",
            86 => "Hold ^3&&1^7 to Search the Body",
            87 => "Hold ^3&&1^7 to Use the Switch",
            88 => "Hold ^3&&1^7 to Ring the Bell",
            89 => "Hold ^3&&1^7 to Throw a Coin",
            90 => "Hold ^3&&1^7 to Pick Up the Ball",
            91 => "Hold ^3&&1^7 to Put Down the Ball",
            92 => "Hold ^3&&1^7 to Place the Ball on the Trample Steam",
            93 => "Hold ^3&&1^7 to Turn Off the Power",
            94 => "Hold ^3&&1^7 to Climb onto the Roof",
            95 => "Hold ^3&&1^7 to Pick Up the Navigation Card",
            96 => "Hold ^3&&1^7 to Use the Navigation Card",
            97 => "Press ^3&&1^7 to Push the Button",
            54 => "Hold ^3&&1^7 to Call the Tank",
            33 => "Hold ^3&&1^7 to Pick Up the Turbine",
            34 => "Hold ^3&&1^7 to Pick Up the Turret",
            35 => "Hold ^3&&1^7 to Pick Up the Electric Trap",
            36 => "Hold ^3&&1^7 to Pick Up the Trample Steam",
            37 => "Hold ^3&&1^7 to Pick Up the Subwoofer",
            38 => "Hold ^3&&1^7 to Pick Up the Head Chopper",
            _ => "Hold ^3&&1^7 to Call the Elevator",
        })
        .to_owned(),
        Z::Lift { cost: price, what: 1 } => cost(tr("Hold ^3&&1^7 to Use the Zip Line").to_owned(), price),
        Z::Lift { cost: price, what: 4 } => cost(tr("Hold ^3&&1^7 to Use Lunar Lander").to_owned(), price),
        Z::Lift { cost: price, what: 9 } => cost(tr("Hold ^3&&1^7 to Start the Generator").to_owned(), price),
        Z::Lift { cost: price, what: 20 } => cost(tr("Hold ^3&&1^7 to Break the Lock").to_owned(), price),
        Z::Lift { cost: price, what: 13 } => cost(tr("Hold ^3&&1^7 to Use the Gondola").to_owned(), price),
        Z::Lift { cost: price, what: 8 } => cost(tr("Hold ^3&&1^7 to Ride the Minecart").to_owned(), price),
        Z::Lift { cost: price, what: 52 } => cost(tr("Hold ^3&&1^7 to Start the Tank").to_owned(), price),
        Z::Lift { cost: price, what: 54 } => cost(tr("Hold ^3&&1^7 to Call the Tank").to_owned(), price),
        Z::Lift { cost: price, .. } => cost(tr("Hold ^3&&1^7 to Use the Elevator").to_owned(), price),
        Z::Teleporter { step: 4 } => cost(tr("Hold ^3&&1^7 to Teleport").to_owned(), 1_500),
        Z::Teleporter { step } => tr(match step {
            0 => "Hold ^3&&1^7 to Initiate Link to Mainframe",
            1 => "Hold ^3&&1^7 to Link Pad to Mainframe",
            2 => "Hold ^3&&1^7 to Teleport",
            _ => "Teleporter Is Cooling Down",
        })
        .to_owned(),
        Z::Revive { .. } => tr("Hold ^3&&1^7 to Revive").to_owned(),
    };
    text.replace("&&1", bind)
}
