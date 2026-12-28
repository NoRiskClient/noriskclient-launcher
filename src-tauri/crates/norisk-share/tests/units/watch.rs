use std::time::{Duration, Instant};

use norisk_share::{Decoder, LatestFrame, Watch};

struct NoDecoder;

impl Decoder for NoDecoder {
    fn decode(&mut self, _: &[u8], _: &LatestFrame) -> Result<bool, String> {
        Ok(false)
    }
}

#[test]
fn starting_and_stopping_never_waits_for_the_network() {
    let started = Instant::now();
    let watch = Watch::start("https://10.255.255.1:8211", "room", "token", Box::new(NoDecoder));
    assert!(watch.is_running());
    drop(watch);
    assert!(started.elapsed() < Duration::from_millis(500), "took {:?}", started.elapsed());
}
