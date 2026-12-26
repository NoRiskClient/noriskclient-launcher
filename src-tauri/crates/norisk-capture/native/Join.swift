import AVFoundation
import CoreImage

enum Side { case before, after }

struct Join {
    static let longest = 2.0, shortestHalf = 0.05, rush = 1.5
    let kind: String, from: Double, to: Double, shown: Double, half: Double, rateBefore: Double, rateAfter: Double

    var needsBoth: Bool { kind == "crossfade" || kind == "slide" || kind == "zoom" }

    func along(_ time: Double) -> Double? {
        let along = (time - shown) / half
        return along >= -1 && along < 1 ? along : nil
    }

    func partner(_ along: Double) -> (side: Side, time: Double) {
        along < 0 ? (.after, to + along * half * rateAfter) : (.before, from + along * half * rateBefore)
    }

    func edge(_ side: Side) -> Double { side == .before ? from - 0.0001 : to }

    func source(_ side: Side) -> Span {
        side == .before ? Span(from: from, to: from + half * rateBefore) : Span(from: to - half * rateAfter, to: to)
    }

    func loudness(_ side: Side, _ time: Double) -> Double {
        let along = min(1, max(-1, (time - shown) / half))
        let turn = (along + 1) * Double.pi / 4
        switch kind {
        case "flash": return 1
        case "black": return max(0, side == .before ? -along : along)
        default: return side == .before ? cos(turn) : sin(turn)
        }
    }

    func window(_ side: Side, along: Double, centre: CGPoint) -> Window? {
        guard kind == "zoom" else { return nil }
        let near = side == .before ? (along + 1) / 2 : (1 - along) / 2
        let size = 1 / (1 + Join.rush * near * near)
        return Window(left: Double(centre.x) * (1 - size), top: Double(centre.y) * (1 - size), size: size)
    }

    func blended(_ before: CIImage, _ after: CIImage, along: Double, room: CGRect, frame: CGRect) -> CIImage {
        let share = (along + 1) / 2
        if kind == "slide" {
            let width = Double(room.width), moved = (width * smooth(share) / 2).rounded() * 2
            let seam = CGFloat(Double(room.minX) + width - moved)
            let entering = after.moved(width - moved).cropped(to: CGRect(x: seam, y: 0, width: max(0, frame.width - seam), height: frame.height))
            return entering.composited(over: before.moved(-moved)).cropped(to: frame)
        }
        return after.coded.share(kind == "zoom" ? smooth(along + 0.5) : share).composited(over: before.coded).linear
    }

    func covered(_ image: CIImage, along: Double) -> CIImage {
        let near = 1 - abs(along)
        return (kind == "black" ? image.coded.covered(0x000000, near) : image.coded.covered(0xffffff, near * near)).linear
    }
}

func joins(_ value: Any?, timeline: Timeline) -> [Join] {
    let wanted = value as? [[String: Any]] ?? []
    let kept = timeline.spansKept(timeline.start, timeline.end)
    let length = { (span: Span) in timeline.out(span.to) - timeline.out(span.from) }
    return zip(kept, kept.dropFirst()).compactMap { before, after -> Join? in
        let from = before.to, to = after.from
        guard let one = wanted.first(where: { ($0.number("atSeconds") ?? -1) >= from - 0.001 && ($0.number("atSeconds") ?? -1) <= to + 0.001 }),
              let kind = one["kind"] as? String, let seconds = one.number("seconds"), seconds > 0 else { return nil }
        let rateBefore = timeline.rate(from - 0.0001), rateAfter = timeline.rate(to)
        var half = min(min(Join.longest, seconds), length(before), length(after)) / 2
        if ["crossfade", "slide", "zoom"].contains(kind) { half = min(half, (to - from) / max(rateBefore, rateAfter)) }
        guard half >= Join.shortestHalf else { return nil }
        return Join(kind: kind, from: from, to: to, shown: timeline.out(to), half: half, rateBefore: rateBefore, rateAfter: rateAfter)
    }
}

final class Partner {
    private struct Shot { let time: Double, buffer: CVPixelBuffer }
    private struct Reel {
        let from: Double, side: Side, opened: Double
        let reader: AVAssetReader, output: AVAssetReaderTrackOutput
        var shots: [Shot] = []
        var next: Shot?
    }

    private let asset: AVAsset, track: AVAssetTrack, upright: CGAffineTransform, slack: Double
    private let lock = NSLock()
    private var reel: Reel?

    init(asset: AVAsset, track: AVAssetTrack, size: CGSize, bounds: CGRect, transform: CGAffineTransform, fps: Double) {
        self.asset = asset; self.track = track
        slack = 0.5 / max(1, fps)
        upright = transform.isIdentity ? .identity
            : CGAffineTransform(a: 1, b: 0, c: 0, d: -1, tx: 0, ty: size.height)
                .concatenating(transform)
                .concatenating(CGAffineTransform(a: 1, b: 0, c: 0, d: -1, tx: 0, ty: bounds.height))
    }

    func image(_ join: Join, _ side: Side, at time: Double) throws -> CIImage {
        lock.lock(); defer { lock.unlock() }
        let known = reel.map { $0.from == join.from && $0.side == side && time >= ($0.shots.first?.time ?? $0.opened) - slack } ?? false
        if !known {
            reel?.reader.cancelReading()
            reel = nil
            reel = try open(join, side, at: time)
        }
        while let next = reel?.next, next.time <= time + slack || reel?.shots.isEmpty == true {
            reel?.shots.append(next)
            if (reel?.shots.count ?? 0) > 4 { reel?.shots.removeFirst() }
            let following = reel.flatMap { Partner.read($0.output) }
            reel?.next = following
        }
        guard let shots = reel?.shots, let shot = shots.last(where: { $0.time <= time + slack }) ?? shots.first else {
            throw failure("The clip has no second picture for the transition.")
        }
        let image = CIImage(cvPixelBuffer: shot.buffer)
        return upright.isIdentity ? image : image.transformed(by: upright)
    }

    private func open(_ join: Join, _ side: Side, at time: Double) throws -> Reel {
        let reader = try AVAssetReader(asset: asset)
        let output = AVAssetReaderTrackOutput(track: track, outputSettings: [
            kCVPixelBufferPixelFormatTypeKey as String: kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange,
        ])
        output.alwaysCopiesSampleData = false
        guard reader.canAdd(output) else { throw failure("Could not read the second picture for the transition.") }
        reader.add(output)
        let opened = max(0, time - 0.1)
        reader.timeRange = CMTimeRange(start: seconds(opened), end: seconds(max(time, join.source(side).to) + 0.2))
        guard reader.startReading() else { throw reader.error ?? failure("Could not read the second picture for the transition.") }
        return Reel(from: join.from, side: side, opened: opened, reader: reader, output: output, next: Partner.read(output))
    }

    private static func read(_ output: AVAssetReaderTrackOutput) -> Shot? {
        while let sample = output.copyNextSampleBuffer() {
            if let buffer = CMSampleBufferGetImageBuffer(sample) {
                return Shot(time: CMSampleBufferGetPresentationTimeStamp(sample).seconds, buffer: buffer)
            }
        }
        return nil
    }
}

struct Swell {
    var points: [Double]
    var level: (Double) -> Double

    static func meeting(_ joins: [Join], extra: Bool) -> Swell {
        let steps = 12
        let points = joins.flatMap { join -> [Double] in
            (-steps...steps).map { join.shown + join.half * (Double($0) / Double(steps)) }
        }
        return Swell(points: points) { time in
            guard let join = joins.first(where: { abs(time - $0.shown) <= $0.half + 1e-9 }) else { return extra ? 0 : 1 }
            if extra && !join.needsBoth { return 0 }
            return join.loudness((time < join.shown) == extra ? .after : .before, time)
        }
    }

    static func hushed(_ spans: [Span], gain: Double) -> Swell {
        let fade = { (span: Span) -> Double in min(0.005, (span.to - span.from) / 2) }
        let points = spans.flatMap { span -> [Double] in [span.from, span.from + fade(span), span.to - fade(span), span.to] }
        return Swell(points: points) { time in
            guard let span = spans.first(where: { time > $0.from && time < $0.to }) else { return gain }
            return gain * max(0, 1 - min(time - span.from, span.to - time) / fade(span))
        }
    }

    func times(_ other: Swell) -> Swell {
        Swell(points: points + other.points) { self.level($0) * other.level($0) }
    }

    func apply(to input: AVMutableAudioMixInputParameters, until end: Double) {
        let marks = Array(Set((points + [0, end]).filter { $0 >= 0 && $0 <= end })).sorted()
        for (from, to) in zip(marks, marks.dropFirst()) where to - from > 0.00001 {
            input.setVolumeRamp(fromStartVolume: Float(level(from)), toEndVolume: Float(level(to)),
                                timeRange: CMTimeRange(start: seconds(from), end: seconds(to)))
        }
    }
}

struct Sound {
    var asset: AVAsset?
    var swells: [CMPersistentTrackID: Swell] = [:]
}

@available(macOS 15.0, *)
func placeMeetings(_ track: AVAssetTrack, into target: AVMutableCompositionTrack, joins: [Join], muted: [Span], offset: Double,
                   heard: Span) async throws {
    for join in joins where join.needsBoth {
        for (side, at, rate) in [(Side.after, join.shown - join.half, join.rateAfter), (Side.before, join.shown, join.rateBefore)] {
            let edge = join.edge(side), whole = join.source(side)
            let from = max(whole.from, heard.from), to = min(whole.to, heard.to)
            guard to > from, !muted.contains(where: { edge >= $0.from && edge < $0.to }) else { continue }
            try await place(track, into: target, from: from - offset, to: to - offset, at: at + (from - whole.from) / rate, rate: rate)
        }
    }
}
