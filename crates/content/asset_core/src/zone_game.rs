#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ZoneGame {
    #[default]
    Iw4,

    T5,

    Iw5,

    T6,
    Iw3,

    T4,
    Nx1,
    /// CoD Online: MW2-shaped zones with its own layouts, read by the IW4
    /// loader in its CoD Online mode.
    Codol,
}

impl ZoneGame {
    pub fn prefix(self) -> &'static str {
        match self {
            Self::Iw4 => "iw4",
            Self::Iw5 => "iw5",
            Self::T5 => "t5",
            Self::T6 => "t6",
            Self::Iw3 => "iw3",
            Self::T4 => "t4",
            Self::Nx1 => "nx1",
            Self::Codol => "codol",
        }
    }

    pub fn from_prefix(prefix: &str) -> Option<Self> {
        match prefix {
            "iw4" => Some(Self::Iw4),
            "iw5" => Some(Self::Iw5),
            "t5" => Some(Self::T5),
            "t6" => Some(Self::T6),
            "iw3" => Some(Self::Iw3),
            "t4" => Some(Self::T4),
            "nx1" => Some(Self::Nx1),
            "codol" => Some(Self::Codol),
            _ => None,
        }
    }
}
