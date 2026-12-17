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
    pub fn from_index(index: u8) -> Option<Self> {
        [Self::Hd30, Self::FullHd30, Self::FullHd60].into_iter().find(|q| *q as u8 == index)
    }

    pub(crate) fn cap(self) -> (u32, u32) {
        match self {
            Self::Hd30 => (1280, 720),
            Self::FullHd30 | Self::FullHd60 => (1920, 1080),
        }
    }

    pub(crate) fn fps(self) -> u32 {
        match self {
            Self::FullHd60 => 60,
            _ => 30,
        }
    }

    pub(crate) fn bitrate(self) -> u32 {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn source_ids_round_trip_through_text() {
        for id in [SourceId::Window { hwnd: 0x1234, pid: 7, class: class_hash("GLFW30") }, SourceId::Screen(-5)] {
            assert_eq!(SourceId::parse(&id.key()), Some(id));
        }
        assert_eq!(SourceId::parse("tab:1"), None);
        assert_eq!(SourceId::parse("window:1"), None, "a window id carries its process and class");
        assert_eq!(SourceId::parse("window:1:2:3:4"), None);
        assert_ne!(class_hash("GLFW30"), class_hash("CabinetWClass"));
        assert_eq!(SourceId::parse(""), None);
    }

    #[test]
    fn qualities_cap_size_rate_and_bitrate() {
        assert_eq!(Quality::from_index(2), Some(Quality::FullHd60));
        assert_eq!(Quality::from_index(3), None);
        assert_eq!(Quality::Hd30.cap(), (1280, 720));
        assert_eq!(Quality::FullHd60.fps(), 60);
        assert!(Quality::Hd30.bitrate() < Quality::FullHd30.bitrate());
    }

}
