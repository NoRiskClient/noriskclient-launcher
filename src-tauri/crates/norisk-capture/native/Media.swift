import AVFoundation
import CoreImage

func shifted(_ sample: CMSampleBuffer, by origin: CMTime) throws -> CMSampleBuffer {
    var count = 0
    CMSampleBufferGetSampleTimingInfoArray(sample, entryCount: 0, arrayToFill: nil, entriesNeededOut: &count)
    var times = [CMSampleTimingInfo](repeating: CMSampleTimingInfo(), count: count)
    CMSampleBufferGetSampleTimingInfoArray(sample, entryCount: count, arrayToFill: &times, entriesNeededOut: nil)
    for i in times.indices {
        times[i].presentationTimeStamp = times[i].presentationTimeStamp - origin
        if times[i].decodeTimeStamp.isValid { times[i].decodeTimeStamp = times[i].decodeTimeStamp - origin }
    }
    var result: CMSampleBuffer?
    let status = CMSampleBufferCreateCopyWithNewTiming(allocator: nil, sampleBuffer: sample, sampleTimingEntryCount: count, sampleTimingArray: &times, sampleBufferOut: &result)
    guard status == noErr, let result = result else { throw failure("Could not align clip timestamps (\(status)).") }
    return result
}

func title(_ name: String) -> AVMetadataItem {
    let item = AVMutableMetadataItem(); item.identifier = .commonIdentifierTitle; item.value = name as NSString
    return item
}
func trackName(_ track: AVAssetTrack, index: Int) -> String {
    AVMetadataItem.metadataItems(from: track.commonMetadata, filteredByIdentifier: .commonIdentifierTitle).first?.stringValue ?? (index == 0 ? "Mix" : "Audio \(index)")
}

struct SoundName { let at: UInt64, room: Int, name: String }

func bigEndian(_ bytes: [UInt8], _ at: Int, _ count: Int) -> UInt64 {
    bytes[at..<(at + count)].reduce(UInt64(0)) { $0 << 8 | UInt64($1) }
}

func boxKind(_ bytes: [UInt8], _ at: Int) -> String { String(decoding: bytes[at..<(at + 4)], as: UTF8.self) }

func soundNames(in box: [UInt8], from: Int, to: Int, base: UInt64) -> [SoundName] {
    var found: [SoundName] = [], at = from
    while at + 8 <= to {
        let size = Int(bigEndian(box, at, 4))
        guard size >= 8, size <= to - at else { break }
        let kind = boxKind(box, at + 4)
        if kind == "trak" || kind == "mdia" {
            found += soundNames(in: box, from: at + 8, to: at + size, base: base)
        } else if kind == "hdlr", size > 32, boxKind(box, at + 16) == "soun" {
            let text = box[(at + 32)..<(at + size)].prefix { $0 != 0 }
            found.append(SoundName(at: base + UInt64(at) + 32, room: size - 32, name: String(decoding: text, as: UTF8.self)))
        }
        at += size
    }
    return found
}

func soundNames(in url: URL) throws -> [SoundName] {
    let file = try FileHandle(forReadingFrom: url)
    defer { try? file.close() }
    let end = try file.seekToEnd()
    var at: UInt64 = 0
    while at + 16 <= end {
        try file.seek(toOffset: at)
        guard let read = try file.read(upToCount: 16), read.count == 16 else { return [] }
        let head = [UInt8](read)
        let short = bigEndian(head, 0, 4)
        let size = short == 1 ? bigEndian(head, 8, 8) : (short == 0 ? end - at : short)
        let body = short == 1 ? 16 : 8
        guard size >= UInt64(body), size <= end - at else { return [] }
        if boxKind(head, 4) == "moov" {
            try file.seek(toOffset: at)
            guard let moov = try file.read(upToCount: Int(size)) else { return [] }
            return soundNames(in: [UInt8](moov), from: body, to: moov.count, base: at)
        }
        at += size
    }
    return []
}

func nameTracks(_ names: [String], in url: URL) throws {
    let places = try soundNames(in: url)
    guard !names.isEmpty, places.count == names.count else { return }
    let file = try FileHandle(forUpdating: url)
    defer { try? file.close() }
    for (place, name) in zip(places, names) {
        var bytes = [UInt8](name.utf8.prefix(place.room - 1))
        bytes += [UInt8](repeating: 0, count: place.room - bytes.count)
        try file.seek(toOffset: place.at)
        try file.write(contentsOf: Data(bytes))
    }
}

func trackLabels(_ audio: [AVAssetTrack], in url: URL) -> [String] {
    let names = (try? soundNames(in: url).map(\.name)) ?? []
    return audio.enumerated().map { index, track in
        guard names.count == audio.count else { return trackName(track, index: index) }
        let name = names[index]
        let generic = name.isEmpty || name.contains("Handler") || name.contains("Core Media") || (index > 0 && name == "Mix")
        return generic ? trackName(track, index: index) : name
    }
}
func fileSize(_ url: URL) -> UInt64 { (try? url.resourceValues(forKeys: [.fileSizeKey]).fileSize).map(UInt64.init) ?? 0 }

func writeSamples(_ samples: Samples, to url: URL) async throws -> [String] {
    guard let first = samples.video.first, let format = CMSampleBufferGetFormatDescription(first) else { throw failure("The replay buffer has no video.") }
    let writer = try AVAssetWriter(outputURL: url, fileType: .mov)
    let video = AVAssetWriterInput(mediaType: .video, outputSettings: nil, sourceFormatHint: format)
    video.expectsMediaDataInRealTime = false; writer.add(video)
    var inputs: [(AVAssetWriterInput, [CMSampleBuffer])] = [(video, samples.video)]
    let labels = ["Game", "System", "Other", "Microphone"].filter { !(samples.audio[$0] ?? []).isEmpty }
    for label in labels {
        let input = AVAssetWriterInput(mediaType: .audio, outputSettings: [AVFormatIDKey: kAudioFormatMPEG4AAC,
            AVSampleRateKey: 48000, AVNumberOfChannelsKey: 2, AVEncoderBitRateKey: 192000])
        input.metadata = [title(label)]; input.expectsMediaDataInRealTime = false
        guard writer.canAdd(input) else { throw failure("Could not create the \(label) audio track.") }
        writer.add(input); inputs.append((input, samples.audio[label]!))
    }
    guard writer.startWriting() else { throw writer.error ?? failure("Could not open the clip writer.") }
    writer.startSession(atSourceTime: .zero)
    let origin = CMSampleBufferGetPresentationTimeStamp(first)
    do {
        try await withThrowingTaskGroup(of: Void.self) { group in
            for (input, buffers) in inputs {
                group.addTask {
                    for buffer in buffers {
                        while !input.isReadyForMoreMediaData {
                            guard writer.status == .writing else { throw writer.error ?? failure("The clip writer stopped.") }
                            try await Task.sleep(nanoseconds: 1_000_000)
                        }
                        guard input.append(try shifted(buffer, by: origin)) else { throw writer.error ?? failure("Could not write a clip sample.") }
                    }
                    input.markAsFinished()
                }
            }
            try await group.waitForAll()
        }
        await writer.finishWriting()
        guard writer.status == .completed else { throw writer.error ?? failure("Could not finish the clip.") }
    } catch { writer.cancelWriting(); throw error }
    return labels
}

@available(macOS 15.0, *)
func export(_ asset: AVAsset, to url: URL, preset: String = AVAssetExportPresetPassthrough,
            mix: AVAudioMix? = nil, video: AVVideoComposition? = nil, limit: Int64? = nil,
            progress: (source: String, destination: String)? = nil) async throws {
    try Task.checkCancellation()
    guard let session = AVAssetExportSession(asset: asset, presetName: preset) else { throw failure("The clip cannot be exported in this format.") }
    session.outputURL = url; session.outputFileType = url.pathExtension == "m4a" ? .m4a : .mp4
    session.audioTimePitchAlgorithm = .spectral
    session.audioMix = mix; session.videoComposition = video; session.shouldOptimizeForNetworkUse = url.pathExtension != "m4a"
    if let limit { session.fileLengthLimit = limit / 100 * 95 }
    let poll = Task {
        while !Task.isCancelled {
            if let progress { emit("export_progress", ["source": progress.source, "destination": progress.destination, "done": Int((session.progress.isFinite ? min(1, max(0, session.progress)) : 0) * 1000), "total": 1000]) }
            try? await Task.sleep(nanoseconds: 150_000_000)
        }
    }
    await withTaskCancellationHandler { await session.export() } onCancel: { session.cancelExport() }
    poll.cancel()
    if Task.isCancelled { try? FileManager.default.removeItem(at: url); throw CancellationError() }
    guard session.status == .completed else { try? FileManager.default.removeItem(at: url); throw session.error ?? failure("The export did not finish.") }
    if let limit {
        let written = try await AVURLAsset(url: url).load(.duration).seconds
        let wanted = try await asset.load(.duration).seconds
        if fileSize(url) > UInt64(limit) || written < wanted - 0.5 {
            try? FileManager.default.removeItem(at: url)
            throw CaptureFailure(code: "clip_too_large", message: "The clip does not fit into \(limit) bytes.")
        }
    }
    if let progress { emit("export_progress", ["source": progress.source, "destination": progress.destination, "done": 1000, "total": 1000]) }
}

@available(macOS 15.0, *)
func addTrack(_ track: AVAssetTrack, to composition: AVMutableComposition, range: CMTimeRange) async throws -> AVMutableCompositionTrack {
    guard let result = composition.addMutableTrack(withMediaType: track.mediaType, preferredTrackID: kCMPersistentTrackID_Invalid) else { throw failure("Could not create a media track.") }
    let intersection = CMTimeRangeGetIntersection(range, otherRange: try await track.load(.timeRange))
    if intersection.duration > .zero {
        do { try result.insertTimeRange(intersection, of: track, at: intersection.start - range.start) }
        catch { throw failure("Could not insert a clip track: \(error.localizedDescription)") }
    }
    result.preferredTransform = try await track.load(.preferredTransform)
    return result
}

@available(macOS 15.0, *)
func makeMix(_ tracks: [AVAssetTrack], range: CMTimeRange, gains: [Float], to url: URL) async throws {
    let composition = AVMutableComposition()
    let mix = AVMutableAudioMix()
    var parameters: [AVMutableAudioMixInputParameters] = []
    for (index, track) in tracks.enumerated() {
        let copy = try await addTrack(track, to: composition, range: range)
        let input = AVMutableAudioMixInputParameters(track: copy)
        input.setVolume(gains[index], at: .zero)
        parameters.append(input)
    }
    mix.inputParameters = parameters
    try await export(composition, to: url, preset: AVAssetExportPresetAppleM4A, mix: mix)
}

func temporaryDirectory() throws -> URL {
    let dir = FileManager.default.temporaryDirectory.appendingPathComponent("nrc-clip-\(UUID().uuidString)")
    try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
    return dir
}

func clipDestination(config: Settings, reason: [String: Any]) -> (url: URL, stamp: String) {
    let dir = URL(fileURLWithPath: config.output_dir, isDirectory: true)
    let stamp = String(Int(Date().timeIntervalSince1970))
    let slug = (reason["value"] as? String ?? "clip").map { $0.isASCII && ($0.isLetter || $0.isNumber) ? String($0).lowercased() : "_" }.joined()
    return (dir.appendingPathComponent("\(stamp)_\(slug)-\(UUID().uuidString.prefix(8)).mp4"), stamp)
}

@available(macOS 15.0, *)
func saveMedia(_ samples: Samples, config: Settings, width: Int, height: Int, reason: [String: Any],
               endedAt: Int64, to named: (url: URL, stamp: String)) async throws {
    let temp = try temporaryDirectory(); defer { try? FileManager.default.removeItem(at: temp) }
    let raw = temp.appendingPathComponent("capture.mov")
    let labels = try await writeSamples(samples, to: raw)
    let asset = AVURLAsset(url: raw)
    defer { withExtendedLifetime(asset) {} }
    let duration = try await asset.load(.duration)
    let fullRange = CMTimeRange(start: .zero, duration: duration)
    let range = CMTimeRange(start: seconds(samples.playbackOffset), end: duration)
    let composition = AVMutableComposition()
    for track in try await asset.loadTracks(withMediaType: .video) { _ = try await addTrack(track, to: composition, range: range) }
    var audio = try await asset.loadTracks(withMediaType: .audio)
    var stemAssets: [AVAsset] = []
    defer { withExtendedLifetime(stemAssets) {} }
    if !audio.isEmpty {
        let gains = labels.map { label -> Float in
            let volume = label == "Microphone" ? config.microphone_volume : (label == "Other" ? config.other_volume : config.game_volume)
            return Float(min(200, max(0, volume))) / 100
        }
        for index in audio.indices where gains[index] != 1 {
            let adjusted = temp.appendingPathComponent("stem-\(index).m4a")
            try await makeMix([audio[index]], range: fullRange, gains: [gains[index]], to: adjusted)
            let adjustedAsset = AVURLAsset(url: adjusted)
            stemAssets.append(adjustedAsset)
            guard let track = (try await adjustedAsset.loadTracks(withMediaType: .audio)).first else { throw failure("An audio stem could not be adjusted.") }
            audio[index] = track
        }
        let mixed = temp.appendingPathComponent("mix.m4a")
        try await makeMix(audio, range: fullRange, gains: audio.map { _ in Float(1) }, to: mixed)
        let mixedAsset = AVURLAsset(url: mixed)
        defer { withExtendedLifetime(mixedAsset) {} }
        for track in try await mixedAsset.loadTracks(withMediaType: .audio) { _ = try await addTrack(track, to: composition, range: range) }
        for track in audio {
            let stem = try await addTrack(track, to: composition, range: range)
            stem.isEnabled = false
        }
    }
    let (destination, stamp) = named
    try FileManager.default.createDirectory(at: destination.deletingLastPathComponent(), withIntermediateDirectories: true)
    try await export(composition, to: destination)
    if !audio.isEmpty { try? nameTracks(["Mix"] + labels, in: destination) }
    let tracks: [[String: Any]] = audio.isEmpty ? [] : [["label": "Mix", "stream": 0, "adjustable": false, "peaks": []]] + labels.enumerated().map { index, label in
        ["label": label, "stream": index + 1, "adjustable": true, "peaks": audioPeaks(audio[index])]
    }
    emit("clip_saved", ["path": destination.path, "duration_seconds": range.duration.seconds, "width": width, "height": height,
        "fps": config.fps, "bitrate_kbps": config.bitrate_kbps, "size_bytes": fileSize(destination), "reason": reason,
        "created_at": stamp, "ended_at_ms": endedAt, "audio_tracks": tracks])
}

func audioPeaks(_ track: AVAssetTrack) -> [UInt8] {
    guard let asset = track.asset, let reader = try? AVAssetReader(asset: asset) else { return [] }
    let output = AVAssetReaderTrackOutput(track: track, outputSettings: [AVFormatIDKey: kAudioFormatLinearPCM,
        AVLinearPCMIsFloatKey: true, AVLinearPCMBitDepthKey: 32, AVLinearPCMIsNonInterleaved: false,
        AVSampleRateKey: 48000, AVNumberOfChannelsKey: 2])
    reader.add(output); guard reader.startReading() else { return [] }
    var peaks: [UInt8] = [], peak: Float = 0, count = 0
    while let sample = output.copyNextSampleBuffer(), let data = CMSampleBufferGetDataBuffer(sample) {
        var bytes = [UInt8](repeating: 0, count: CMBlockBufferGetDataLength(data))
        CMBlockBufferCopyDataBytes(data, atOffset: 0, dataLength: bytes.count, destination: &bytes)
        bytes.withUnsafeBytes { raw in
            for value in raw.bindMemory(to: Float.self) {
                if value.isFinite { peak = max(peak, min(1, abs(value))) }; count += 1
                if count == 1920 { peaks.append(UInt8(min(255, peak * 255))); peak = 0; count = 0 }
            }
        }
    }
    if count > 0 { peaks.append(UInt8(min(255, peak * 255))) }
    return peaks
}

@available(macOS 15.0, *)
func editMedia(_ message: [String: Any], announce: Bool = true) async throws {
    guard let source = message["source"] as? String else { throw failure("The clip source is missing.") }
    let asset = AVURLAsset(url: URL(fileURLWithPath: source))
    defer { withExtendedLifetime(asset) {} }
    let audio = try await asset.loadTracks(withMediaType: .audio)
    let assetDuration = try await asset.load(.duration)
    let duration = assetDuration.seconds
    guard duration.isFinite, duration > 0 else { throw failure("The clip has no readable duration.") }
    if message["type"] as? String == "prepare_audio_preview" {
        let dir = FileManager.default.temporaryDirectory.appendingPathComponent("nrc-clip-preview")
        try? FileManager.default.removeItem(at: dir)
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        var tracks: [[String: Any]] = []
        let labels = trackLabels(audio, in: URL(fileURLWithPath: source))
        for (index, track) in audio.enumerated() {
            let composition = AVMutableComposition()
            _ = try await addTrack(track, to: composition, range: CMTimeRange(start: .zero, duration: assetDuration))
            let destination = dir.appendingPathComponent("\(UUID().uuidString)-\(index).m4a")
            try await export(composition, to: destination, preset: AVAssetExportPresetAppleM4A)
            tracks.append(["stream": index, "label": labels[index], "path": destination.path,
                           "adjustable": labels[index] != "Mix", "peaks": audioPeaks(track)])
        }
        emit("audio_preview_ready", ["source": source, "tracks": tracks]); return
    }
    guard let path = message["destination"] as? String else { throw failure("The export destination is missing.") }
    let destination = URL(fileURLWithPath: path)
    let render = message["type"] as? String == "export_vertical"
    let start = max(0, message.number("start_seconds") ?? 0), end = min(duration, message.number("end_seconds") ?? duration)
    guard end - start >= 0.5 else { throw failure("A trimmed clip has to be at least 0.5 seconds long.") }
    let timeline = Timeline(start: start, end: end, removed: render ? spans(message["removed"]) : [],
                            speeds: render ? speedSpans(message["speeds"]) : [])
    let pictureStart = min(max(message.number("video_start_seconds") ?? start, start), end)
    let pictureEnd = max(min(max(message.number("video_end_seconds") ?? end, start), end), pictureStart)
    let composition = AVMutableComposition()
    guard let sourceVideo = (try await asset.loadTracks(withMediaType: .video)).first,
          let video = composition.addMutableTrack(withMediaType: .video, preferredTrackID: kCMPersistentTrackID_Invalid)
    else { throw failure("The clip has no video track.") }
    let pieces = timeline.kept(pictureStart, pictureEnd)
    for piece in pieces {
        try await place(sourceVideo, into: video, from: piece.from, to: piece.to, at: timeline.out(piece.from), rate: piece.rate)
    }
    guard !video.segments.isEmpty else { throw failure("No frames fall inside the trimmed range.") }
    let temp = try temporaryDirectory(); defer { try? FileManager.default.removeItem(at: temp) }
    let meetings = render ? joins(message["transitions"], timeline: timeline).filter { $0.from > pictureStart && $0.to < pictureEnd } : []
    var sound = Sound()
    defer { withExtendedLifetime(sound.asset) {} }
    if render, let music = message["music"] as? [String: Any] {
        sound.asset = try await score(music, under: audio, levels: trackLevels(message["levels"]), muted: message["muted"],
                                      timeline: timeline, joins: meetings, into: composition, temp: temp)
    } else if !audio.isEmpty {
        sound = try await soundtrack(audio, levels: trackLevels(message["levels"]), muted: render ? message["muted"] : nil,
                                     timeline: timeline, joins: meetings, into: composition, temp: temp)
    }
    let fades = Fades(opening: render ? message.number("fade_in_seconds") ?? 0 : 0,
                      closing: render ? message.number("fade_out_seconds") ?? 0 : 0, length: timeline.out(end))
    let sourceTransform = try await sourceVideo.load(.preferredTransform)
    video.preferredTransform = sourceTransform
    var videoComposition: AVMutableVideoComposition?
    var width = 0, height = 0
    if render {
        let sourceBounds = CGRect(origin: .zero, size: try await sourceVideo.load(.naturalSize)).applying(sourceTransform)
        let sourceWidth = Int(sourceBounds.width), sourceHeight = Int(sourceBounds.height)
        let wanted = shapeRatio(message["shape"] as? String)
        let ratio = wanted ?? (sourceWidth, sourceHeight)
        let backdrop = message["backdrop"] as? Bool == true && wanted != nil
            ? Backdrop(width: sourceWidth, height: sourceHeight, ratio: ratio) : nil
        let crop = focusedCrop(width: sourceWidth, height: sourceHeight, ratio: ratio,
                               focus: (message.number("focus_x") ?? 0.5, message.number("focus_y") ?? 0.5))
        guard crop.width > 0, crop.height > 0 else { throw failure("The video is too small for a \(ratio.0):\(ratio.1) crop.") }
        width = backdrop?.width ?? crop.width; height = backdrop?.height ?? crop.height
        let fps = try await sourceVideo.load(.nominalFrameRate)
        for overlay in message["overlays"] as? [[String: Any]] ?? [] where overlay["kind"] as? String == "sticker" {
            guard let path = overlay["image"] as? String, let picture = sticker(at: path),
                  overlay["motion"] == nil || Motion(overlay["motion"])?.fits(picture) == true else {
                throw CaptureFailure(code: "media_unreadable", message: "A sticker could not be opened.")
            }
        }
        let painter = Painter(overlays: message["overlays"], blanked: spans(message["blanked"]),
                              width: Int(sourceBounds.width), height: Int(sourceBounds.height),
                              begun: { from in timeline.out(max(from, pictureStart)) })
        let zooms = zoomSpans(message["zooms"])
        let looks = Looks(message["effects"], width: sourceWidth, height: sourceHeight)
        let partner = Partner(asset: asset, track: sourceVideo, size: try await sourceVideo.load(.naturalSize), bounds: sourceBounds,
                              transform: sourceTransform, fps: Double(fps))
        let whole = CGRect(x: 0, y: 0, width: sourceWidth, height: sourceHeight)
        let frame = CGRect(x: crop.left, y: Int(sourceBounds.height) - crop.top - crop.height, width: crop.width, height: crop.height)
        let black = CIImage(color: .black).cropped(to: CGRect(x: 0, y: 0, width: width, height: height))
        let room = backdrop == nil ? frame : whole
        let centre = CGPoint(x: room.midX / whole.width, y: 1 - room.midY / whole.height)
        let compose = { (source: CIImage, at: Double, shown: Double, closer: Window?) -> CIImage in
            var window = zoomWindow(zooms, at: at)
            for inner in [looks.shake(at), closer] { window = inner?.within(window) ?? window }
            var image = source
            if looks.any(at) {
                let bare = painter.uncovered(source, at: at)
                image = looks.apply(looks.tears(at) ? painter.layered(bare, at: at, shown: shown, hiding: true) : bare, at: at,
                                    visible: window.map { shownPart(room, through: $0, in: whole) } ?? room)
                image = painter.layered(image, at: at, shown: shown)
            } else {
                image = painter.paint(source, at: at, shown: shown)
            }
            return magnified(image, through: window, width: Double(sourceWidth), height: Double(sourceHeight))
        }
        let vc = try await AVMutableVideoComposition.videoComposition(with: composition) { request in
            let at = request.compositionTime.seconds
            guard let piece = pieces.first(where: { at >= timeline.out($0.from) && at < timeline.out($0.from) + ($0.to - $0.from) / $0.rate }) else {
                return request.finish(with: black, context: nil)
            }
            let sourceTime = piece.from + (at - timeline.out(piece.from)) * piece.rate
            var painted: CIImage
            if let join = meetings.first(where: { $0.along(at) != nil }), let along = join.along(at) {
                if join.needsBoth {
                    let (side, time) = join.partner(along)
                    let other: CIImage
                    do { other = try partner.image(join, side, at: time) } catch { return request.finish(with: error) }
                    let mine = compose(request.sourceImage, sourceTime, at, join.window(side == .before ? .after : .before, along: along, centre: centre))
                    let theirs = compose(other, join.edge(side), at, join.window(side, along: along, centre: centre))
                    painted = join.blended(side == .before ? theirs : mine, side == .before ? mine : theirs, along: along, room: room, frame: whole)
                } else {
                    painted = join.covered(compose(request.sourceImage, sourceTime, at, nil), along: along)
                }
            } else {
                painted = compose(request.sourceImage, sourceTime, at, nil)
            }
            let framed = backdrop?.compose(painted)
                ?? painted.cropped(to: frame).transformed(by: CGAffineTransform(translationX: -frame.minX, y: -frame.minY))
            request.finish(with: fades.dim(framed, at: at), context: nil)
        }
        vc.renderSize = CGSize(width: width, height: height)
        vc.frameDuration = CMTime(value: 1, timescale: CMTimeScale(fps.isFinite && fps >= 1 ? fps.rounded() : 60))
        videoComposition = vc
    }
    let apart = render && message["keep_tracks"] as? Bool == true && message.number("max_bytes") == nil && audio.count > 1
    let finished = apart ? temp.appendingPathComponent("finished.mp4") : destination
    try await export(composition, to: finished, preset: render ? AVAssetExportPresetHighestQuality : AVAssetExportPresetPassthrough,
        mix: fades.mix(composition, swells: sound.swells), video: videoComposition, limit: render ? message.number("max_bytes").map { Int64($0) } : nil,
        progress: render && announce ? (source: source, destination: path) : nil)
    if apart {
        try await keepTracks(audio, names: trackLabels(audio, in: URL(fileURLWithPath: source)), levels: trackLevels(message["levels"]),
                             muted: message["muted"], music: message["music"] as? [String: Any], timeline: timeline, joins: meetings, fades: fades,
                             beside: finished, to: destination, temp: temp)
    }
    guard announce else { return }
    var result: [String: Any] = ["path": path, "source": source, "duration_seconds": composition.duration.seconds, "size_bytes": fileSize(destination)]
    if render { result["width"] = width; result["height"] = height } else { result["start_seconds"] = start; result["end_seconds"] = end }
    emit(render ? "clip_exported" : "clip_trimmed", result)
}

extension Double {
    var finite: Double? { isFinite ? self : nil }
}

extension Dictionary where Key == String, Value == Any {
    func number(_ key: String) -> Double? { (self[key] as? NSNumber)?.doubleValue.finite }
}

struct Span { var from: Double, to: Double }

func spans(_ value: Any?, stream: Int? = nil) -> [Span] {
    (value as? [[String: Any]] ?? []).compactMap { span in
        if let stream, (span["stream"] as? NSNumber)?.intValue != stream { return nil }
        guard let from = span.number("startSeconds"), let to = span.number("endSeconds"), to > from else { return nil }
        return Span(from: from, to: to)
    }
}

func merged(_ spans: [Span]) -> [Span] {
    var result: [Span] = []
    for span in spans.filter({ $0.to > $0.from }).sorted(by: { $0.from < $1.from }) {
        if let last = result.last, span.from <= last.to { result[result.count - 1].to = max(last.to, span.to) } else { result.append(span) }
    }
    return result
}

struct Piece { let from: Double, to: Double, rate: Double }

func speedSpans(_ value: Any?) -> [Piece] {
    (value as? [[String: Any]] ?? []).compactMap { speed -> Piece? in
        guard let from = speed.number("startSeconds"), let to = speed.number("endSeconds"), to > from,
              let rate = speed.number("rate"), rate > 0, rate != 1 else { return nil }
        return Piece(from: from, to: to, rate: min(2, max(0.25, rate)))
    }
}

struct Timeline {
    let start: Double, end: Double, gaps: [Span], speeds: [Piece]

    init(start: Double, end: Double, removed: [Span], speeds: [Piece]) {
        self.start = start; self.end = end
        gaps = merged(removed.map { Span(from: max($0.from, start), to: min($0.to, end)) })
        var bends: [Piece] = [], cursor = start
        for speed in speeds.sorted(by: { $0.from < $1.from }) {
            let from = max(speed.from, cursor), to = min(speed.to, end)
            guard to > from else { continue }
            bends.append(Piece(from: from, to: to, rate: speed.rate))
            cursor = to
        }
        self.speeds = bends
    }

    func out(_ time: Double) -> Double {
        var result = squeezed(time)
        for speed in speeds where speed.from < time {
            let length = squeezed(min(speed.to, time)) - squeezed(speed.from)
            result += length * (1 / speed.rate - 1)
        }
        return result
    }

    private func squeezed(_ time: Double) -> Double {
        var removed = 0.0
        for gap in gaps {
            if time < gap.from { break }
            if time < gap.to { return gap.from - removed - start }
            removed += gap.to - gap.from
        }
        return time - removed - start
    }

    func kept(_ from: Double, _ to: Double) -> [Piece] {
        var result: [Piece] = []
        for span in spansKept(from, to) {
            var cursor = span.from
            for speed in speeds where speed.to > cursor && speed.from < span.to {
                let first = max(speed.from, cursor), last = min(speed.to, span.to)
                if first > cursor { result.append(Piece(from: cursor, to: first, rate: 1)) }
                result.append(Piece(from: first, to: last, rate: speed.rate))
                cursor = last
            }
            if span.to > cursor { result.append(Piece(from: cursor, to: span.to, rate: 1)) }
        }
        return result
    }

    func rate(_ time: Double) -> Double { speeds.first { time >= $0.from && time < $0.to }?.rate ?? 1 }

    func spansKept(_ from: Double, _ to: Double) -> [Span] {
        var pieces: [Span] = [], cursor = from
        for gap in gaps where gap.to > cursor && gap.from < to {
            if gap.from > cursor { pieces.append(Span(from: cursor, to: gap.from)) }
            cursor = gap.to
        }
        if to > cursor { pieces.append(Span(from: cursor, to: to)) }
        return pieces
    }
}

struct Zoom {
    static let strongest = 4.0, ease = 0.3
    let from: Double, to: Double, factor: Double, focusX: Double, focusY: Double

    func window(_ time: Double) -> Window {
        let ease = min(Zoom.ease, (to - from) / 2)
        let along = min(1, max(0, min(time - from, to - time) / ease))
        let eased = along * along * (3 - 2 * along)
        let size = 1 / (1 + (factor - 1) * eased)
        return Window(left: focusX * (1 - size), top: focusY * (1 - size), size: size)
    }
}

func zoomSpans(_ value: Any?) -> [Zoom] {
    (value as? [[String: Any]] ?? []).compactMap { zoom -> Zoom? in
        guard let from = zoom.number("startSeconds"), let to = zoom.number("endSeconds"), to > from,
              let factor = zoom.number("factor"), factor > 1 else { return nil }
        return Zoom(from: from, to: to, factor: min(Zoom.strongest, factor),
                    focusX: min(1, max(0, zoom.number("focusX") ?? 0.5)), focusY: min(1, max(0, zoom.number("focusY") ?? 0.5)))
    }
}

func zoomWindow(_ zooms: [Zoom], at time: Double) -> Window? {
    zooms.first { time >= $0.from && time < $0.to }?.window(time)
}

func shownPart(_ room: CGRect, through window: Window, in whole: CGRect) -> CGRect {
    let size = CGFloat(window.size)
    return CGRect(x: CGFloat(window.left) * whole.width + size * room.minX,
                  y: CGFloat(1 - window.top - window.size) * whole.height + size * room.minY,
                  width: size * room.width, height: size * room.height)
}

func magnified(_ image: CIImage, through window: Window?, width: Double, height: Double) -> CIImage {
    guard let window = window, window.size < 1 else { return image }
    let left = window.left * width, bottom = (1 - window.top - window.size) * height
    return image.clampedToExtent()
        .transformed(by: CGAffineTransform(translationX: CGFloat(-left), y: CGFloat(-bottom)))
        .transformed(by: CGAffineTransform(scaleX: CGFloat(1 / window.size), y: CGFloat(1 / window.size)))
        .cropped(to: CGRect(x: 0, y: 0, width: width, height: height))
}

struct Fades {
    static let longest = 3.0
    let opening: Double, closing: Double, length: Double

    init(opening: Double, closing: Double, length: Double) {
        let first = min(Fades.longest, max(0, opening)), last = min(Fades.longest, max(0, closing))
        let shrink = first + last > length ? max(0, length) / (first + last) : 1
        self.opening = first * shrink; self.closing = last * shrink; self.length = length
    }

    func level(_ time: Double) -> Double {
        let rise = opening > 0 ? min(1, max(0, time / opening)) : 1
        let fall = closing > 0 ? min(1, max(0, (length - time) / closing)) : 1
        return min(rise, fall)
    }

    func dim(_ image: CIImage, at time: Double) -> CIImage {
        let level = self.level(time)
        guard level < 1 else { return image }
        let gain = CGFloat(pow(level, 2.2))
        return image.applyingFilter("CIColorMatrix", parameters: [
            "inputRVector": CIVector(x: gain, y: 0, z: 0, w: 0),
            "inputGVector": CIVector(x: 0, y: gain, z: 0, w: 0),
            "inputBVector": CIVector(x: 0, y: 0, z: gain, w: 0),
        ])
    }

    func mix(_ composition: AVMutableComposition, swells: [CMPersistentTrackID: Swell]) -> AVAudioMix? {
        if !swells.isEmpty {
            let mix = AVMutableAudioMix()
            let faded = Swell(points: [opening, length - closing]) { self.level($0) }
            mix.inputParameters = composition.tracks(withMediaType: .audio).map { track -> AVAudioMixInputParameters in
                let input = AVMutableAudioMixInputParameters(track: track)
                (swells[track.trackID].map { faded.times($0) } ?? faded).apply(to: input, until: length)
                return input
            }
            return mix
        }
        guard opening > 0 || closing > 0 else { return nil }
        let mix = AVMutableAudioMix()
        mix.inputParameters = composition.tracks(withMediaType: .audio).map { track -> AVAudioMixInputParameters in
            let input = AVMutableAudioMixInputParameters(track: track)
            let ramp = { (from: Double, to: Double, start: Float, finish: Float) in
                guard to > from else { return }
                input.setVolumeRamp(fromStartVolume: start, toEndVolume: finish, timeRange: CMTimeRange(start: seconds(from), end: seconds(to)))
            }
            ramp(0, opening, 0, 1)
            ramp(opening, length - closing, 1, 1)
            ramp(length - closing, length, 1, 0)
            return input
        }
        return mix
    }
}

struct Level {
    let stream: Int, volume: Int, offset: Double, from: Double?, to: Double?
    var gain: Float { Float(min(200, max(0, volume))) / 100 }
    var changesAnything: Bool { volume != 100 || offset != 0 || from != nil || to != nil }
}

func trackLevels(_ value: Any?) -> [Level] {
    (value as? [[String: Any]] ?? []).compactMap { level in
        guard let stream = (level["stream"] as? NSNumber)?.intValue, let volume = (level["volume"] as? NSNumber)?.intValue else { return nil }
        return Level(stream: stream, volume: volume, offset: level.number("offsetSeconds") ?? 0,
                     from: level.number("startSeconds"), to: level.number("endSeconds"))
    }
}

func shapeRatio(_ shape: String?) -> (Int, Int)? {
    switch shape {
    case "original": return nil
    case "square": return (1, 1)
    case "wide": return (21, 9)
    default: return (9, 16)
    }
}

func focusedCrop(width: Int, height: Int, ratio: (Int, Int), focus: (Double, Double)) -> (left: Int, top: Int, width: Int, height: Int) {
    let (across, down) = ratio
    let before = { (spare: Int, focus: Double) in Int(Double(spare) * min(1, max(0, focus))) & ~1 }
    guard across > 0, down > 0 else { return (0, 0, 0, 0) }
    if (height * across / down) & ~1 >= width {
        let keepWidth = width & ~1
        let keepHeight = min(keepWidth * down / across, height) & ~1
        return (0, before(height - keepHeight, focus.1), keepWidth, keepHeight)
    }
    let keepHeight = height & ~1
    let keepWidth = (keepHeight * across / down) & ~1
    return (before(width - keepWidth, focus.0), 0, keepWidth, keepHeight)
}

struct Backdrop {
    let width: Int, height: Int
    private let source: CGSize, inner: CGRect, cover: CGRect

    init?(width sourceWidth: Int, height sourceHeight: Int, ratio: (Int, Int)) {
        let (across, down) = ratio
        guard sourceWidth > 1, sourceHeight > 1, across > 0, down > 0 else { return nil }
        let short = min(sourceWidth, sourceHeight)
        width = (across >= down ? short * across / down : short) & ~1
        height = (across >= down ? short : short * down / across) & ~1
        guard width > 0, height > 0 else { return nil }
        source = CGSize(width: sourceWidth, height: sourceHeight)
        let target = CGSize(width: width, height: height)
        let fit = min(target.width / source.width, target.height / source.height)
        let fill = max(target.width / source.width, target.height / source.height)
        inner = Backdrop.centred(CGSize(width: source.width * fit, height: source.height * fit), in: target)
        cover = Backdrop.centred(CGSize(width: target.width / fill, height: target.height / fill), in: source)
    }

    private static func centred(_ size: CGSize, in room: CGSize) -> CGRect {
        CGRect(x: (room.width - size.width) / 2, y: (room.height - size.height) / 2, width: size.width, height: size.height)
    }

    func compose(_ picture: CIImage) -> CIImage {
        let target = CGRect(x: 0, y: 0, width: width, height: height)
        let fill = target.width / cover.width, fit = inner.width / source.width
        let behind = picture.cropped(to: cover)
            .transformed(by: CGAffineTransform(translationX: -cover.minX, y: -cover.minY))
            .transformed(by: CGAffineTransform(scaleX: fill, y: target.height / cover.height))
            .clampedToExtent()
            .applyingFilter("CIGaussianBlur", parameters: [kCIInputRadiusKey: Double(min(width, height)) * 0.04])
            .cropped(to: target)
        return picture.transformed(by: CGAffineTransform(scaleX: fit, y: inner.height / source.height))
            .transformed(by: CGAffineTransform(translationX: inner.minX, y: inner.minY))
            .composited(over: behind)
            .cropped(to: target)
    }
}

@available(macOS 15.0, *)
func place(_ track: AVAssetTrack, into target: AVMutableCompositionTrack, from: Double, to: Double, at: Double,
           rate: Double) async throws {
    let wanted = CMTimeRange(start: seconds(from), end: seconds(to))
    let range = CMTimeRangeGetIntersection(wanted, otherRange: try await track.load(.timeRange))
    guard range.duration > .zero else { return }
    var when = seconds(at) + CMTimeMultiplyByFloat64(range.start - wanted.start, multiplier: 1 / rate)
    let tail = target.timeRange.end
    if !target.segments.isEmpty, abs((when - tail).seconds) < 0.001 { when = tail }
    do { try target.insertTimeRange(range, of: track, at: when) }
    catch { throw failure("Could not insert a clip track: \(error.localizedDescription)") }
    if rate != 1 {
        target.scaleTimeRange(CMTimeRange(start: when, duration: range.duration),
                              toDuration: CMTimeMultiplyByFloat64(range.duration, multiplier: 1 / rate))
    }
}

func hush(_ input: AVMutableAudioMixInputParameters, gain: Float, spans: [Span], until end: Double) {
    let ramp = { (from: Double, to: Double, start: Float, finish: Float) in
        guard to > from else { return }
        input.setVolumeRamp(fromStartVolume: start, toEndVolume: finish, timeRange: CMTimeRange(start: seconds(from), end: seconds(to)))
    }
    var cursor = 0.0
    for span in spans where span.to > cursor {
        let from = max(span.from, cursor), fade = min(0.005, (span.to - from) / 2)
        ramp(cursor, from, gain, gain)
        ramp(from, from + fade, gain, 0)
        ramp(from + fade, span.to - fade, 0, 0)
        ramp(span.to - fade, span.to, 0, gain)
        cursor = span.to
    }
    ramp(cursor, max(cursor, end), gain, gain)
}

@available(macOS 15.0, *)
func voice(_ source: AVAssetTrack, stream: Int, levels: [Level], muted: Any?, timeline: Timeline, joins: [Join],
           into mixing: AVMutableComposition) async throws -> [AVMutableAudioMixInputParameters] {
    let level = levels.first { $0.stream == stream }
    let gain = level?.gain ?? 1
    guard gain > 0, let track = mixing.addMutableTrack(withMediaType: .audio, preferredTrackID: kCMPersistentTrackID_Invalid) else { return [] }
    let offset = level?.offset ?? 0
    let from = max(level?.from ?? timeline.start, timeline.start), to = min(level?.to ?? timeline.end, timeline.end)
    for piece in timeline.kept(from, max(from, to)) {
        try await place(source, into: track, from: piece.from - offset, to: piece.to - offset, at: timeline.out(piece.from),
                        rate: piece.rate)
    }
    guard !track.segments.isEmpty else { mixing.removeTrack(track); return [] }
    let input = AVMutableAudioMixInputParameters(track: track)
    let hushes = merged(spans(muted, stream: stream).map { Span(from: timeline.out($0.from), to: timeline.out($0.to)) })
    if joins.isEmpty {
        hush(input, gain: gain, spans: hushes, until: track.timeRange.end.seconds)
    } else {
        Swell.hushed(hushes, gain: Double(gain)).times(.meeting(joins, extra: false)).apply(to: input, until: track.timeRange.end.seconds)
    }
    guard joins.contains(where: \.needsBoth),
          let extra = mixing.addMutableTrack(withMediaType: .audio, preferredTrackID: kCMPersistentTrackID_Invalid) else { return [input] }
    try await placeMeetings(source, into: extra, joins: joins, muted: spans(muted, stream: stream), offset: offset,
                            heard: Span(from: from, to: max(from, to)))
    guard !extra.segments.isEmpty else { mixing.removeTrack(extra); return [input] }
    let beside = AVMutableAudioMixInputParameters(track: extra)
    Swell.hushed([], gain: Double(gain)).times(.meeting(joins, extra: true)).apply(to: beside, until: extra.timeRange.end.seconds)
    return [input, beside]
}

@available(macOS 15.0, *)
func keepTracks(_ audio: [AVAssetTrack], names: [String], levels: [Level], muted: Any?, music: [String: Any]?,
                timeline: Timeline, joins: [Join], fades: Fades, beside finished: URL, to destination: URL, temp: URL) async throws {
    let rendered = AVURLAsset(url: finished)
    defer { withExtendedLifetime(rendered) {} }
    let whole = CMTimeRange(start: .zero, duration: try await rendered.load(.duration))
    let composition = AVMutableComposition()
    for track in try await rendered.loadTracks(withMediaType: .video) { _ = try await addTrack(track, to: composition, range: whole) }
    let mixes = try await rendered.loadTracks(withMediaType: .audio)
    for track in mixes { _ = try await addTrack(track, to: composition, range: whole) }
    var labels: [String] = mixes.map { _ in "Mix" }
    var stems: [AVAsset] = []
    defer { withExtendedLifetime(stems) {} }
    let append = { (url: URL, name: String) async throws in
        var stem = AVURLAsset(url: url)
        guard let sound = (try await stem.loadTracks(withMediaType: .audio)).first else { throw failure("A separate track has no audio.") }
        var track: AVAssetTrack = sound
        let fading = AVMutableComposition()
        _ = try await addTrack(sound, to: fading, range: whole)
        if let mix = fades.mix(fading, swells: [:]) {
            let faded = temp.appendingPathComponent("faded-\(labels.count).m4a")
            try await export(fading, to: faded, preset: AVAssetExportPresetAppleM4A, mix: mix)
            stem = AVURLAsset(url: faded)
            guard let quieter = (try await stem.loadTracks(withMediaType: .audio)).first else { throw failure("A separate track has no audio.") }
            track = quieter
        }
        stems.append(stem)
        let copy = try await addTrack(track, to: composition, range: whole)
        copy.isEnabled = false
        labels.append(name)
    }
    for stream in audio.indices.dropFirst() {
        let mixing = AVMutableComposition()
        let inputs = try await voice(audio[stream], stream: stream, levels: levels, muted: muted, timeline: timeline, joins: joins, into: mixing)
        guard !inputs.isEmpty else { continue }
        guard let bed = mixing.addMutableTrack(withMediaType: .audio, preferredTrackID: kCMPersistentTrackID_Invalid) else {
            throw failure("Could not create a media track.")
        }
        for piece in timeline.kept(timeline.start, timeline.end) {
            try await place(audio[0], into: bed, from: piece.from, to: piece.to, at: timeline.out(piece.from), rate: piece.rate)
        }
        let silent = AVMutableAudioMixInputParameters(track: bed)
        silent.setVolume(0, at: .zero)
        let mix = AVMutableAudioMix()
        mix.inputParameters = bed.segments.isEmpty ? inputs : inputs + [silent]
        if bed.segments.isEmpty { mixing.removeTrack(bed) }
        let url = temp.appendingPathComponent("track-\(stream).m4a")
        try await export(mixing, to: url, preset: AVAssetExportPresetAppleM4A, mix: mix)
        try await append(url, names[stream])
    }
    if let music {
        let alone = temp.appendingPathComponent("music", isDirectory: true)
        try FileManager.default.createDirectory(at: alone, withIntermediateDirectories: true)
        if try await score(music, under: [], levels: [], muted: nil, timeline: timeline, joins: [], into: AVMutableComposition(), temp: alone) != nil {
            try await append(alone.appendingPathComponent("score.m4a"), "Music")
        }
    }
    try await export(composition, to: destination)
    try? nameTracks(labels, in: destination)
}

@available(macOS 15.0, *)
func soundtrack(_ audio: [AVAssetTrack], levels: [Level], muted: Any?, timeline: Timeline, joins: [Join],
                into composition: AVMutableComposition, temp: URL) async throws -> Sound {
    let master = { () async throws -> Sound in
        guard let track = composition.addMutableTrack(withMediaType: .audio, preferredTrackID: kCMPersistentTrackID_Invalid) else {
            throw failure("Could not create a media track.")
        }
        for piece in timeline.kept(timeline.start, timeline.end) {
            try await place(audio[0], into: track, from: piece.from, to: piece.to, at: timeline.out(piece.from), rate: piece.rate)
        }
        if track.segments.isEmpty { composition.removeTrack(track); return Sound() }
        guard !joins.isEmpty else { return Sound() }
        var sound = Sound(asset: nil, swells: [track.trackID: Swell.meeting(joins, extra: false)])
        if joins.contains(where: \.needsBoth),
           let extra = composition.addMutableTrack(withMediaType: .audio, preferredTrackID: kCMPersistentTrackID_Invalid) {
            try await placeMeetings(audio[0], into: extra, joins: joins, muted: [], offset: 0, heard: Span(from: timeline.start, to: timeline.end))
            if extra.segments.isEmpty { composition.removeTrack(extra) } else { sound.swells[extra.trackID] = Swell.meeting(joins, extra: true) }
        }
        return sound
    }
    let hushed = !spans(muted).isEmpty
    guard hushed || levels.contains(where: \.changesAnything) else { return try await master() }
    let stems: [(stream: Int, track: AVAssetTrack)] = audio.count > 1
        ? audio.indices.dropFirst().map { ($0, audio[$0]) }
        : (spans(muted, stream: 0).isEmpty ? [] : [(0, audio[0])])
    guard !stems.isEmpty else { return try await master() }
    let mixing = AVMutableComposition()
    var parameters: [AVMutableAudioMixInputParameters] = []
    for (stream, source) in stems {
        parameters += try await voice(source, stream: stream, levels: levels, muted: muted, timeline: timeline, joins: joins, into: mixing)
    }
    guard !parameters.isEmpty else { return Sound() }
    let mix = AVMutableAudioMix(); mix.inputParameters = parameters
    let url = temp.appendingPathComponent("mix.m4a")
    try await export(mixing, to: url, preset: AVAssetExportPresetAppleM4A, mix: mix)
    let mixed = AVURLAsset(url: url)
    guard let track = try await mixed.loadTracks(withMediaType: .audio).first,
          let target = composition.addMutableTrack(withMediaType: .audio, preferredTrackID: kCMPersistentTrackID_Invalid)
    else { throw failure("The rebuilt mix has no audio.") }
    let range = try await track.load(.timeRange)
    try target.insertTimeRange(range, of: track, at: range.start)
    return Sound(asset: mixed)
}

@available(macOS 15.0, *)
func score(_ music: [String: Any], under audio: [AVAssetTrack], levels: [Level], muted: Any?, timeline: Timeline, joins: [Join],
           into composition: AVMutableComposition, temp: URL) async throws -> AVAsset? {
    let scene = AVMutableComposition()
    let below: Sound = audio.isEmpty ? Sound()
        : try await soundtrack(audio, levels: levels, muted: muted, timeline: timeline, joins: joins, into: scene, temp: temp)
    defer { withExtendedLifetime(below.asset) {} }
    let clipTracks: [AVMutableCompositionTrack] = scene.tracks(withMediaType: .audio)

    guard let path = music["path"] as? String else { throw failure("The music has no path.") }
    let song = AVURLAsset(url: URL(fileURLWithPath: path))
    defer { withExtendedLifetime(song) {} }
    let songTracks: [AVAssetTrack]
    do { songTracks = try await song.loadTracks(withMediaType: .audio) } catch {
        throw CaptureFailure(code: "media_unreadable", message: "The music could not be opened: \(error.localizedDescription)")
    }
    guard let source: AVAssetTrack = songTracks.first else {
        throw CaptureFailure(code: "media_unreadable", message: "The music file has no sound.")
    }
    guard let track = scene.addMutableTrack(withMediaType: .audio, preferredTrackID: kCMPersistentTrackID_Invalid) else {
        throw failure("Could not create a media track.")
    }
    let length: Double = timeline.out(timeline.end)
    let from: Double = max(0, music.number("fromSeconds") ?? 0)
    try await place(source, into: track, from: from, to: from + length, at: 0, rate: 1)
    let gain: Float = Float(min(100, max(0, music.number("volume") ?? 100))) / 100
    let fade: Double = min(10, max(0, music.number("fadeSeconds") ?? 0))
    if track.segments.isEmpty { scene.removeTrack(track) }
    guard !scene.tracks(withMediaType: .audio).isEmpty else { return nil }

    let balanced = { (headroom: Float) -> AVMutableAudioMix in
        var parameters: [AVMutableAudioMixInputParameters] = clipTracks.map { clipTrack in
            let input = AVMutableAudioMixInputParameters(track: clipTrack)
            if let swell = below.swells[clipTrack.trackID] {
                Swell(points: []) { _ in Double(headroom) }.times(swell).apply(to: input, until: clipTrack.timeRange.end.seconds)
            } else {
                input.setVolume(headroom, at: .zero)
            }
            return input
        }
        if !track.segments.isEmpty {
            let input = AVMutableAudioMixInputParameters(track: track)
            let end: Double = track.timeRange.end.seconds
            let fadeFrom: Double = max(0, end - fade)
            input.setVolume(gain * headroom, at: .zero)
            if end > fadeFrom {
                input.setVolumeRamp(fromStartVolume: gain * headroom, toEndVolume: 0,
                                    timeRange: CMTimeRange(start: seconds(fadeFrom), end: seconds(end)))
            }
            parameters.append(input)
        }
        let mix = AVMutableAudioMix()
        mix.inputParameters = parameters
        return mix
    }
    let ceiling: Float = 0.89
    let peak: Float = try loudest(scene, mix: balanced(1))
    try Task.checkCancellation()
    let url = temp.appendingPathComponent("score.m4a")
    try await export(scene, to: url, preset: AVAssetExportPresetAppleM4A, mix: balanced(peak > ceiling ? ceiling / peak : 1))
    let scored = AVURLAsset(url: url)
    guard let result = try await scored.loadTracks(withMediaType: .audio).first,
          let target = composition.addMutableTrack(withMediaType: .audio, preferredTrackID: kCMPersistentTrackID_Invalid)
    else { throw failure("The mix with the music has no audio.") }
    let range = try await result.load(.timeRange)
    try target.insertTimeRange(range, of: result, at: range.start)
    return scored
}

func loudest(_ scene: AVMutableComposition, mix: AVAudioMix) throws -> Float {
    let reader = try AVAssetReader(asset: scene)
    let output = AVAssetReaderAudioMixOutput(audioTracks: scene.tracks(withMediaType: .audio), audioSettings: [
        AVFormatIDKey: kAudioFormatLinearPCM, AVLinearPCMIsFloatKey: true, AVLinearPCMBitDepthKey: 32,
        AVLinearPCMIsNonInterleaved: false, AVSampleRateKey: 48000, AVNumberOfChannelsKey: 2])
    output.audioMix = mix
    guard reader.canAdd(output) else { throw failure("The mix with the music cannot be measured.") }
    reader.add(output)
    guard reader.startReading() else { throw reader.error ?? failure("The mix with the music cannot be measured.") }
    var peak: Float = 0
    while let sample = output.copyNextSampleBuffer() {
        guard let data = CMSampleBufferGetDataBuffer(sample) else { continue }
        var bytes = [UInt8](repeating: 0, count: CMBlockBufferGetDataLength(data))
        CMBlockBufferCopyDataBytes(data, atOffset: 0, dataLength: bytes.count, destination: &bytes)
        bytes.withUnsafeBytes { raw in
            for value in raw.bindMemory(to: Float.self) where value.isFinite { peak = max(peak, abs(value)) }
        }
    }
    guard reader.status == .completed else { throw reader.error ?? failure("The mix with the music cannot be measured.") }
    return peak
}

@available(macOS 15.0, *)
func exportGif(_ message: [String: Any]) async throws {
    guard let source = message["source"] as? String, let path = message["destination"] as? String else {
        throw failure("The GIF source or destination is missing.")
    }
    let temp = try temporaryDirectory(); defer { try? FileManager.default.removeItem(at: temp) }
    var picture = URL(fileURLWithPath: source)
    if var edit = message["edit"] as? [String: Any] {
        picture = temp.appendingPathComponent("edited.mp4")
        edit["type"] = "export_vertical"; edit["source"] = source; edit["destination"] = picture.path; edit["max_bytes"] = nil
        edit["music"] = nil; edit["keep_tracks"] = nil
        try await editMedia(edit, announce: false)
    }
    let asset = AVURLAsset(url: picture)
    defer { withExtendedLifetime(asset) {} }
    let duration = try await asset.load(.duration).seconds
    guard duration.isFinite, duration > 0, let video = try await asset.loadTracks(withMediaType: .video).first else {
        throw failure("The clip has no readable video.")
    }
    let delay = 8, interval = Double(delay) / 100, budget = 1000 / delay
    let needed = max(1, Int((duration / interval).rounded(.up)))
    let count = min(needed, budget)
    let bounds = CGRect(origin: .zero, size: try await video.load(.naturalSize)).applying(try await video.load(.preferredTransform))
    let sourceWidth = max(1, Int(bounds.width)), sourceHeight = max(1, Int(bounds.height))
    let width = min(400, sourceWidth), height = sourceWidth <= 400 ? sourceHeight : max(1, sourceHeight * 400 / sourceWidth)
    let generator = AVAssetImageGenerator(asset: asset)
    generator.appliesPreferredTrackTransform = true
    generator.maximumSize = CGSize(width: width, height: height)
    generator.requestedTimeToleranceBefore = seconds(interval / 2)
    generator.requestedTimeToleranceAfter = seconds(interval / 2)
    let destination = URL(fileURLWithPath: path)
    let part = destination.appendingPathExtension("part")
    try? FileManager.default.removeItem(at: part)
    guard let gif = CGImageDestinationCreateWithURL(part as CFURL, UTType.gif.identifier as CFString, count, nil) else {
        throw failure("Could not create the GIF.")
    }
    CGImageDestinationSetProperties(gif, [kCGImagePropertyGIFDictionary: [kCGImagePropertyGIFLoopCount: 0]] as CFDictionary)
    let frame = [kCGImagePropertyGIFDictionary: [kCGImagePropertyGIFDelayTime: interval, kCGImagePropertyGIFUnclampedDelayTime: interval]] as CFDictionary
    let times = (0..<count).map { CMTime(seconds: min(Double($0) * interval, duration - 0.001), preferredTimescale: 600) }
    var written = 0
    for await result in generator.images(for: times) {
        if Task.isCancelled { try? FileManager.default.removeItem(at: part); throw CancellationError() }
        guard let image = try? result.image else { continue }
        CGImageDestinationAddImage(gif, image, frame)
        written += 1
        emit("export_progress", ["source": source, "destination": path, "done": written, "total": count])
    }
    guard written > 0 else { throw failure("The clip produced no frames to turn into a GIF.") }
    guard CGImageDestinationFinalize(gif) else { try? FileManager.default.removeItem(at: part); throw failure("Could not finish the GIF.") }
    try? FileManager.default.removeItem(at: destination)
    try FileManager.default.moveItem(at: part, to: destination)
    emit("gif_exported", ["path": path, "source": source, "width": width, "height": height, "frames": written,
                          "durationSeconds": Double(written) * interval, "sizeBytes": fileSize(destination), "truncated": needed > budget])
}
