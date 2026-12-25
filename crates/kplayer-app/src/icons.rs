//! Ícones em grade 24×24. Traçados do Lucide (licença ISC) e símbolo do KPlayer.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Icon {
    Pin, Minimize, Maximize, Restore, Close, Volume, VolumeLow, VolumeOff, Previous, Next, Back, Forward, Play, Pause,
    Subtitles, Audio, Settings, Pip, Fullscreen, ExitFullscreen, More, Check, ChevronRight, ChevronLeft, Minus, Plus,
    Trash, Scissors, Mark,
}
impl Icon {
    pub fn filled(self) -> bool {
        matches!(self, Icon::Play | Icon::Pause | Icon::Mark)
    }
    pub fn path(self) -> &'static str {
        match self {
            Icon::Pin => "M12 17v5M9 10.76a2 2 0 0 1-1.11 1.79l-1.78.9A2 2 0 0 0 5 15.24V16a1 1 0 0 0 1 1h12a1 1 0 0 0 1-1v-.76a2 2 0 0 0-1.11-1.79l-1.78-.9A2 2 0 0 1 15 10.76V7a1 1 0 0 1 1-1 2 2 0 0 0 0-4H8a2 2 0 0 0 0 4 1 1 0 0 1 1 1z",
            Icon::Minimize | Icon::Minus => "M5 12h14",
            Icon::Maximize => "M7 5h10a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V7a2 2 0 0 1 2-2z",
            Icon::Restore => "M6 9h7a2 2 0 0 1 2 2v7a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2v-7a2 2 0 0 1 2-2zM9 5h9a2 2 0 0 1 2 2v9",
            Icon::Close => "M18 6L6 18M6 6l12 12",
            Icon::Volume => "M11 4.702a.705.705 0 0 0-1.203-.498L6.413 7.587A1.4 1.4 0 0 1 5.416 8H3a1 1 0 0 0-1 1v6a1 1 0 0 0 1 1h2.416a1.4 1.4 0 0 1 .997.413l3.383 3.384A.705.705 0 0 0 11 19.298zM16 9a5 5 0 0 1 0 6M19.364 18.364a9 9 0 0 0 0-12.728",
            Icon::VolumeLow => "M11 4.702a.705.705 0 0 0-1.203-.498L6.413 7.587A1.4 1.4 0 0 1 5.416 8H3a1 1 0 0 0-1 1v6a1 1 0 0 0 1 1h2.416a1.4 1.4 0 0 1 .997.413l3.383 3.384A.705.705 0 0 0 11 19.298zM16 9a5 5 0 0 1 0 6",
            Icon::VolumeOff => "M11 4.702a.705.705 0 0 0-1.203-.498L6.413 7.587A1.4 1.4 0 0 1 5.416 8H3a1 1 0 0 0-1 1v6a1 1 0 0 0 1 1h2.416a1.4 1.4 0 0 1 .997.413l3.383 3.384A.705.705 0 0 0 11 19.298zM22 9l-6 6M16 9l6 6",
            Icon::Previous => "M17.971 4.285A2 2 0 0 1 21 6v12a2 2 0 0 1-3.029 1.715l-9.997-5.998a2 2 0 0 1-.003-3.432zM3 20V4",
            Icon::Next => "M21 4v16M6.029 4.285A2 2 0 0 0 3 6v12a2 2 0 0 0 3.029 1.715l9.997-5.998a2 2 0 0 0 .003-3.432z",
            Icon::Back => "M3 12a9 9 0 1 0 9-9 9.75 9.75 0 0 0-6.74 2.74L3 8M3 3v5h5",
            Icon::Forward => "M21 12a9 9 0 1 1-9-9c2.52 0 4.93 1 6.74 2.74L21 8M21 3v5h-5",
            Icon::Play => "M5 5a2 2 0 0 1 3.008-1.728l11.997 6.998a2 2 0 0 1 .003 3.458l-12 7A2 2 0 0 1 5 19z",
            Icon::Pause => "M15 3h3a1 1 0 0 1 1 1v16a1 1 0 0 1-1 1h-3a1 1 0 0 1-1-1V4a1 1 0 0 1 1-1zM6 3h3a1 1 0 0 1 1 1v16a1 1 0 0 1-1 1H6a1 1 0 0 1-1-1V4a1 1 0 0 1 1-1z",
            Icon::Subtitles => "M5 5h14a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V7a2 2 0 0 1 2-2zM7 15h4M15 15h2M7 11h2M13 11h4",
            Icon::Audio => "M2 10v3M6 6v11M10 3v18M14 8v7M18 5v13M22 10v3",
            Icon::Settings => "M10 5H3M12 19H3M14 3v4M16 17v4M21 12h-9M21 19h-5M21 5h-7M8 10v4M8 12H3",
            Icon::Pip => "M21 9V6a2 2 0 0 0-2-2H4a2 2 0 0 0-2 2v10c0 1.1.9 2 2 2h4M14 13h6a2 2 0 0 1 2 2v3a2 2 0 0 1-2 2h-6a2 2 0 0 1-2-2v-3a2 2 0 0 1 2-2z",
            Icon::Fullscreen => "M8 3H5a2 2 0 0 0-2 2v3M21 8V5a2 2 0 0 0-2-2h-3M3 16v3a2 2 0 0 0 2 2h3M16 21h3a2 2 0 0 0 2-2v-3",
            Icon::ExitFullscreen => "M8 3v3a2 2 0 0 1-2 2H3M21 8h-3a2 2 0 0 1-2-2V3M3 16h3a2 2 0 0 1 2 2v3M16 21v-3a2 2 0 0 1 2-2h3",
            Icon::More => "M12 12h.01M19 12h.01M5 12h.01",
            Icon::Check => "M20 6L9 17l-5-5",
            Icon::ChevronRight => "M9 18l6-6-6-6",
            Icon::ChevronLeft => "M15 18l-6-6 6-6",
            Icon::Plus => "M5 12h14M12 5v14",
            Icon::Trash => "M3 6h18M19 6v14a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V6M8 6V4a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v2",
            Icon::Scissors => "M6 3a3 3 0 1 0 0 6 3 3 0 0 0 0-6zM6 15a3 3 0 1 0 0 6 3 3 0 0 0 0-6zM8.12 8.12L12 12M20 4L8.12 15.88M14.8 14.8L20 20",
            // Símbolo de assets/KPlayer.svg, normalizado por scripts/make-icon.py.
            Icon::Mark => "M0.986 20.463L0.986 4.410C0.986 0.945 4.626 -1.116 7.652 0.638L20.810 8.182C23.749 9.892 23.749 13.884 20.810 15.594L7.345 23.401C4.977 24.761 2.126 23.708 1.249 21.252L4.494 19.366C4.758 20.097 5.225 20.258 5.898 19.849L18.968 12.305C19.553 11.954 19.553 11.618 18.968 11.296L5.942 3.840C5.196 3.401 4.494 3.840 4.494 4.761L4.494 18.445Z",
        }
    }
}
