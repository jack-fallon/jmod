//! CoD Online 1.1.1.13 asset types: MW2's (IW4's) list, in MW2's order, with
//! three types added at the end.

macro_rules! asset_types {
    ($($variant:ident = $id:literal, $name:literal;)*) => {
        #[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
        #[repr(u32)]
        pub enum AssetType {
            $($variant = $id,)*
        }

        impl AssetType {
            pub const ALL: &[AssetType] = &[$(AssetType::$variant,)*];

            pub const fn from_u32(v: u32) -> Option<Self> {
                match v {
                    $($id => Some(Self::$variant),)*
                    _ => None,
                }
            }

            /// The game's own name for the type.
            pub const fn name(self) -> &'static str {
                match self {
                    $(Self::$variant => $name,)*
                }
            }
        }
    };
}

asset_types! {
    PhysPreset = 0, "physpreset";
    PhysCollMap = 1, "phys_collmap";
    XAnimParts = 2, "xanim";
    XModelSurfs = 3, "xmodelsurfs";
    XModel = 4, "xmodel";
    Material = 5, "material";
    PixelShader = 6, "pixelshader";
    VertexShader = 7, "vertexshader";
    VertexDecl = 8, "vertexdecl";
    TechniqueSet = 9, "techset";
    Image = 10, "image";
    Sound = 11, "sound";
    SoundCurve = 12, "sndcurve";
    LoadedSound = 13, "loaded_sound";
    ClipMapSp = 14, "col_map_sp";
    ClipMapMp = 15, "col_map_mp";
    ComWorld = 16, "com_map";
    GameWorldSp = 17, "game_map_sp";
    GameWorldMp = 18, "game_map_mp";
    MapEnts = 19, "map_ents";
    FxWorld = 20, "fx_map";
    GfxWorld = 21, "gfx_map";
    LightDef = 22, "lightdef";
    UiMap = 23, "ui_map";
    Font = 24, "font";
    MenuList = 25, "menufile";
    Menu = 26, "menu";
    Localize = 27, "localize";
    Weapon = 28, "weapon";
    SndDriverGlobals = 29, "snddriverglobals";
    Fx = 30, "fx";
    ImpactFx = 31, "impactfx";
    AiType = 32, "aitype";
    MpType = 33, "mptype";
    Character = 34, "character";
    XModelAlias = 35, "xmodelalias";
    RawFile = 36, "rawfile";
    StringTable = 37, "stringtable";
    Leaderboard = 38, "leaderboarddef";
    StructuredDataDef = 39, "structureddatadef";
    Tracer = 40, "tracer";
    Vehicle = 41, "vehicle";
    AddonMapEnts = 42, "addon_map_ents";
    WeaponAttachment = 43, "weaponattach";
    NetConstStrings = 44, "netconststrings";
    MarketplaceData = 45, "marketplacedata";
}

impl AssetType {
    /// Where the name pointer sits in the asset's header, for the types
    /// checked so far against real zones.
    pub(crate) const fn name_offset(self) -> Option<usize> {
        // Every IW4 header listed in `header_len` starts with `const char* name`.
        match self.header_len() {
            Some(_) => Some(0),
            None => None,
        }
    }

    /// The fixed header size in bytes on 32-bit PC, where it is known to
    /// match MW2's; the name string follows it inline.
    pub(crate) const fn header_len(self) -> Option<usize> {
        Some(match self {
            Self::RawFile => 16,
            Self::StringTable => 16,
            Self::Localize => 8,
            Self::MapEnts => 12,
            _ => return None,
        })
    }
}
