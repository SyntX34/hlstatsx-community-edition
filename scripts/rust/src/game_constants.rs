/*
 * Direct port of scripts/HLstats_GameConstants.plib.
 */

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum GameType {
    Unknown = -1,
    Css = 0,
    Hl2mp = 1,
    Tf = 2,
    Dods = 3,
    Insmod = 4,
    Ff = 5,
    Hidden = 6,
    Zps = 7,
    Aoc = 8,
    Cstrike = 9,
    Tfc = 10,
    Dod = 11,
    Ns = 12,
    L4d = 13,
    Fof = 14,
    Ges = 15,
    Bg2 = 16,
    Sgtls = 17,
    Dystopia = 18,
    Nts = 19,
    Pvkii = 20,
    Csp = 21,
    Valve = 22,
    NuclearDawn = 23,
    Ddd = 24,
    Csgo = 25,
    Cs2 = 26,
}

impl GameType {
    pub fn from_gamecode(code: &str) -> Self {
        match code {
            "css" => Self::Css,
            "hl2mp" => Self::Hl2mp,
            "tf" => Self::Tf,
            "dods" => Self::Dods,
            "insmod" => Self::Insmod,
            "ff" => Self::Ff,
            "hidden" => Self::Hidden,
            "zps" => Self::Zps,
            "aoc" => Self::Aoc,
            "cstrike" => Self::Cstrike,
            "tfc" => Self::Tfc,
            "dod" => Self::Dod,
            "ns" => Self::Ns,
            "l4d" => Self::L4d,
            "fof" => Self::Fof,
            "ges" => Self::Ges,
            "bg2" => Self::Bg2,
            "sgtls" => Self::Sgtls,
            "dystopia" => Self::Dystopia,
            "nts" => Self::Nts,
            "pvkii" => Self::Pvkii,
            "csp" => Self::Csp,
            "valve" => Self::Valve,
            "nucleardawn" => Self::NuclearDawn,
            "dinodday" => Self::Ddd,
            "csgo" => Self::Csgo,
            "cs2" => Self::Cs2,
            _ => Self::Unknown,
        }
    }
}
