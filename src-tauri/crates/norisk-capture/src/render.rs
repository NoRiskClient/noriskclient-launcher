
use std::path::PathBuf;

use anyhow::{anyhow, bail, Context, Result};
use ffmpeg_next::ffi as ff;

use norisk_ipc::ticks_at;

use crate::buffer::{Clip, Packet};
use crate::codec::{planar_420, shown_at, Decoder, Frame};
use crate::av::av_error;
use crate::av::TIME_BASE_DEN;
use crate::music::MediaFault;
use crate::pace::Pace;
use crate::writer::{write_mp4_with, TrackInfo};

pub type Ratio = (i64, i64);

#[derive(Debug, Clone)]
pub struct VerticalResult {
    pub path: PathBuf,
    pub width: u32,
    pub height: u32,
    pub duration_seconds: f64,
    pub size_bytes: u64,
}

pub type Crop = (u32, u32, u32, u32);

pub const CENTRE: (f32, f32) = (0.5, 0.5);

pub fn focus_of(request: &norisk_ipc::ExportVerticalRequest) -> (f32, f32) {
    let share = |given: Option<f32>| given.filter(|share| share.is_finite()).map_or(0.5, |share| share.clamp(0.0, 1.0));
    (share(request.focus_x), share(request.focus_y))
}

pub fn centre_crop(width: u32, height: u32, ratio: Ratio) -> Crop {
    crop_at(width, height, ratio, CENTRE)
}

pub fn crop_at(width: u32, height: u32, ratio: Ratio, focus: (f32, f32)) -> Crop {
    let (across, down) = ratio;
    let before = |spare: i64, focus: f32| (spare as f64 * f64::from(focus)) as i64 & !1;
    let (width, height) = (width as i64, height as i64);

    if (height * across / down) & !1 >= width {
        let keep_width = width & !1;
        let keep_height = (keep_width * down / across).min(height) & !1;
        let spare = height - keep_height;
        let top = before(spare, focus.1);
        return (
            0,
            (width - keep_width) as u32,
            top as u32,
            (spare - top) as u32,
        );
    }

    let keep_height = height & !1;
    let keep_width = (keep_height * across / down) & !1;
    let spare = width - keep_width;
    let left = before(spare, focus.0);

    (
        left as u32,
        (spare - left) as u32,
        0,
        (height - keep_height) as u32,
    )
}

pub fn crop_ratio(shape: norisk_ipc::ClipShape, width: u32, height: u32) -> Ratio {
    shape.ratio().unwrap_or((width as i64, height as i64))
}

pub fn to_decode(packets: &[Packet], start: i64, end: i64) -> &[Packet] {
    let first = crate::trim::keyframe_index_at_or_before(packets, start).unwrap_or(0);
    let rest = &packets[first..];
    &rest[..rest.iter().take_while(|p| p.dts <= end).count()]
}

const REFERENCE_HEIGHT: f32 = 1080.0;

pub fn at_frame_height(overlay: &norisk_ipc::ClipOverlay, frame_height: u32) -> norisk_ipc::ClipOverlay {
    use norisk_ipc::OverlayKind;

    let unit = frame_height as f32 / REFERENCE_HEIGHT;
    let scaled = |value: u32| ((value as f32 * unit).round() as u32).max(1);
    let kind = match &overlay.kind {
        OverlayKind::Blur { strength } => OverlayKind::Blur { strength: scaled(*strength) },
        OverlayKind::Arrow { colour, thickness, towards } => OverlayKind::Arrow {
            colour: *colour,
            thickness: scaled(*thickness),
            towards: *towards,
        },
        OverlayKind::Text { content, size, colour, align, vertical, style, emojis } => OverlayKind::Text {
            content: content.clone(),
            size: scaled(*size),
            colour: *colour,
            align: *align,
            vertical: *vertical,
            style: *style,
            emojis: emojis.clone(),
        },
        other => other.clone(),
    };
    norisk_ipc::ClipOverlay { kind, ..overlay.clone() }
}

pub fn place(pts: i64, start: i64, end: i64, last: Option<i64>) -> Option<i64> {
    (pts >= start && pts < end && last.is_none_or(|last| pts > last)).then_some(pts)
}

pub struct Gaps(Vec<(i64, i64)>);

impl Gaps {
    pub fn new(removed: &[norisk_ipc::Span], origin: i64, start: i64, end: i64) -> Self {
        let at = |seconds: f64| ticks_at(origin, seconds, TIME_BASE_DEN as i64);
        let mut spans: Vec<(i64, i64)> = removed
            .iter()
            .filter(|span| span.start_seconds.is_finite() && span.end_seconds.is_finite())
            .map(|span| (at(span.start_seconds).max(start), at(span.end_seconds).min(end)))
            .filter(|(from, to)| to > from)
            .collect();
        spans.sort_unstable();

        let mut merged: Vec<(i64, i64)> = Vec::with_capacity(spans.len());
        for (from, to) in spans {
            match merged.last_mut() {
                Some(last) if from <= last.1 => last.1 = last.1.max(to),
                _ => merged.push((from, to)),
            }
        }
        Gaps(merged)
    }

    pub fn kept(&self, start: i64, end: i64) -> Vec<(i64, i64)> {
        let mut pieces = Vec::with_capacity(self.0.len() + 1);
        let mut at = start;
        for &(from, to) in &self.0 {
            if from > at {
                pieces.push((at, from.min(end)));
            }
            at = at.max(to);
        }
        if end > at {
            pieces.push((at, end));
        }
        pieces
    }

    pub fn squeeze(&self, pts: i64) -> i64 {
        let mut removed = 0i64;
        for &(from, to) in &self.0 {
            if pts < from {
                break;
            }
            if pts < to {
                return from - removed;
            }
            removed += to - from;
        }
        pts - removed
    }

    pub fn shift(&self, pts: i64) -> Option<i64> {
        (!self.0.iter().any(|&(from, to)| (from..to).contains(&pts))).then(|| self.squeeze(pts))
    }

    pub fn close(&self, packets: &[Packet]) -> Vec<Packet> {
        packets
            .iter()
            .filter_map(|packet| {
                let pts = self.shift(packet.pts)?;
                Some(Packet {
                    dts: packet.dts - (packet.pts - pts),
                    pts,
                    ..packet.clone()
                })
            })
            .collect()
    }
}

struct Held {
    frame: Frame,
    pts: i64,
    shown: i64,
    rate: f64,
}

struct Slowed {
    step: i64,
    held: Option<Held>,
    last: Option<i64>,
}

impl Slowed {
    fn new(fps: u32) -> Self {
        Self { step: i64::from(TIME_BASE_DEN) / i64::from(fps.max(1)), held: None, last: None }
    }

    fn fill(&mut self, until: i64, emit: &mut impl FnMut(Frame, i64, i64) -> Result<()>) -> Result<()> {
        let Some(held) = self.held.take() else {
            return Ok(());
        };
        for shown in crate::pace::repeats(held.shown, until, self.step) {
            let pts = held.pts + ((shown - held.shown) as f64 * held.rate) as i64;
            emit(held.frame.share()?, pts, shown)?;
            self.last = Some(shown);
        }
        Ok(())
    }

    fn wanted(&mut self, frame: &Frame, pts: i64, shown: i64, rate: f64) -> Result<bool> {
        if rate > 1.0 && self.last.is_some_and(|last| shown - last < self.step * 3 / 4) {
            return Ok(false);
        }
        self.last = Some(shown);
        if rate < 1.0 {
            self.held = Some(Held { frame: frame.share()?, pts, shown, rate });
        }
        Ok(true)
    }
}

enum Framing {
    Cut(Crop),
    Backdrop(crate::backdrop::Backdrop),
}

impl Framing {
    fn new(
        request: &norisk_ipc::ExportVerticalRequest,
        width: u32,
        height: u32,
        ratio: Ratio,
    ) -> Result<Self> {
        if request.backdrop && request.shape.ratio().is_some() {
            return Ok(Framing::Backdrop(crate::backdrop::Backdrop::new(width, height, ratio)?));
        }
        let crop = crop_at(width, height, ratio, focus_of(request));
        let (left, right, top, bottom) = crop;
        if left + right >= width || top + bottom >= height {
            bail!("a {width}x{height} clip has no {}:{} part to cut", ratio.0, ratio.1);
        }
        Ok(Framing::Cut(crop))
    }

    fn size(&self, width: u32, height: u32) -> (u32, u32) {
        match self {
            Framing::Cut((left, right, top, bottom)) => (width - left - right, height - top - bottom),
            Framing::Backdrop(backdrop) => (backdrop.width, backdrop.height),
        }
    }

    fn visible(&self, width: u32, height: u32) -> (f64, f64, f64, f64) {
        let (width, height) = (f64::from(width), f64::from(height));
        match self {
            Framing::Cut((left, right, top, bottom)) => (
                f64::from(*left) / width,
                f64::from(*top) / height,
                1.0 - f64::from(left + right) / width,
                1.0 - f64::from(top + bottom) / height,
            ),
            Framing::Backdrop(_) => (0.0, 0.0, 1.0, 1.0),
        }
    }

    fn describe(&self) -> String {
        match self {
            Framing::Cut((left, right, top, bottom)) => {
                format!("dropping {left}+{right} across, {top}+{bottom} down")
            }
            Framing::Backdrop(_) => "the whole picture on a blurred background".into(),
        }
    }

    fn apply(&mut self, frame: Frame) -> Result<(Frame, Crop)> {
        match self {
            Framing::Cut(crop) => Ok((frame, *crop)),
            Framing::Backdrop(backdrop) => Ok((backdrop.apply(&frame)?, (0, 0, 0, 0))),
        }
    }
}

pub fn render(
    request: &norisk_ipc::ExportVerticalRequest,
    progress: impl Fn(u32, u32) -> Result<()>,
) -> Result<VerticalResult> {
    let mut share = 1.0;
    for _ in 1..FIT_ATTEMPTS {
        match render_once(request, &progress, share) {
            Err(e) => match e.downcast_ref::<TooLarge>() {
                Some(&TooLarge { bytes, limit, floor: false }) => {
                    log::info!("{bytes} bytes do not fit into {limit}; rendering again with fewer");
                    share *= limit as f64 / bytes as f64 * FIT_SLACK;
                }
                _ => return Err(e),
            },
            done => return done,
        }
    }
    render_once(request, &progress, share)
}

fn render_once(
    request: &norisk_ipc::ExportVerticalRequest,
    progress: &impl Fn(u32, u32) -> Result<()>,
    share: f64,
) -> Result<VerticalResult> {
    let mut used = None;
    match render_with(request, progress, share, &RENDER_ENCODERS, &mut used) {
        Err(e)
            if e.downcast_ref::<EncoderFault>().is_some()
                && used.is_some_and(|name| HARDWARE_ENCODERS.contains(&name)) =>
        {
            log::warn!(
                "Rendering with {} failed ({e:#}); rendering again on the processor",
                used.map(|name| name.to_string_lossy()).unwrap_or_default()
            );
            render_with(request, progress, share, &[CPU_ENCODER], &mut used)
        }
        done => done,
    }
}

fn render_with(
    request: &norisk_ipc::ExportVerticalRequest,
    progress: &impl Fn(u32, u32) -> Result<()>,
    share: f64,
    encoders: &[&'static std::ffi::CStr],
    used: &mut Option<&'static std::ffi::CStr>,
) -> Result<VerticalResult> {
    let destination = request.destination.as_path();
    let clip = crate::trim::read(&request.source)?;
    let ratio = crop_ratio(request.shape, clip.track.width, clip.track.height);

    let mut framing = Framing::new(request, clip.track.width, clip.track.height, ratio)?;
    let (width, height) = framing.size(clip.track.width, clip.track.height);
    log::info!(
        "Rendering {}x{} as {width}x{height} ({})",
        clip.track.width,
        clip.track.height,
        framing.describe(),
    );

    let duration = clip.duration_seconds();
    let (start_seconds, end_seconds) = crate::trim::usable_range(
        request.start_seconds.unwrap_or(0.0),
        request.end_seconds.unwrap_or(duration),
        duration,
    )?;
    let want_start = ticks_at(clip.first_pts, start_seconds, TIME_BASE_DEN as i64);
    let want_end = ticks_at(clip.first_pts, end_seconds, TIME_BASE_DEN as i64);
    let (picture_start, picture_end) = crate::trim::picture_window(
        request.video_start_seconds,
        request.video_end_seconds,
        clip.first_pts,
        want_start,
        want_end,
    );

    let feed = to_decode(&clip.video, picture_start, picture_end);
    let pace = Pace::new(request, clip.first_pts, want_start, want_end);
    let length = pace.squeeze(want_end) - want_start;
    let seconds = length as f64 / TIME_BASE_DEN as f64;
    let fades = crate::fade::Fades::new(request, length);
    let music = request
        .music
        .as_ref()
        .map(|music| crate::music::bed(music, seconds))
        .transpose()?;
    let overlays: Vec<norisk_ipc::ClipOverlay> = request
        .blanked
        .iter()
        .map(|span| norisk_ipc::ClipOverlay {
            kind: norisk_ipc::OverlayKind::Box { colour: 0x000000 },
            left: 0.0,
            top: 0.0,
            width: 1.0,
            height: 1.0,
            start_seconds: span.start_seconds,
            end_seconds: span.end_seconds,
        })
        .chain(request.overlays.iter().map(|overlay| at_frame_height(overlay, clip.track.height)))
        .collect();
    let stamps = crate::overlay::Stamps::with_pictures(&overlays).context(MediaFault)?;
    let mut decoder = Decoder::open(&clip.track)?;
    let kbps = match request.max_bytes {
        Some(limit) => (f64::from(fitted_kbps(limit, seconds)) * share) as u32,
        None => request.bitrate_kbps.unwrap_or(DEFAULT_BITRATE_KBPS),
    }
    .clamp(MIN_BITRATE_KBPS, MAX_BITRATE_KBPS);
    let bitrate = i64::from(kbps) * 1000;
    let (mut encoder, name) = Encoder::open(width, height, clip.track.fps, bitrate, encoders)?;
    *used = Some(name);

    let total = feed.len() as u32;
    let mut packets: Vec<Packet> = Vec::with_capacity(feed.len());
    let mut last = None;
    let mut sent = 0usize;
    let visible = framing.visible(clip.track.width, clip.track.height);
    let joins: Vec<_> = crate::join::joins(request, &pace, clip.first_pts, want_start, want_end)
        .into_iter()
        .filter(|join| join.from > picture_start && join.to < picture_end)
        .collect();
    let mut partner = crate::join::Partner::new(&clip);
    let mut composer = Composer {
        origin: clip.first_pts,
        begins: picture_start,
        pace: &pace,
        overlays: &overlays,
        blanks: request.blanked.len(),
        visible,
        stamps,
        zoomer: crate::zoom::Zoomer::new(&request.zooms),
        looks: crate::look::Looks::new(&request.effects),
    };
    let mut emit = |frame: Frame, pts: i64, shown: i64| -> Result<()> {
        let meeting = joins.iter().find_map(|join| Some((join, join.along(shown)?)));
        let frame = match meeting {
            Some((join, along)) if crate::join::needs_both(join.kind) => {
                use crate::join::Side;
                let (side, wanted) = join.partner(shown);
                let other = partner.frame(join, side, wanted)?;
                let centre = (visible.0 + visible.2 / 2.0, visible.1 + visible.3 / 2.0);
                let mut side_of = |frame: Frame, side: Side, pts: i64| {
                    composer.compose(frame, pts, shown, join.window(side, along, centre))
                };
                let (before, after) = match side {
                    Side::After => (
                        side_of(frame, Side::Before, pts)?,
                        side_of(other, side, join.edge(side))?,
                    ),
                    Side::Before => (
                        side_of(other, side, join.edge(side))?,
                        side_of(frame, Side::After, pts)?,
                    ),
                };
                let room = crate::join::Visible { left: visible.0, width: visible.2 };
                crate::join::blended(join, along, before, after, &room)?
            }
            Some((join, along)) => {
                let frame = composer.compose(frame, pts, shown, None)?;
                crate::join::covered(join, along, &frame)?;
                frame
            }
            None => composer.compose(frame, pts, shown, None)?,
        };
        unsafe { (*frame.0).pts = shown };
        let (frame, crop) = framing.apply(frame)?;
        fades.dim(&frame, shown - want_start)?;
        packets.extend(encoder.push(frame, crop).context(EncoderFault)?);
        sent += 1;
        Ok(())
    };
    let mut slowed = Slowed::new(clip.track.fps);
    let mut take = |frame: Frame| -> Result<()> {
        let Some(pts) = place(shown_at(&frame), picture_start, picture_end, last) else {
            return Ok(());
        };
        last = Some(pts);
        let Some(shown) = pace.shift(pts) else {
            return Ok(());
        };
        planar_420(&frame, "rendering")?;
        slowed.fill(shown, &mut emit)?;
        if slowed.wanted(&frame, pts, shown, pace.rate_at(pts))? {
            emit(frame, pts, shown)?;
        }
        Ok(())
    };

    for (index, packet) in feed.iter().enumerate() {
        for frame in decoder.push(packet)? {
            take(frame)?;
        }
        progress(index as u32 + 1, total)?;
    }
    for frame in decoder.finish()? {
        take(frame)?;
    }
    slowed.fill(pace.squeeze(picture_end), &mut emit)?;
    packets.extend(encoder.finish().context(EncoderFault)?);
    progress(total, total)?;

    if sent == 0 {
        bail!("no frames fall inside {start_seconds:.1}s to {end_seconds:.1}s");
    }
    let extradata = encoder.extradata();
    if packets.is_empty() || extradata.is_empty() {
        return Err(anyhow!("the encoder took {sent} frames but gave back no usable picture")
            .context(EncoderFault));
    }

    let audio = if request.keep_tracks && clip.audio.len() > 1 {
        crate::sound::separate(&clip.audio, request, clip.first_pts, (want_start, want_end), &pace, &fades, &joins, music)?
    } else if fades.any() || !pace.even() || !joins.is_empty() {
        crate::sound::rebuild(&clip.audio, request, clip.first_pts, (want_start, want_end), &pace, &fades, &joins, music)?
    } else {
        recorded_audio(&clip, request, (want_start, want_end), &pace.gaps, music)?
    };
    let bytes = crate::trim::total_bytes(&packets, &audio);
    let samples = packets.len() + audio.iter().map(|track| track.packets.len()).sum::<usize>();
    let expected = bytes + samples as u64 * INDEX_BYTES_PER_SAMPLE + HEADER_BYTES;
    if let Some(limit) = request.max_bytes.filter(|limit| expected > *limit) {
        return Err(TooLarge { bytes: expected, limit, floor: kbps == MIN_BITRATE_KBPS }.into());
    }
    let end_pts = crate::trim::furthest_pts(&packets, &audio, want_end);

    let cut = Clip {
        start_pts: want_start,
        end_pts,
        bytes,
        playback_start_pts: want_start,
        packets,
    };

    let track = TrackInfo {
        width,
        height,
        fps: clip.track.fps,
        time_base_den: TIME_BASE_DEN as i64,
        codec: norisk_ipc::ClipCodec::H264,
        extradata,
    };

    let written = write_mp4_with(&cut, destination, &track, &audio, request.faststart)
        .with_context(|| format!("could not write {}", destination.display()))?;

    Ok(VerticalResult {
        path: written.path,
        width,
        height,
        duration_seconds: written.duration_seconds,
        size_bytes: written.size_bytes,
    })
}

fn recorded_audio(
    clip: &crate::trim::SourceClip,
    request: &norisk_ipc::ExportVerticalRequest,
    (start, end): (i64, i64),
    gaps: &Gaps,
    music: Option<Vec<f32>>,
) -> Result<Vec<crate::writer::AudioTrack>> {
    let audio: Vec<_> =
        crate::trim::windowed_audio(&clip.audio, &request.levels, clip.first_pts, start, end)
            .into_iter()
            .enumerate()
            .map(|(index, source)| crate::trim::AudioSource {
                packets: gaps.close(&source.packets),
                quiet: hushed(&request.muted, index as u32, clip.first_pts, gaps),
                format: source.format,
            })
            .collect();
    match music {
        Some(bed) => crate::music::under(&audio, &request.levels, bed, start),
        None => crate::trim::build_audio(&audio, &request.levels),
    }
}

pub fn hushed(muted: &[norisk_ipc::TrackCut], stream: u32, origin: i64, gaps: &Gaps) -> Vec<(i64, i64)> {
    let at = |seconds: f64| ticks_at(origin, seconds, TIME_BASE_DEN as i64);
    muted
        .iter()
        .filter(|cut| cut.stream == stream)
        .filter(|cut| cut.start_seconds.is_finite() && cut.end_seconds.is_finite())
        .map(|cut| (gaps.squeeze(at(cut.start_seconds)), gaps.squeeze(at(cut.end_seconds))))
        .filter(|(from, to)| to > from)
        .collect()
}

struct Composer<'a> {
    origin: i64,
    begins: i64,
    pace: &'a Pace,
    overlays: &'a [norisk_ipc::ClipOverlay],
    blanks: usize,
    visible: (f64, f64, f64, f64),
    stamps: crate::overlay::Stamps,
    zoomer: crate::zoom::Zoomer,
    looks: crate::look::Looks,
}

impl Composer<'_> {
    fn compose(
        &mut self,
        frame: Frame,
        pts: i64,
        shown: i64,
        closer: Option<crate::zoom::Window>,
    ) -> Result<Frame> {
        use norisk_ipc::OverlayKind;

        let seconds = (pts - self.origin) as f64 / TIME_BASE_DEN as f64;
        unsafe { (*frame.0).pts = pts };
        for (number, overlay) in self.overlays.iter().enumerate() {
            if !crate::overlay::covers(overlay, seconds) {
                continue;
            }
            let appears = ticks_at(self.origin, overlay.start_seconds, TIME_BASE_DEN as i64);
            let begun = self.pace.squeeze(appears.max(self.begins));
            self.stamps.turn(number, &overlay.kind, (shown - begun) as f64 / TIME_BASE_DEN as f64);
        }
        let window = [self.looks.shake(seconds), closer]
            .into_iter()
            .flatten()
            .fold(self.zoomer.window(seconds), |outer, inner| Some(inner.within(outer)));
        let frame = if self.looks.any(seconds) {
            let hiding = self.looks.tears(seconds);
            let blanks = self.blanks;
            paint(&frame, self.origin, self.overlays, &mut self.stamps, |number, kind| {
                number < blanks || (hiding && matches!(kind, OverlayKind::Blur { .. } | OverlayKind::Box { .. }))
            })?;
            let (left, top, width, height) = self.visible;
            let shown = window.map_or(self.visible, |window| {
                (
                    window.left + window.size * left,
                    window.top + window.size * top,
                    window.size * width,
                    window.size * height,
                )
            });
            let frame = self.looks.apply(frame, seconds, shown)?;
            paint(&frame, self.origin, self.overlays, &mut self.stamps, |number, _| number >= blanks)?;
            frame
        } else {
            paint(&frame, self.origin, self.overlays, &mut self.stamps, |_, _| true)?;
            frame
        };
        self.zoomer.show(frame, window)
    }
}

fn paint(
    frame: &Frame,
    origin: i64,
    overlays: &[norisk_ipc::ClipOverlay],
    stamps: &mut crate::overlay::Stamps,
    chosen: impl Fn(usize, &norisk_ipc::OverlayKind) -> bool,
) -> Result<()> {
    use crate::overlay::{covers, halve, is_styled, rect_in, Plane};

    if overlays.is_empty() {
        return Ok(());
    }

    unsafe {
        let seconds = ((*frame.0).pts - origin) as f64 / TIME_BASE_DEN as f64;
        let wanted: Vec<_> = overlays
            .iter()
            .enumerate()
            .filter(|(number, overlay)| covers(overlay, seconds) && chosen(*number, &overlay.kind))
            .collect();
        if wanted.is_empty() {
            return Ok(());
        }

        let rc = ff::av_frame_make_writable(frame.0);
        if rc < 0 {
            bail!("could not make a frame writable to paint on: {}", av_error(rc));
        }

        let width = (*frame.0).width.max(0) as usize;
        let height = (*frame.0).height.max(0) as usize;
        let chroma_width = width.div_ceil(2);
        let chroma_height = height.div_ceil(2);

        for (number, overlay) in wanted {
            let Some(rect) = rect_in(overlay, width, height) else {
                continue;
            };
            let styled = is_styled(&overlay.kind);

            let stride = (*frame.0).linesize[0].max(0) as usize;
            if (*frame.0).data[0].is_null() || stride < width {
                bail!("the decoder handed back a frame without a usable luma plane");
            }
            let mut luma = Plane {
                data: std::slice::from_raw_parts_mut((*frame.0).data[0], stride * height),
                stride,
                width,
                height,
                channel: crate::overlay::Channel::Luma,
            };
            if styled {
                stamps.apply_styled(number, &mut luma, rect, &overlay.kind);
            } else {
                stamps.apply(number, &mut luma, rect, &overlay.kind);
            }

            let chroma = halve(rect, chroma_width, chroma_height);
            for index in 1..3 {
                let stride = (*frame.0).linesize[index].max(0) as usize;
                if (*frame.0).data[index].is_null() || stride < chroma_width {
                    continue;
                }
                let mut plane = Plane {
                    data: std::slice::from_raw_parts_mut(
                        (*frame.0).data[index],
                        stride * chroma_height,
                    ),
                    stride,
                    width: chroma_width,
                    height: chroma_height,
                    channel: if index == 1 {
                        crate::overlay::Channel::Blue
                    } else {
                        crate::overlay::Channel::Red
                    },
                };
                if styled {
                    stamps.apply_styled(number, &mut plane, rect, &overlay.kind);
                } else {
                    stamps.apply(number, &mut plane, chroma, &overlay.kind);
                }
            }
        }
    }

    Ok(())
}

struct Encoder {
    context: *mut ff::AVCodecContext,
    packet: *mut ff::AVPacket,
}

const DEFAULT_BITRATE_KBPS: u32 = 8_000;
const FITTED_CEILING_KBPS: f64 = 20_000.0;
const SOUND_KBPS: f64 = 200.0;
const FIT_ATTEMPTS: u32 = 4;
const FIT_SLACK: f64 = 0.95;
const INDEX_BYTES_PER_SAMPLE: u64 = 32;
const HEADER_BYTES: u64 = 64 * 1024;
const MIN_BITRATE_KBPS: u32 = 500;
const MAX_BITRATE_KBPS: u32 = 200_000;
const CPU_ENCODER: &std::ffi::CStr = c"libx264";
const HARDWARE_ENCODERS: [&std::ffi::CStr; 2] = [c"h264_nvenc", c"h264_amf"];
const RENDER_ENCODERS: [&std::ffi::CStr; 3] =
    [HARDWARE_ENCODERS[0], HARDWARE_ENCODERS[1], CPU_ENCODER];

#[derive(Debug)]
pub struct TooLarge {
    bytes: u64,
    limit: u64,
    floor: bool,
}

impl std::fmt::Display for TooLarge {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "the clip needs {} bytes and only {} are allowed", self.bytes, self.limit)
    }
}

impl std::error::Error for TooLarge {}

pub fn fitted_kbps(limit: u64, seconds: f64) -> u32 {
    if seconds <= 0.0 {
        return MIN_BITRATE_KBPS;
    }
    let room = limit as f64 * 8.0 * FIT_SLACK / seconds / 1000.0 - SOUND_KBPS;
    room.clamp(f64::from(MIN_BITRATE_KBPS), FITTED_CEILING_KBPS) as u32
}

#[derive(Debug)]
struct EncoderFault;

impl std::fmt::Display for EncoderFault {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("the video encoder failed")
    }
}

impl Encoder {
    fn open(
        width: u32,
        height: u32,
        fps: u32,
        bitrate: i64,
        encoders: &[&'static std::ffi::CStr],
    ) -> Result<(Self, &'static std::ffi::CStr)> {
        for &name in encoders {
            match Self::open_with(Some(name), width, height, fps, bitrate) {
                Ok(opened) => {
                    log::info!("Rendering with {}", name.to_string_lossy());
                    return Ok(opened);
                }
                Err(e) => log::debug!("{} cannot render here: {e:#}", name.to_string_lossy()),
            }
        }
        let (encoder, name) = Self::open_with(None, width, height, fps, bitrate)?;
        log::info!("Rendering with FFmpeg's default H.264 encoder, {}", name.to_string_lossy());
        Ok((encoder, name))
    }

    fn open_with(
        name: Option<&std::ffi::CStr>,
        width: u32,
        height: u32,
        fps: u32,
        bitrate: i64,
    ) -> Result<(Self, &'static std::ffi::CStr)> {
        unsafe {
            let codec = match name {
                Some(name) => ff::avcodec_find_encoder_by_name(name.as_ptr()),
                None => ff::avcodec_find_encoder(ff::AVCodecID::AV_CODEC_ID_H264),
            };
            if codec.is_null() {
                bail!("not in this FFmpeg build");
            }
            let opened: &'static std::ffi::CStr = if (*codec).name.is_null() {
                c"h264"
            } else {
                std::ffi::CStr::from_ptr((*codec).name)
            };
            let hardware = matches!(name, Some(name) if name != CPU_ENCODER);

            let context = ff::avcodec_alloc_context3(codec);
            if context.is_null() {
                bail!("avcodec_alloc_context3 failed for the video encoder");
            }

            let fps = fps.max(1) as i64;
            let mut guard = Self {
                context,
                packet: std::ptr::null_mut(),
            };

            (*context).width = width as i32;
            (*context).height = height as i32;
            (*context).pix_fmt = ff::AVPixelFormat::AV_PIX_FMT_YUV420P;
            (*context).time_base = ff::AVRational {
                num: 1,
                den: TIME_BASE_DEN as i32,
            };
            (*context).framerate = ff::AVRational {
                num: fps as i32,
                den: 1,
            };
            (*context).gop_size = (fps * 2) as i32;
            (*context).bit_rate = bitrate;
            (*context).color_primaries = crate::av::COLOR_PRIMARIES;
            (*context).color_trc = crate::av::COLOR_TRANSFER;
            (*context).colorspace = crate::av::COLOR_SPACE;
            (*context).color_range = crate::av::COLOR_RANGE;
            (*context).chroma_sample_location = crate::av::CHROMA_LOCATION;
            (*context).flags |= ff::AV_CODEC_FLAG_GLOBAL_HEADER as i32;
            (*context).thread_count = 0;
            if hardware {
                (*context).max_b_frames = 0;
            }
            if !(*context).priv_data.is_null() {
                let (key, value) = match name {
                    Some(name) if name == c"h264_nvenc" => (c"preset", c"p4"),
                    Some(name) if name == c"h264_amf" => (c"quality", c"speed"),
                    _ => (c"preset", c"veryfast"),
                };
                ff::av_opt_set((*context).priv_data, key.as_ptr(), value.as_ptr(), 0);
            }

            let rc = ff::avcodec_open2(context, codec, std::ptr::null_mut());
            if rc < 0 {
                bail!("opening the H.264 encoder failed: {}", av_error(rc));
            }

            guard.packet = ff::av_packet_alloc();
            if guard.packet.is_null() {
                bail!("av_packet_alloc failed");
            }

            Ok((guard, opened))
        }
    }

    fn extradata(&self) -> Vec<u8> {
        unsafe {
            let context = &*self.context;
            if context.extradata.is_null() || context.extradata_size <= 0 {
                return Vec::new();
            }
            std::slice::from_raw_parts(context.extradata, context.extradata_size as usize).to_vec()
        }
    }

    fn push(&mut self, frame: Frame, crop: Crop) -> Result<Vec<Packet>> {
        unsafe {
            let (left, right, top, bottom) = crop;
            (*frame.0).crop_left = left as usize;
            (*frame.0).crop_right = right as usize;
            (*frame.0).crop_top = top as usize;
            (*frame.0).crop_bottom = bottom as usize;

            let rc = ff::av_frame_apply_cropping(
                frame.0,
                ff::AV_FRAME_CROP_UNALIGNED as i32,
            );
            if rc < 0 {
                bail!("cropping the frame failed: {}", av_error(rc));
            }

            (*frame.0).pict_type = ff::AVPictureType::AV_PICTURE_TYPE_NONE;

            let rc = ff::avcodec_send_frame(self.context, frame.0);
            if rc < 0 {
                bail!("avcodec_send_frame failed: {}", av_error(rc));
            }
        }
        self.drain()
    }

    fn finish(&mut self) -> Result<Vec<Packet>> {
        unsafe {
            let rc = ff::avcodec_send_frame(self.context, std::ptr::null());
            if rc < 0 && rc != ff::AVERROR_EOF {
                bail!("flushing the H.264 encoder failed: {}", av_error(rc));
            }
        }
        self.drain()
    }

    fn drain(&mut self) -> Result<Vec<Packet>> {
        let mut out = Vec::new();
        loop {
            let rc = unsafe { ff::avcodec_receive_packet(self.context, self.packet) };
            if rc == ff::AVERROR(ff::EAGAIN) || rc == ff::AVERROR_EOF {
                break;
            }
            if rc < 0 {
                bail!("avcodec_receive_packet failed: {}", av_error(rc));
            }

            unsafe {
                let packet = &*self.packet;
                out.push(Packet {
                    data: std::slice::from_raw_parts(packet.data, packet.size.max(0) as usize)
                        .into(),
                    pts: packet.pts,
                    dts: if packet.dts == ff::AV_NOPTS_VALUE {
                        packet.pts
                    } else {
                        packet.dts
                    },
                    keyframe: packet.flags & ff::AV_PKT_FLAG_KEY as i32 != 0,
                });
                ff::av_packet_unref(self.packet);
            }
        }
        Ok(out)
    }
}

impl Drop for Encoder {
    fn drop(&mut self) {
        unsafe {
            ff::av_packet_free(&mut self.packet);
            ff::avcodec_free_context(&mut self.context);
        }
    }
}

unsafe impl Send for Encoder {}
