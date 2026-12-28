//! Outfits of the two games the reviewed audit does not cover: CoD Online's
//! ready-made characters and NX1's soldiers. Metadata only, like the audit.

use crate::{Faction, Section};

/// One of these outfits. CoD Online's model is a look put together from
/// parts (`tf:hea_ghost,...`), NX1's a body and its head in a zone of its own.
#[derive(Clone, Copy, Debug)]
pub struct Guest {
    pub game: &'static str,
    pub model: &'static str,
    pub head: &'static str,
    pub zone: &'static str,
    pub faction: Faction,
    pub section: Section,
    pub family: &'static str,
    pub variant: &'static str,
}

/// The guest outfit `game:model`.
pub fn guest(game: &str, model: &str) -> Option<&'static Guest> {
    GUESTS.iter().find(|guest| guest.game == game && guest.model == model)
}

const fn codol(
    model: &'static str,
    faction: Faction,
    section: Section,
    family: &'static str,
    variant: &'static str,
) -> Guest {
    Guest { game: "codol", model, head: "", zone: "codol:common_gametype_mp", faction, section, family, variant }
}

const fn nx1(
    model: &'static str,
    head: &'static str,
    zone: &'static str,
    faction: Faction,
    section: Section,
    family: &'static str,
    variant: &'static str,
) -> Guest {
    Guest { game: "nx1", model, head, zone, faction, section, family, variant }
}

#[rustfmt::skip]
pub const GUESTS: &[Guest] = &[
    codol("tf:hea_ghost,heg_none,eye_ghost,fja_ghost,ves_spcs,bar_spcsassault,han_tactical,fpa_alpha,boo_standard", Faction::Allies, Section::Characters, "Ghost", "Man"),
    codol("tf:hea_soap,heg_soap,eye_none,fja_soapshirt,ves_none,bar_none,han_fingerless,fpa_pants,boo_standard", Faction::Allies, Section::Characters, "Soap", "Default"),
    codol("tf:hea_price,heg_boonie,eye_none,fja_bdurolled,ves_ceramdisk,bar_ceramdiskassault,han_leather,fpa_pants,boo_support", Faction::Allies, Section::Characters, "Price", "Default"),
    codol("tf:hea_veiga,heg_usmc,eye_ski,fja_alpha,ves_ceramdisk,bar_ceramdiskassault,han_tactical,fpa_alpha,boo_standard", Faction::Allies, Section::Soldiers, "Task Force Rifleman", "Man"),
    codol("tf:hea_sean,heg_composite,eye_ski,fja_pro,ves_pro,bar_proassault,han_tactical,fpa_pro,boo_conceptb", Faction::Allies, Section::Soldiers, "Pro Operator", "Default"),
    codol("tf:hea_victor,heg_victor,eye_none,fja_lw,ves_lw,bar_lwsmg,han_lw,fpa_lw,boo_climb", Faction::Allies, Section::Soldiers, "Light Recon", "Default"),
    codol("tf:hea_simohayha,heg_none,eye_none,fja_sniper,ves_sniper,bar_sniperghillie,han_fingerless,fpa_sniper,boo_standard", Faction::Allies, Section::Soldiers, "Marksman", "Default"),
    codol("tf:hea_odom,heg_boonie,eye_none,fja_zuozhanfu,ves_kevlar,bar_kevlarassault,han_tactical,fpa_zuozhanfu,boo_standard", Faction::Allies, Section::Soldiers, "Field Uniform", "Default"),
    codol("tf:hea_sean,heg_bandana,eye_aviators,fja_seal,ves_none,bar_none,han_worn,fpa_board,boo_climb", Faction::Allies, Section::Soldiers, "Navy SEALs", "Default"),
    codol("tf:hea_odom,heg_baseball,eye_aviators,fja_jeans,ves_none,bar_none,han_hands,fpa_soccomjeans,boo_converse", Faction::Allies, Section::Soldiers, "Undercover", "Default"),
    codol("tf:gen_f,hea_ghost,heg_none,eye_ghost,fja_ghost,ves_spcs,bar_spcsassault,han_tactical,fpa_alpha,boo_standard", Faction::Allies, Section::Characters, "Ghost", "Woman"),
    codol("tf:gen_f,hea_gill,heg_gill,eye_none,fja_alpha,ves_none,bar_none,han_fingerless,fpa_alpha,boo_conceptb", Faction::Allies, Section::Soldiers, "Alpha", "Woman"),
    codol("tf:gen_f,hea_fuller,heg_usmc,eye_ski,fja_bdurolled,ves_ceramdisk,bar_ceramdiskassault,han_tactical,fpa_pants,boo_standard", Faction::Allies, Section::Soldiers, "Task Force Rifleman", "Woman"),
    codol("tf:gen_f,hea_jo,heg_jo,eye_none,fja_bdurolled,ves_kevlar,bar_kevlarsmg,han_fingerless,fpa_pants,boo_support", Faction::Allies, Section::Soldiers, "Scout", "Woman"),
    codol("tf:gen_f,hea_chow,heg_chow,eye_aviators,fja_codotshirt,ves_none,bar_none,han_hands,fpa_soccomjeans,boo_martens", Faction::Allies, Section::Soldiers, "Off Duty", "Woman"),
    codol("sc:hea_standard,heg_tactical,eye_none,fja_standard,ves_base,bar_baseassault,han_tactical,fpa_standard,boo_standard", Faction::Axis, Section::Soldiers, "Shadow Trooper", "Man"),
    codol("sc:hea_socomc,heg_swat,eye_none,fja_acu,ves_acu,bar_acuassault,han_acu,fpa_acu,boo_standard", Faction::Axis, Section::Soldiers, "Heavy", "Default"),
    codol("sc:hea_jung,heg_mich,eye_none,fja_lwscar,ves_lwscar,bar_lwscarsmg,han_lwscar,fpa_lwscar,boo_standard", Faction::Axis, Section::Soldiers, "Light Assault", "Default"),
    codol("sc:hea_mawhinney,heg_none,eye_none,fja_sniperscar,ves_sniperscar,bar_sniperscghillie,han_fingerless,fpa_sniperscar,boo_regular", Faction::Axis, Section::Soldiers, "Shadow Sniper", "Default"),
    codol("sc:hea_standard,heg_merc,eye_merc,fja_alphascar,ves_iotv,bar_iotvassault,han_fingerless,fpa_soccomarmy,boo_desert", Faction::Axis, Section::Soldiers, "Mercenary", "Man"),
    codol("sc:hea_concept,heg_concept,eye_concept,fja_techno,ves_none,bar_none,han_typea,fpa_technoa,boo_concepta", Faction::Axis, Section::Soldiers, "Cyber", "Default"),
    codol("sc:hea_runfa,heg_beret,eye_none,fja_buduifu,ves_hmpe,bar_hmpeassault,han_tactical,fpa_buduifu,boo_standard", Faction::Axis, Section::Soldiers, "Camouflage Uniform", "Default"),
    codol("sc:hea_tutt,heg_none,eye_sunglasses,fja_price,ves_none,bar_none,han_fingerless,fpa_blkjeans,boo_regular", Faction::Axis, Section::Soldiers, "Enforcer", "Man"),
    codol("sc:hea_hjelmaa,heg_hjelmaa,eye_none,fja_ustshirt,ves_iotv,bar_iotvshotgun,han_fingerless,fpa_blkjeans,boo_regular", Faction::Axis, Section::Soldiers, "Brawler", "Man"),
    codol("sc:gen_f,hea_standard,heg_tactical,eye_none,fja_standard,ves_base,bar_baseassault,han_tactical,fpa_standard,boo_standard", Faction::Axis, Section::Soldiers, "Shadow Trooper", "Woman"),
    codol("sc:gen_f,hea_standard,heg_merc,eye_merc,fja_alphascar,ves_iotv,bar_iotvassault,han_fingerless,fpa_soccomarmy,boo_regular", Faction::Axis, Section::Soldiers, "Mercenary", "Woman"),
    codol("sc:gen_f,hea_shipley,heg_beret,eye_none,fja_standard,ves_hmpe,bar_hmpesmg,han_tactical,fpa_standard,boo_standard", Faction::Axis, Section::Soldiers, "Officer", "Woman"),
    codol("sc:gen_f,hea_hollas,heg_hollas,eye_sunglasses,fja_price,ves_none,bar_none,han_fingerless,fpa_blkjeans,boo_regular", Faction::Axis, Section::Soldiers, "Enforcer", "Woman"),
    codol("sc:gen_f,hea_yan,heg_yan,eye_none,fja_ustshirt,ves_none,bar_none,han_fingerless,fpa_technob,boo_concepta", Faction::Axis, Section::Soldiers, "Brawler", "Woman"),
    nx1("mp_nx_us_hulc_body", "mp_nx_us_hulc_head_a", "mp_nx_fallout", Faction::Allies, Section::Soldiers, "US Exosuit", "Assault"),
    nx1("mp_nx_us_marathon_body", "mp_nx_us_marathon_head_a", "mp_nx_fallout", Faction::Allies, Section::Soldiers, "US Exosuit", "SMG"),
    nx1("mp_nx_us_trophy_body", "mp_nx_us_trophy_head_a", "mp_nx_fallout", Faction::Allies, Section::Soldiers, "US Exosuit", "LMG"),
    nx1("mp_nx_us_ninja_body", "mp_nx_us_ninja_head_a", "mp_nx_fallout", Faction::Allies, Section::Soldiers, "US Exosuit", "Sniper"),
    nx1("mp_nx_us_hardline_body", "mp_nx_us_hardline_head_a", "mp_nx_fallout", Faction::Allies, Section::Soldiers, "US Exosuit", "Shotgun"),
    nx1("mp_nx_ec_hulc_body", "mp_nx_ec_hulc_head_a", "mp_nx_fallout", Faction::Axis, Section::Soldiers, "Eastern Coalition Exosuit", "Assault"),
    nx1("mp_nx_ec_marathon_body", "mp_nx_ec_marathon_head_a", "mp_nx_fallout", Faction::Axis, Section::Soldiers, "Eastern Coalition Exosuit", "SMG"),
    nx1("mp_nx_ec_trophy_body", "mp_nx_ec_trophy_head_a", "mp_nx_fallout", Faction::Axis, Section::Soldiers, "Eastern Coalition Exosuit", "LMG"),
    nx1("mp_nx_ec_ninja_body", "mp_nx_ec_ninja_head_a", "mp_nx_fallout", Faction::Axis, Section::Soldiers, "Eastern Coalition Exosuit", "Sniper"),
    nx1("mp_nx_ec_hardline_body", "mp_nx_ec_hardline_head_a", "mp_nx_fallout", Faction::Axis, Section::Soldiers, "Eastern Coalition Exosuit", "Shotgun"),
    nx1("body_complete_mp_pmc_ai_temp", "head_complete_mp_pmc_ai_temp", "mp_nx_fallout", Faction::Allies, Section::Soldiers, "Ares Juggernaut", "US"),
    nx1("body_complete_mp_pmc_ai_alt_temp", "head_complete_mp_pmc_ai_alt_temp", "mp_nx_fallout", Faction::Axis, Section::Soldiers, "Ares Juggernaut", "Eastern Coalition"),
    nx1("mp_nx_us_space_assault_body", "mp_nx_us_space_assault_head", "mp_nx_lockdown", Faction::Allies, Section::Soldiers, "US Space Force", "MP"),
    nx1("mp_nx_china_space_assault_body", "mp_nx_china_space_assault_head", "mp_nx_lockdown", Faction::Axis, Section::Soldiers, "Chinese Space Force", "MP"),
    nx1("nx_us_space_assault_body", "nx_us_space_assault_head", "nx_lava", Faction::Allies, Section::Soldiers, "US Space Force", "Campaign"),
    nx1("nx_china_space_assault_body", "nx_china_space_assault_head_a", "nx_lava", Faction::Axis, Section::Soldiers, "Chinese Space Force", "Campaign"),
    nx1("nx_mexican_army_digital_body_assault_a", "nx_mexican_army_head_a", "nx_border", Faction::Axis, Section::Soldiers, "Mexican Army", "Assault"),
    nx1("nx_mexican_army_digital_body_smg_a", "nx_mexican_army_head_b", "nx_border", Faction::Axis, Section::Soldiers, "Mexican Army", "SMG"),
    nx1("nx_mexican_army_digital_body_lmg_a", "nx_mexican_army_head_c", "nx_border", Faction::Axis, Section::Soldiers, "Mexican Army", "LMG"),
    nx1("nx_mexican_army_digital_body_shotgun_a", "nx_mexican_army_head_d", "nx_border", Faction::Axis, Section::Soldiers, "Mexican Army", "Shotgun"),
    nx1("nx_mexican_army_digital_body_assault_b", "nx_mexican_army_head_b", "nx_border", Faction::Axis, Section::Soldiers, "Mexican Army", "Assault B"),
    nx1("nx_jk_swat_body_a", "exfil_swat_head_a", "nx_exfil", Faction::Axis, Section::Soldiers, "Jakarta SWAT", "Default"),
    nx1("nx_us_swat_body_a", "nx_us_swat_head_a", "nx_hithard", Faction::Allies, Section::Soldiers, "US SWAT", "Default"),
    nx1("nx_us_specops_body_assault_a", "nx_us_specops_head_a", "nx_rocket", Faction::Allies, Section::Soldiers, "US Special Forces", "Default"),
    nx1("nx_us_army_body_assault_a", "nx_head_us_army_a", "nx_rocket", Faction::Allies, Section::Soldiers, "US Army 2030s", "Default"),
    nx1("nx_china_specops_body_assault_a", "nx_china_specops_head_a", "nx_rocket", Faction::Axis, Section::Soldiers, "Chinese Special Forces", "Default"),
    nx1("china_army_body_assault_a", "nx_china_head_a", "nx_rocket", Faction::Axis, Section::Soldiers, "Chinese Army", "Default"),
    nx1("nx_us_secretservice_body_a", "nx_us_secretservice_head_a", "nx_hithard", Faction::Allies, Section::Soldiers, "Secret Service (NX1)", "A"),
    nx1("nx_us_secretservice_body_b", "nx_us_secretservice_head_b", "nx_hithard", Faction::Allies, Section::Soldiers, "Secret Service (NX1)", "B"),
    nx1("nx_us_secretservice_body_c", "nx_us_secretservice_head_c", "nx_hithard", Faction::Allies, Section::Soldiers, "Secret Service (NX1)", "C"),
    nx1("nx_hero_baker_body_spec", "nx_hero_baker_head", "nx_skyscraper", Faction::Allies, Section::Characters, "Baker", "Special Forces"),
    nx1("nx_hero_baker_body_delta", "nx_hero_baker_head_delta", "nx_border", Faction::Allies, Section::Characters, "Baker", "Delta"),
    nx1("nx_hero_gypsy_body_spec", "nx_hero_gypsy_head", "nx_exfil", Faction::Allies, Section::Characters, "Gypsy", "Default"),
    nx1("nx_russian_leader_body", "nx_russian_leader_head", "nx_hospital", Faction::Axis, Section::Characters, "Russian Leader", "Default"),
    nx1("nx_ec_lab_body_a", "nx_ec_lab_head_a", "nx_hospital", Faction::Both, Section::Civilians, "Lab Worker", "Coat"),
    nx1("nx_ec_lab_body_hazmat_a", "nx_ec_lab_head_mask_a", "nx_skyscraper", Faction::Both, Section::Civilians, "Lab Worker", "Hazmat"),
    nx1("nx_hospital_doctor_body", "nx_hospital_doctor_head", "nx_hospital", Faction::Both, Section::Civilians, "Doctor", "Default"),
    nx1("nx_civ_astronaut_body_complete_a", "", "nx_lunar", Faction::Both, Section::Civilians, "Astronaut", "A"),
    nx1("nx_civ_astronaut_body_complete_b", "", "nx_lunar", Faction::Both, Section::Civilians, "Astronaut", "B"),
    nx1("nx_civ_astronaut_body_complete_c", "", "nx_lunar", Faction::Both, Section::Civilians, "Astronaut", "C"),
    nx1("nx_civ_astronaut_body_complete_d", "", "nx_lunar", Faction::Both, Section::Civilians, "Astronaut", "D"),
    nx1("nx_civ_astronaut_body_complete_e", "", "nx_lunar", Faction::Both, Section::Civilians, "Astronaut", "E"),
];
