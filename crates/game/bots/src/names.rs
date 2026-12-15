//! Bot names: read from `Settings/Profile/bot_names.txt` (one name a
//! line, `#` starts a comment), shuffled, and dealt out without repeats
//! until the list runs out. The file is made with the default names the
//! first time a bot joins; edit it freely, it is read again on each new deal.

use std::path::PathBuf;

/// The names a new install starts with: made-up gamertags and Call of Duty
/// references, no real people.
const PLACEHOLDERS: &[&str] = &[
    "homersimpson002", "Butterwings", "TurtleMan027", "Aqua Hojuz", "NS Baby Fishh", "Wumpsy",
    "nuttabuttalova", "NumbersMason420", "RMenendez619", "DollaInDaWoods", "John Black Ops",
    "RamireZ2009", "XxGH0STxX", "AtlasSpacey54", "Rich Toffen 44", "NikolaiSniperXxX",
    "ActivateFail", "AGenuineHuman", "AggroHamster59", "AGoodOmen", "Albacore6", "AngryRabbit9",
    "Anonymutt", "ArcticAndroid", "BabySeahorse81", "Back2Work61", "BananaPastrami", "BearPuns55",
    "BellyFlop40", "BlindCat47", "BonyHumans", "ButterKid24", "CactusDad80", "CandyPlumber",
    "CaptainKiernan", "Caspian79", "ChickenFarmer17", "CleverPanda91", "CrabInMyShoe",
    "CyborgMelon", "DanglingKeys", "DarlingSnail", "DeepStealth", "DefiantGerbil", "Dinosaur4Hire",
    "DoctorLobby92", "DoubleRainbow96", "DreamDog18", "EarOfCorn1010", "EdgeGoose", "Eggwithnosalt",
    "ElderFly13", "Elftastic", "EndlessMike52", "Erraatic27", "EvilJonesy12", "FacelessPanda56",
    "FancyFingers87", "FeasibleWeasel80", "FishWithLungs27", "FluffySardine", "ForksNSporks",
    "FreeCookies", "FuzzyPickl3s", "GalaxyBrain77", "GhostChicken12", "GimmeCrisps",
    "GlitterMantis", "GnomeOverlord", "GoldenMage12", "GrannyGunner3", "Guacamoldy7", "HamsterTaxi",
    "HangryBuddy", "HappyMelon50", "HashtagToad57", "HeliumHog", "HermitCrab26", "HollowBrick5",
    "HubcapDonuts", "IceFork43", "IckyWombat", "IGotSticks85", "InfinityPigeon66", "InflatedCouch",
    "InverseUnicorn95", "IronBoss86", "IrritatedIris", "JackalViper", "JebidiahSparks",
    "JellyBeats81", "JewelOfWisdom", "JollyGoat46", "JonesyForever35", "JumpyMcJump64",
    "JustBuster73", "KatKat200239", "KeepScrolling95", "KenCrunch", "KeyboardKing32", "KeyFlamingo",
    "KimchiFighter13", "KingKoala82", "KingToucan2", "LadyLuck75", "LambFury", "Landsnail80",
    "Laserfrog44", "LazyLlama7", "LewtGoblin7", "LittlePidgeon", "LovelyLemur", "MagicQuail",
    "ManiacMeerkat49", "MarineDog54", "McCucumber71", "MegaYeet98", "MidnightScar26",
    "MintElephant26", "MoonWizard76", "Nanochunks", "NavyQuail", "NegativeNight7", "NeoHero4",
    "NeonSalmon", "NocturnePatrol", "NomnomCarver", "NoodleSoup83", "OblongWidget", "OddComplex85",
    "OldWaterBottle28", "OleReliable78", "OneMillionAnts24", "OpenShutCase", "OrangeTango33",
    "OxfordCommas", "PapaParadise82", "ParanoidCactus", "PebbleSpider", "PepperTaxi",
    "PirateWizard22", "PizzaUnic0rn", "PotatoCupid", "PurpleRocks99", "Quack4Bread", "QuadAlex13",
    "QuantumFig", "QuartetUltra", "QueenBeet74", "QWERTYb0ss", "RabbitKicks", "RainbowZebra36",
    "Rainmaker67", "RandoDog73", "RavensRevenge13", "Riftmage54", "RocketBoi87", "RustyShine93",
    "SalemSquid", "SaltySandwich81", "SeagullTamer", "ShadowArrow58", "SilentBanana17",
    "SkeletonMonkey14", "SmittenKitten4", "SpaghettiCode77", "TacoHands33", "TacticalFish64",
    "TaterTots6789", "ThermalDragon39", "ThunderKarma33", "TickTickBoom57", "TinyMoose50",
    "TurtleUp12", "UltimatePr0Play", "UltimateSteve26", "UltimateZenith14", "UltraDavid26",
    "UltraMom83", "UndeadBadger", "UnderwaterSpy77", "Untouchable92", "VagrantSaladMan",
    "Valley6789", "Vectron29", "VeggieBurger24", "VerticalSlice", "Vertigo70", "VeryMuchGG",
    "ViciousPie44", "VisionRunner18", "WaffleDoctor", "WalkTheDog80", "WanderAgent",
    "WeekendWarrior81", "WhimsicalChair", "WickedWasp10", "WiggleShark28", "WildfireWizard",
    "WolfPhantom46", "XenoBotanist27", "XsniperzX1", "xX360NoScopeXx28", "xXAnonymousXx30",
    "XxBonemealxX", "XxCoolNamexX63", "XxR3AP3RxX64", "XxRaffiBombxX", "Yarley0001", "YeetLife35",
    "Yeetman57", "YellowSauce80", "YourBestFriend63", "YoureNotYour", "ZeroHamburgesa",
    "ZeroOverDrive", "zzPAPAICHEGOUzz",
];

/// The names file, with the rest of the player's profile.
pub fn names_path() -> PathBuf {
    diag::home::profile().join("bot_names.txt")
}

fn read_names() -> Vec<String> {
    let path = names_path();
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(_) => {
            let text = format!(
                "# Bot names, one a line. Shuffled each match; lines starting with # are skipped.\n# Names longer than 15 characters are cut short.\n{}\n",
                PLACEHOLDERS.join("\n")
            );
            if let Some(dir) = path.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            match std::fs::write(&path, &text) {
                Ok(()) => diag::info!(Sim, "bots: wrote placeholder names to {}", path.display()),
                Err(error) => diag::warn!(Sim, "bots: cannot write {}: {error}", path.display()),
            }
            text
        }
    };
    let mut names: Vec<String> = text
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(|line| line.chars().filter(|c| !c.is_control()).collect::<String>())
        .map(|name| truncate(&name, entity_iw4::CLIENT_STATE_NAME_LEN - 1))
        .filter(|name| !name.is_empty())
        .collect();
    // Drop repeats anywhere in the file (after truncation, so two names
    // cut to the same 15 bytes count as one), keeping the first.
    let mut seen = std::collections::HashSet::new();
    names.retain(|name| seen.insert(name.clone()));
    if names.is_empty() {
        names = PLACEHOLDERS.iter().map(|name| (*name).to_owned()).collect();
    }
    names
}

fn truncate(name: &str, bytes: usize) -> String {
    let mut out = String::new();
    for c in name.chars() {
        if out.len() + c.len_utf8() > bytes {
            break;
        }
        out.push(c);
    }
    out
}

/// A shuffled deck of names, dealt one at a time.
#[derive(Default)]
pub struct NameDeck {
    deck: Vec<String>,
    rng: u64,
}

impl NameDeck {
    /// The next name, reshuffling the file's list when the deck is empty.
    pub fn deal(&mut self) -> String {
        if self.deck.is_empty() {
            if self.rng == 0 {
                self.rng = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0x9e37_79b9_7f4a_7c15, |d| d.as_nanos() as u64)
                    | 1;
            }
            self.deck = read_names();
            for i in (1..self.deck.len()).rev() {
                let j = (self.next() % (i as u64 + 1)) as usize;
                self.deck.swap(i, j);
            }
        }
        let name = self.deck.pop().unwrap_or_else(|| "Bot".to_owned());
        sim::rules::mark_bot_name(entity_iw4::pack_client_state_name(&name));
        name
    }

    fn next(&mut self) -> u64 {
        // xorshift64*
        self.rng ^= self.rng >> 12;
        self.rng ^= self.rng << 25;
        self.rng ^= self.rng >> 27;
        self.rng.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }
}
