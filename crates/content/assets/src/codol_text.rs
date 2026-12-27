//! CoD Online's Chinese texts for matches.
//!
//! CoD Online kept most of MW2's string names, so in Chinese its own strings
//! answer for them ([`chinese_strings`]). Text jmod writes itself is
//! translated where it is drawn ([`shown`]).

use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};

/// The string zones, the ones that win first.
const ZONES: [&str; 6] = [
    "patch_localized_common_gametype_mp",
    "patch_localized_common_mp",
    "patch_localized_code_post_gfx_mp",
    "localized_common_gametype_mp",
    "localized_common_mp",
    "localized_code_post_gfx_mp",
];

/// Strings CoD Online words differently from what jmod fills in, or lacks.
const OWN_STRINGS: &[(&str, &str)] = &[
    ("MP_DESTROY_TI", "按^3&&1^7摧毁战术标识棒"),
    ("KILLSTREAKS_HELICOPTER_FLARES", "重型直升机"),
    ("KILLSTREAKS_HELICOPTER_FLARES_DESC", "带有干扰弹的直升机"),
    ("MENU_VOTE_TO_SKIP_CAPS", "投票跳过"),
    ("CODOL_TASK_FORCE", "141特遣队"),
    ("CODOL_SHADOW_COMPANY", "暗影军团"),
    // The scoreboard's columns are narrow.
    ("CGAME_SB_SCORE", "分数"),
    ("CGAME_SB_KILLS", "杀敌"),
    ("CGAME_SB_ASSISTS", "助攻"),
    ("CGAME_SB_DEATHS", "阵亡"),
    ("CGAME_SB_PING", "延迟"),
];

/// jmod's own texts on the HUD. `&&1` stands for a key or a name.
const OWN_TEXTS: &[(&str, &str)] = &[
    ("TEAM DEATHMATCH", "团队竞技"),
    ("FREE FOR ALL", "个人竞技"),
    ("DOMINATION", "抢点模式"),
    ("DEMOLITION", "高级爆破模式"),
    ("HEADQUARTERS", "总部争夺模式"),
    ("SABOTAGE", "炸弹争夺模式"),
    ("SEARCH AND DESTROY", "经典爆破模式"),
    ("CAPTURE THE FLAG", "夺旗模式"),
    ("SANDBOX", "沙盒模式"),
    ("Gun Game", "军备竞赛"),
    ("Loading", "正在载入"),
    ("Map assets", "地图资源"),
    ("Common assets", "通用资源"),
    ("Localization", "文字"),
    ("Images", "图像"),
    ("Loadscreen", "载入画面"),
    ("Match install", "对战准备"),
    ("World images", "地图图像"),
    ("Programs", "程序"),
    ("Program merge", "程序合并"),
    ("Shaders", "着色器"),
    ("GPU textures", "显卡贴图"),
    ("Pipelines", "渲染管线"),
    ("Render frames", "渲染画面"),
    ("First person", "第一人称"),
    ("Audio", "声音"),
    ("Navigation", "导航"),
    ("Admission", "加入对战"),
    ("Blind Eye", "无形之眼"),
    ("Flak Jacket", "防爆服"),
    ("Ghost", "幽灵"),
    ("Hardline", "强硬路线"),
    ("Lightweight", "轻装上阵"),
    ("Medic", "医疗兵"),
    ("Cold-Blooded", "冷血"),
    ("Fast Hands", "快手"),
    ("Hard Wired", "硬接线"),
    ("Recon", "侦察"),
    ("Toughness", "坚韧"),
    ("Scavenger", "食腐鸟"),
    ("Awareness", "警觉"),
    ("Dead Silence", "无声无息"),
    ("Dexterity", "灵巧"),
    ("Engineer", "工程师"),
    ("Marathon", "马拉松"),
    ("Tactical Mask", "战术面具"),
    ("Tactical Roll", "战术翻滚"),
    ("Primary Gunfighter", "主武器专家"),
    ("Secondary Gunfighter", "副武器专家"),
    ("Overkill", "双主武器"),
    ("Perk 1 Greed", "技能一贪婪"),
    ("Perk 2 Greed", "技能二贪婪"),
    ("Perk 3 Greed", "技能三贪婪"),
    ("Danger Close", "死神来了"),
    ("Tactician", "战术家"),
    ("Semtex", "粘性手雷"),
    ("Frag", "破片手雷"),
    ("M67 Grenade", "M67手雷"),
    ("Throwing Knife", "飞刀"),
    ("Claymore", "阔剑地雷"),
    ("C4", "C4炸药"),
    ("Tactical Insertion", "战术标识棒"),
    ("Flashbang", "闪光弹"),
    ("Flash Grenade", "闪光弹"),
    ("Stun Grenade", "震撼弹"),
    ("Smoke Grenade", "烟雾弹"),
    ("Combat Axe", "战斗斧"),
    ("Bouncing Betty", "跳雷"),
    ("Nova Gas", "毒气弹"),
    ("EMP Grenade", "电磁脉冲手雷"),
    ("Scrambler", "干扰器"),
    ("PRIMARY", "主武器"),
    ("SECONDARY", "副武器"),
    ("LETHAL", "致命武器"),
    ("TACTICAL", "战术装备"),
    ("PERK 1", "技能一"),
    ("PERK 2", "技能二"),
    ("PERK 3", "技能三"),
    ("WILDCARD", "万能牌"),
    ("SECOND PRIMARY", "第二主武器"),
    ("PRIMARY CAMO", "主武器迷彩"),
    ("SECONDARY CAMO", "副武器迷彩"),
    ("EDIT CAMO", "更换迷彩"),
    ("Olive", "橄榄绿"),
    ("Woodland", "丛林"),
    ("Brush", "灌木"),
    ("Digital Green", "绿色数码"),
    ("Digital Desert", "沙漠数码"),
    ("Tiger Stripe", "虎纹"),
    ("Multicam", "多地形"),
    ("Arctic", "极地"),
    ("Maritime", "海洋"),
    ("Hex", "六边形"),
    ("Dragon", "龙纹"),
    ("Spiderweb", "蛛网"),
    ("Bark", "树皮"),
    ("Snakeskin", "蛇皮"),
    ("Cracked Earth", "龟裂"),
    ("Paisley", "佩斯利"),
    ("Mirror", "镜面"),
    ("Nebula", "星云"),
    ("Lava", "熔岩"),
    ("Blossom", "樱花"),
    ("Gift Wrap", "礼物"),
    ("Gold", "黄金"),
    ("Red Dot", "红点瞄准镜"),
    ("Holographic", "全息瞄准镜"),
    ("ACOG", "ACOG瞄准镜"),
    ("Scope", "狙击镜"),
    ("Heartbeat", "心跳感应器"),
    ("Heartbeat Sensor", "心跳感应器"),
    ("Laser", "激光"),
    ("Rail", "导轨"),
    ("Rail Laser", "导轨激光"),
    ("Rail Flashlight", "导轨手电"),
    ("Grenade Launcher", "榴弹发射器"),
    ("Shotgun", "霰弹枪"),
    ("Foregrip", "前握把"),
    ("Bipod", "两脚架"),
    ("Muzzle", "枪口"),
    ("Magazine", "弹匣"),
    ("Stock", "枪托"),
    ("Iron Sights", "机械瞄具"),
    ("Glow Sights", "夜光瞄具"),
    ("Grip", "后握把"),
    ("Tactical", "战术"),
    ("Akimbo", "双枪流"),
    ("Suppressor", "消音器"),
    ("Flash Hider", "消焰器"),
    ("Compensator", "补偿器"),
    ("Bayonet", "刺刀"),
    ("Extended Mags", "加长弹匣"),
    ("Dual Mags", "双弹匣"),
    ("Drum Magazine", "弹鼓"),
    ("FMJ", "全金属被甲弹"),
    ("Hollow Point", "空尖弹"),
    ("Edit Classes", "编辑职业"),
    ("ASSAULT", "突击"),
    ("assault", "突击"),
    ("specops", "特战"),
    ("demolitions", "爆破"),
    ("sniper", "狙击"),
    ("famas_burst", "点射"),
    ("Winning", "领先"),
    ("Losing", "落后"),
    ("Tied", "平局"),
    ("SCORE", "得分"),
    ("Full Auto", "全自动"),
    ("Semi-Auto", "半自动"),
    ("Burst", "点射"),
    ("Double", "双发"),
    ("Final Kill", "最后一杀"),
    ("You Killed Yourself", "自杀"),
    ("Killed By", "击杀你的人"),
    ("You Killed", "你击杀了"),
    ("Press ^3&&1^7 to reload", "按^3&&1^7装弹"),
    ("Reload", "装弹"),
    ("Low ammo", "弹药不足"),
    ("No ammo", "弹药用尽"),
    ("Ammo", "弹药"),
    ("UAV Recon", "无人侦察机"),
    ("UAV", "无人侦察机"),
    ("Care Package", "空投补给箱"),
    ("Pave Low", "重型直升机"),
    ("Predator Missile", "空地导弹"),
    ("Counter-UAV", "反侦察机"),
    ("Sentry Gun", "哨戒机枪"),
    ("Precision Airstrike", "精确空袭"),
    ("Harrier Strike", "悬停战机"),
    ("Attack Helicopter", "攻击直升机"),
    ("Emergency Airdrop", "紧急空投"),
    ("Stealth Bomber", "隐形轰炸机"),
    ("Chopper Gunner", "直升机射手"),
    ("AC-130", "空中炮艇"),
    ("EMP", "电磁脉冲弹"),
    ("M.O.A.B.", "炸弹之母"),
    ("Mortar Team", "迫击炮小队"),
    ("Advanced Mortar Team", "高级迫击炮小队"),
    ("Orbital VSAT", "轨道侦察卫星"),
    ("Bomb Defused", "炸弹已拆除"),
    ("GAME OVER", "游戏结束"),
    ("You survived to round &&1", "你坚持到了第&&1回合"),
    ("You are down", "你已倒地"),
    ("Being revived", "正在被救起"),
    ("[Cost: &&1]", "[花费：&&1]"),
    ("Hold ^3&&1^7 to Open Door", "按住^3&&1^7打开大门"),
    ("Hold ^3&&1^7 to Clear Debris", "按住^3&&1^7清除障碍物"),
    ("Hold ^3&&1^7 for &&2 Ammo", "按住^3&&1^7购买&&2弹药"),
    ("Hold ^3&&1^7 for a Random Weapon", "按住^3&&1^7获取随机武器"),
    ("Hold ^3&&1^7 to Take &&2", "按住^3&&1^7拿取&&2"),
    ("Hold ^3&&1^7 to Pack-a-Punch Your Weapon", "按住^3&&1^7强化你的武器"),
    ("Hold ^3&&1^7 to Turn On the Power", "按住^3&&1^7打开电源"),
    ("You must turn on the power first", "必须先打开电源"),
    ("Hold ^3&&1^7 to Rebuild Barrier", "按住^3&&1^7修复窗口"),
    ("Hold ^3&&1^7 to Revive", "按住^3&&1^7救起队友"),
    ("Juggernog", "强壮可乐"),
    ("Speed Cola", "快手可乐"),
    ("Quick Revive", "快速救援"),
    ("Double Tap", "双倍射击"),
    ("Insta-Kill", "一击必杀"),
    ("Double Points", "双倍点数"),
    ("Zombies", "僵尸模式"),
    ("Survivors", "幸存者"),
    ("Round &&1", "第&&1回合"),
    ("Defeat", "失败"),
    ("Draw", "平局"),
    ("Victory", "胜利"),
    ("Enemies Eliminated", "敌人全灭"),
    ("Halftime", "中场"),
    ("HALFTIME", "中场"),
    ("Intermission", "中场休息"),
    ("INTERMISSION", "中场休息"),
    ("Round Draw", "本局平局"),
    ("Round Loss", "本局失败"),
    ("Round Win", "本局胜利"),
    ("Score Limit Reached", "达到分数上限"),
    ("Switching Sides", "交换阵营"),
    ("Target Destroyed", "目标已摧毁"),
    ("Time Limit Reached", "时间到"),
    ("&&1 Eliminated", "&&1全灭"),
    (
        "Spectating &&1  [Fire] next  [Aim] previous",
        "正在观看 &&1  [开火] 下一位  [瞄准] 上一位",
    ),
    ("Hold ^3&&1^7 for &&2", "长按^3&&1^7获取&&2"),
    ("Hold ^3&&1^7 to Operate Doors", "长按^3&&1^7开关大门"),
    ("Door Switch is Unavailable", "大门开关暂不可用"),
];

static CHINESE: AtomicBool = AtomicBool::new(false);

/// Whether matches read in Chinese.
pub fn chinese() -> bool {
    CHINESE.load(Ordering::Relaxed)
}

pub fn set_chinese(on: bool) {
    CHINESE.store(on, Ordering::Relaxed);
}

/// CoD Online's strings by upper-case name, once read: the first call starts
/// reading them on a worker. `None` until then, or when they cannot be read.
pub fn chinese_strings() -> Option<&'static HashMap<String, String>> {
    static STARTED: AtomicBool = AtomicBool::new(false);
    static READY: OnceLock<HashMap<String, String>> = OnceLock::new();
    if let Some(ready) = READY.get() {
        return Some(ready);
    }
    if !STARTED.swap(true, Ordering::Relaxed) {
        std::thread::Builder::new()
            .name("codol strings".into())
            .spawn(|| match read_strings() {
                Ok(strings) => {
                    diag::info!(Ui, "codol text: {} Chinese strings", strings.len());
                    let _ = READY.set(strings);
                }
                Err(error) => diag::warn!(Ui, "codol text: {error}"),
            })
            .map_err(|error| diag::warn!(Ui, "codol text: no thread — {error}"))
            .ok();
    }
    None
}

fn read_strings() -> Result<HashMap<String, String>, String> {
    let root = crate::games_root_from_env().map_err(|error| error.to_string())?;
    let mut out: HashMap<String, String> = OWN_STRINGS
        .iter()
        .map(|(name, text)| ((*name).to_owned(), (*text).to_owned()))
        .collect();
    let mut read = 0;
    for zone in ZONES {
        let Ok(found) = asset_transport::find_zone_file(&root, &format!("codol:{zone}")) else {
            continue;
        };
        match crate::load_localize_catalog_codol(&found.path) {
            Ok(catalog) => {
                read += 1;
                for (name, text) in catalog.iter() {
                    // A text with no Chinese is a name or a number: MW2's
                    // own stays.
                    if text.chars().any(is_chinese) {
                        out.entry(name.to_uppercase())
                            .or_insert_with(|| fitted(text));
                    }
                }
            }
            Err(error) => diag::warn!(Ui, "codol text: {zone}: {error}"),
        }
    }
    if read == 0 {
        return Err("no string zone found".into());
    }
    Ok(out)
}

/// CoD Online's text as jmod fills it in: it names the killstreak key its own
/// way.
fn fitted(text: &str) -> String {
    text.replace("[{ACTION_SLOT_HELP}]", "[{+actionslot 4}]")
        .trim()
        .to_owned()
}

fn is_chinese(c: char) -> bool {
    matches!(c, '\u{4e00}'..='\u{9fff}')
}

/// jmod's own `english` text in the language matches read in.
pub fn tr(english: &'static str) -> &'static str {
    if chinese() {
        own(english).unwrap_or(english)
    } else {
        english
    }
}

fn own(english: &str) -> Option<&'static str> {
    OWN_TEXTS
        .iter()
        .find(|(text, _)| *text == english)
        .map(|(_, chinese)| *chinese)
}

/// `text` as a match draws it: jmod's own English in Chinese when matches
/// read in Chinese.
pub fn shown(text: &str) -> Cow<'_, str> {
    if !chinese() {
        return Cow::Borrowed(text);
    }
    if let Some(number) = text.strip_prefix("Custom Class ") {
        return Cow::Owned(format!("自定义职业 {number}"));
    }
    if let Some(chinese) = own(text) {
        return Cow::Borrowed(chinese);
    }
    if let Some(camo) = text.strip_suffix(" camo") {
        return Cow::Owned(format!("{}迷彩", shown(camo)));
    }
    // A gun part's kind, then its model: "Red Dot PST".
    text.char_indices()
        .filter(|(_, c)| *c == ' ')
        .map(|(at, _)| (&text[..at], &text[at..]))
        .filter(|(_, model)| !model.chars().any(char::is_lowercase))
        .find_map(|(kind, model)| Some(Cow::Owned(format!("{}{model}", own(kind)?))))
        .unwrap_or(Cow::Borrowed(text))
}

/// A CoD Online map's title: in Chinese where CoD Online names the map.
pub fn map_name(zone: &str) -> Option<String> {
    let zone = zone.trim_start_matches("codol:");
    chinese()
        .then(|| chinese_map_name(chinese_strings()?, zone))
        .flatten()
        .or_else(|| crate::level_title(&format!("codol:{zone}")))
}

fn chinese_map_name(strings: &HashMap<String, String>, zone: &str) -> Option<String> {
    let name = zone.trim_start_matches("mp_").to_uppercase();
    let short = ["_SH_MK", "_SH", "_CLS", "_LONG"]
        .iter()
        .find_map(|end| name.strip_suffix(end))
        .unwrap_or(&name);
    let joined = short.replace('_', "");
    [name.as_str(), short, joined.as_str()]
        .iter()
        .flat_map(|name| [format!("MPUI_{name}"), format!("PATCH_{name}")])
        .find_map(|key| strings.get(&key))
        // CoD Online's note for a text it never wrote.
        .filter(|text| *text != "内容待补充")
        .cloned()
}

/// Whether `c` needs the Chinese font: past ASCII, and not one of the button
/// pictures.
pub fn is_wide(c: char) -> bool {
    !c.is_ascii() && !matches!(c, '\u{e000}'..='\u{f8ff}')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn own_texts_keep_their_placeholders() {
        for (english, chinese) in OWN_TEXTS {
            for mark in ["&&1", "&&2"] {
                assert_eq!(english.contains(mark), chinese.contains(mark), "{english}");
            }
            assert!(chinese.chars().any(is_chinese), "{english}");
            assert_eq!(
                OWN_TEXTS.iter().filter(|(text, _)| text == english).count(),
                1,
                "{english}"
            );
        }
    }

    #[test]
    fn a_map_is_named_by_its_own_or_its_originals_string() {
        let strings = HashMap::from([
            ("MPUI_CROSSFIRE".to_owned(), "交叉火力".to_owned()),
            ("PATCH_ABANDON".to_owned(), "狂欢".to_owned()),
        ]);
        let name = |zone| chinese_map_name(&strings, zone);
        assert_eq!(name("mp_cross_fire").as_deref(), Some("交叉火力"));
        assert_eq!(name("mp_abandon_sh_mk").as_deref(), Some("狂欢"));
        assert_eq!(name("mp_cha_quad"), None);
    }

    #[test]
    fn the_killstreak_key_is_named_mw2s_way() {
        assert_eq!(
            fitted("按^3[{ACTION_SLOT_HELP}]^7呼叫 "),
            "按^3[{+actionslot 4}]^7呼叫"
        );
    }
}
