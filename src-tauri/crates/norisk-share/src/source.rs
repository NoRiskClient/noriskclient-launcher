const GAME_CLASSES: [&str; 2] = ["GLFW30", "LWJGL"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Availability {
    Ready,
    Platform,
    Capture,
    Encoder,
}

impl Availability {
    pub fn key(self) -> &'static str {
        match self {
            Self::Ready => "ready",
            Self::Platform => "platform",
            Self::Capture => "capture",
            Self::Encoder => "encoder",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceId {
    Window { hwnd: isize, pid: u32, class: u32 },
    Screen(isize),
}

impl SourceId {
    pub fn parse(text: &str) -> Option<Self> {
        let mut parts = text.split(':');
        let source = match (parts.next()?, parts.next()?.parse().ok()?) {
            ("window", hwnd) => Self::Window { hwnd, pid: parts.next()?.parse().ok()?, class: parts.next()?.parse().ok()? },
            ("screen", monitor) => Self::Screen(monitor),
            _ => return None,
        };
        parts.next().is_none().then_some(source)
    }

    pub fn is_minecraft(self) -> bool {
        matches!(self, Self::Window { class, .. } if GAME_CLASSES.iter().any(|name| class_hash(name) == class))
    }

    pub fn key(self) -> String {
        match self {
            Self::Window { hwnd, pid, class } => format!("window:{hwnd}:{pid}:{class}"),
            Self::Screen(monitor) => format!("screen:{monitor}"),
        }
    }
}

pub fn class_hash(class: &str) -> u32 {
    class.bytes().fold(0x811c_9dc5, |hash, byte| (hash ^ byte as u32).wrapping_mul(0x0100_0193))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Quality {
    Hd30 = 0,
    FullHd30 = 1,
    FullHd60 = 2,
}

impl Quality {
    const ALL: [Self; 3] = [Self::Hd30, Self::FullHd30, Self::FullHd60];

    pub fn from_index(index: u8) -> Option<Self> {
        Self::ALL.into_iter().find(|q| *q as u8 == index)
    }

    pub fn parse(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|q| q.key() == key)
    }

    pub fn key(self) -> &'static str {
        match self {
            Self::Hd30 => "hd30",
            Self::FullHd30 => "fullHd30",
            Self::FullHd60 => "fullHd60",
        }
    }

    pub fn cap(self) -> (u32, u32) {
        match self {
            Self::Hd30 => (1280, 720),
            Self::FullHd30 | Self::FullHd60 => (1920, 1080),
        }
    }

    pub fn fps(self) -> u32 {
        match self {
            Self::FullHd60 => 60,
            _ => 30,
        }
    }

    pub fn bitrate(self) -> u32 {
        match self {
            Self::Hd30 => 2_500_000,
            Self::FullHd30 => 4_500_000,
            Self::FullHd60 => 7_000_000,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShareSource {
    pub id: SourceId,
    pub title: String,
    pub width: u32,
    pub height: u32,
    pub own: bool,
    pub primary: bool,
}

pub struct Thumbnail {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}
