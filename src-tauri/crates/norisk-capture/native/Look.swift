import CoreImage

struct Window {
    let left: Double, top: Double, size: Double

    func within(_ outer: Window?) -> Window {
        guard let outer = outer else { return self }
        return Window(left: outer.left + outer.size * left, top: outer.top + outer.size * top, size: outer.size * size)
    }
}

func smooth(_ along: Double) -> Double {
    let along = min(1, max(0, along))
    return along * along * (3 - 2 * along)
}

func chance(_ step: UInt32, _ salt: UInt32) -> Double {
    var mixed = step &* 374_761_393 &+ salt &* 668_265_263
    mixed = (mixed ^ (mixed >> 13)) &* 1_274_126_177
    return Double(mixed ^ (mixed >> 16)) / 4_294_967_296
}

extension CIImage {
    var coded: CIImage { applyingFilter("CILinearToSRGBToneCurve") }
    var linear: CIImage { applyingFilter("CISRGBToneCurveToLinear") }

    func moved(_ x: Double, _ y: Double = 0) -> CIImage {
        transformed(by: CGAffineTransform(translationX: CGFloat(x), y: CGFloat(y)))
    }

    func share(_ share: Double) -> CIImage {
        applyingFilter("CIColorMatrix", parameters: ["inputAVector": CIVector(x: 0, y: 0, z: 0, w: CGFloat(min(1, max(0, share))))])
    }

    func turned(_ by: Double, in frame: CGRect) -> CIImage {
        let width = Double(frame.width)
        return moved(by).composited(over: moved(by - width)).composited(over: moved(by + width)).cropped(to: frame)
    }

    func covered(_ colour: UInt32, _ share: Double) -> CIImage {
        guard share > 0 else { return self }
        return CIImage(color: ciColour(colour)).coded.cropped(to: extent).share(share).composited(over: self)
    }
}

struct Effect {
    static let ease = 0.2
    let kind: String, from: Double, to: Double, strength: Double

    func level(_ time: Double) -> Double {
        guard time >= from, time < to else { return 0 }
        if kind == "flash" {
            let left = 1 - (time - from) / (to - from)
            return strength * left * left
        }
        return strength * smooth(min(time - from, to - time) / min(Effect.ease, (to - from) / 2))
    }
}

struct Looks {
    private static let grainSide = 128, grainCell = 3.0
    let effects: [Effect]
    private let grain: CIImage?, grainRows: Double

    init(_ value: Any?, width: Int, height: Int) {
        effects = (value as? [[String: Any]] ?? []).compactMap { effect in
            guard let kind = effect["kind"] as? String, let from = effect.number("startSeconds"), let to = effect.number("endSeconds"),
                  to > from, let strength = effect.number("strength") else { return nil }
            return Effect(kind: kind, from: from, to: to, strength: min(1, max(0, strength)))
        }
        let cells = { (length: Int) -> Int in
            let across: Double = Double(length) * 1080 / Double(max(1, height)) / Looks.grainCell
            return Int(across.rounded(.up)) + Looks.grainSide
        }
        let columns = cells(width), rows = cells(height)
        grainRows = Double(rows)
        grain = effects.contains(where: { $0.kind == "film" }) ? Looks.specks(columns: columns, rows: rows) : nil
    }

    private static func specks(columns: Int, rows: Int) -> CIImage? {
        let tile = (0..<UInt32(grainSide * grainSide)).map { Int((chance($0, 77) * 255 - 127).rounded(.down)) }
        var pixels = [UInt8](repeating: 0, count: columns * rows * 4)
        for row in 0..<rows {
            for column in 0..<columns {
                let speck = tile[row % grainSide * grainSide + column % grainSide], at = (row * columns + column) * 4
                let cover = UInt8(min(255, abs(speck) * 255 / 127))
                if speck > 0 { for channel in 0..<3 { pixels[at + channel] = cover } }
                pixels[at + 3] = cover
            }
        }
        guard let space = CGColorSpace(name: CGColorSpace.sRGB), let provider = CGDataProvider(data: Data(pixels) as CFData),
              let image = CGImage(width: columns, height: rows, bitsPerComponent: 8, bitsPerPixel: 32, bytesPerRow: columns * 4, space: space,
                                  bitmapInfo: CGBitmapInfo(rawValue: CGImageAlphaInfo.premultipliedLast.rawValue), provider: provider,
                                  decode: nil, shouldInterpolate: false, intent: .defaultIntent)
        else { return nil }
        return CIImage(cgImage: image)
    }

    private func strongest(_ kind: String, _ time: Double) -> Double {
        effects.reduce(0) { $1.kind == kind ? max($0, $1.level(time)) : $0 }
    }

    private func step(_ time: Double, _ rate: Double) -> UInt32 { UInt32(max(0, time) * rate + 1e-6) }

    func any(_ time: Double) -> Bool { effects.contains { $0.kind != "shake" && $0.level(time) > 0 } }

    func tears(_ time: Double) -> Bool { strongest("glitch", time) > 0 }

    func shake(_ time: Double) -> Window? {
        let level = strongest("shake", time)
        guard level > 0 else { return nil }
        let reach = 0.035 * level
        let wave = { (speed: Double, start: Double) -> Double in sin(2 * Double.pi * speed * time + start) }
        let across: Double = 0.6 * wave(7.3, 0) + 0.4 * wave(11.7, 1.3)
        let down: Double = 0.6 * wave(8.9, 2.1) + 0.4 * wave(12.7, 0.4)
        return Window(left: reach * (1 + across), top: reach * (1 + down), size: 1 - 2 * reach)
    }

    func apply(_ source: CIImage, at time: Double, visible: CGRect) -> CIImage {
        let frame = source.extent
        var image = toned(torn(source.coded, at: time, frame: frame), at: time)
        let film = strongest("film", time)
        if film > 0 { image = aged(image, film, step: step(time, 12), frame: frame) }
        let dark = strongest("vignette", time)
        if dark > 0 { image = darkened(image, dark, visible: visible, frame: frame) }
        return image.covered(0xffffff, strongest("flash", time)).linear
    }

    private func torn(_ source: CIImage, at time: Double, frame: CGRect) -> CIImage {
        let level = strongest("glitch", time)
        guard level > 0 else { return source }
        let width = Double(frame.width), height = Double(frame.height)
        let even = { (value: Double) -> Double in (value / 2).rounded() * 2 }
        let step = self.step(time, 10)
        let quiet = chance(step, 9) < 0.3
        let force: Double = quiet ? 0.3 : 0.4 + 0.6 * chance(step, 1)
        let size: Double = 0.012 * level * force
        var image = source
        for band in 0..<UInt32(quiet ? 0 : 4) {
            let salt: UInt32 = 10 + band * 3
            let top: Double = min(height, even(0.9 * chance(step, salt) * height))
            let share: Double = 0.02 + 0.08 * chance(step, salt + 1)
            let tall: Double = min(height - top, even(share * height))
            guard tall > 0 else { continue }
            let aside: Double = chance(step, salt + 2) - 0.5
            let shift: Double = even(0.16 * level * aside * width)
            let area = CGRect(x: 0, y: height - top - tall, width: width, height: tall)
            image = image.cropped(to: area).turned(shift, in: area).composited(over: image)
        }
        let way: Double = chance(step, 2) < 0.5 ? -size : size
        let split: Double = (way * width).rounded()
        let none = CIVector(x: 0, y: 0, z: 0, w: 0)
        let axes = [CIVector(x: 1, y: 0, z: 0, w: 0), CIVector(x: 0, y: 1, z: 0, w: 0), CIVector(x: 0, y: 0, z: 1, w: 0)]
        let only = { (picture: CIImage, channel: Int) -> CIImage in
            picture.applyingFilter("CIColorMatrix", parameters: [
                "inputRVector": channel == 0 ? axes[0] : none,
                "inputGVector": channel == 1 ? axes[1] : none,
                "inputBVector": channel == 2 ? axes[2] : none,
            ])
        }
        let red = only(image.turned(split, in: frame), 0), green = only(image, 1), blue = only(image.turned(-split, in: frame), 2)
        return red.applyingFilter("CIMaximumCompositing", parameters: [kCIInputBackgroundImageKey: green])
            .applyingFilter("CIMaximumCompositing", parameters: [kCIInputBackgroundImageKey: blue])
            .cropped(to: frame)
    }

    private func toned(_ image: CIImage, at time: Double) -> CIImage {
        let mono = strongest("mono", time), vivid = strongest("vivid", time), warm = strongest("warm", time)
        let cold = strongest("cold", time), film = strongest("film", time)
        guard mono > 0 || vivid > 0 || warm > 0 || cold > 0 || film > 0 else { return image }
        let gain = { (amount: Double, level: Double) -> Double in 1 + amount * level }
        let colour: Double = gain(-1, mono) * gain(0.9, vivid) * gain(-0.8, film)
        let contrast: Double = gain(0.18, vivid) * gain(0.1, warm) * gain(0.1, cold) * gain(0.1, film)
        let part = { (weight: Double, own: Bool) -> CGFloat in
            let kept: Double = own ? colour : 0
            return CGFloat(contrast * (weight * (1 - colour) + kept))
        }
        let row = { (channel: Int) -> CIVector in
            CIVector(x: part(0.2126, channel == 0), y: part(0.7152, channel == 1), z: part(0.0722, channel == 2), w: 0)
        }
        let bias = CGFloat(0.5 * (1 - contrast))
        return image.applyingFilter("CIColorMatrix", parameters: [
            "inputRVector": row(0), "inputGVector": row(1), "inputBVector": row(2), "inputBiasVector": CIVector(x: bias, y: bias, z: bias, w: 0),
        ])
        .applyingFilter("CIColorClamp")
        .covered(0xff8c28, 0.24 * warm)
        .covered(0x2878ff, 0.24 * cold)
        .covered(0xbe8c46, 0.28 * film)
        .covered(0x000000, film > 0 ? 0.14 * film * chance(step(time, 12), 5) : 0)
    }

    private func aged(_ image: CIImage, _ level: Double, step: UInt32, frame: CGRect) -> CIImage {
        let unit = Double(frame.height) / 1080
        let cell = Looks.grainCell * unit
        let start = { (salt: UInt32) -> Double in (chance(step, salt) * Double(Looks.grainSide)).rounded(.down) }
        var result = image
        if let grain = grain {
            result = grain.samplingNearest()
                .transformed(by: CGAffineTransform(scaleX: CGFloat(cell), y: CGFloat(cell)))
                .moved(-start(1) * cell, Double(frame.height) + start(2) * cell - grainRows * cell)
                .cropped(to: frame)
                .share(0.22 * level)
                .composited(over: result)
        }
        if chance(step, 3) < 0.35 {
            let line = CGRect(x: (chance(step, 4) * Double(frame.width)).rounded(.down), y: 0, width: max(1, (2 * unit).rounded()), height: Double(frame.height))
            result = CIImage(color: ciColour(0xffffff)).cropped(to: line).share(0.35 * level).composited(over: result).cropped(to: frame)
        }
        return result
    }

    private func darkened(_ image: CIImage, _ level: Double, visible: CGRect, frame: CGRect) -> CIImage {
        let radius = 1000.0
        guard let gradient = CIFilter(name: "CIRadialGradient", parameters: [
            kCIInputCenterKey: CIVector(x: 0, y: 0), "inputRadius0": 0.45 * radius, "inputRadius1": radius,
            "inputColor0": CIColor(red: 0, green: 0, blue: 0, alpha: 0), "inputColor1": CIColor(red: 0, green: 0, blue: 0, alpha: CGFloat(0.85 * level)),
        ])?.outputImage else { return image }
        let stretch = 2.0.squareRoot() / 2 / radius
        return gradient
            .transformed(by: CGAffineTransform(scaleX: visible.width * CGFloat(stretch), y: visible.height * CGFloat(stretch)))
            .moved(Double(visible.midX), Double(visible.midY))
            .cropped(to: frame)
            .composited(over: image)
    }
}
