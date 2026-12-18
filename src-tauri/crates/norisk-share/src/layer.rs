use str0m::media::{Rid, Simulcast, SimulcastLayer};

const WANTS_PREFIX: &str = "layers:";
pub const ONLY_HIGH: &[u8] = b"sends:h";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Layer {
    High,
    Low,
}

impl Layer {
    pub const ALL: [Layer; 2] = [Layer::High, Layer::Low];
    pub const LOW_CAP: (u32, u32) = (640, 360);
    pub const LOW_FPS: u32 = 15;
    pub const LOW_BITRATE: u32 = 400_000;

    pub fn name(self) -> &'static str {
        match self {
            Self::High => "h",
            Self::Low => "l",
        }
    }

    pub fn index(self) -> usize {
        self as usize
    }

    pub fn rid(self) -> Rid {
        self.name().into()
    }

    pub fn from_rid(rid: Option<Rid>) -> Option<Self> {
        Self::ALL.into_iter().find(|layer| rid == Some(layer.rid()))
    }

    pub fn request(self) -> &'static [u8] {
        match self {
            Self::High => b"high",
            Self::Low => b"low",
        }
    }
}

pub fn simulcast() -> Simulcast {
    let mut simulcast = Simulcast::new();
    for layer in Layer::ALL {
        simulcast.add_send_layer(SimulcastLayer::new(layer.name()));
    }
    simulcast
}

pub fn parse_wants(message: &[u8]) -> Option<[bool; 2]> {
    let names = std::str::from_utf8(message)
        .ok()?
        .strip_prefix(WANTS_PREFIX)?;
    let wanted = |layer: Layer| names.split(',').any(|name| name == layer.name());
    Some(Layer::ALL.map(wanted))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wants_name_the_layers_anyone_watches() {
        assert_eq!(parse_wants(b"layers:h,l"), Some([true, true]));
        assert_eq!(parse_wants(b"layers:l"), Some([false, true]));
        assert_eq!(parse_wants(b"layers:"), Some([false, false]));
        assert_eq!(parse_wants(b"high"), None);
    }

    #[test]
    fn rids_map_back_to_layers() {
        assert_eq!(Layer::from_rid(Some(Layer::Low.rid())), Some(Layer::Low));
        assert_eq!(Layer::from_rid(None), None);
        assert_eq!(Layer::from_rid(Some("x".into())), None);
    }
}
