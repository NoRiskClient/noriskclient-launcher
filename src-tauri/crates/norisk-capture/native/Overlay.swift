import AVFoundation
import CoreImage
import CoreText
import ImageIO

private var overlayFont: CTFont?

@_cdecl("nrc_set_overlay_font")
func setOverlayFont(_ bytes: UnsafePointer<UInt8>, _ length: Int) {
    guard let descriptor = CTFontManagerCreateFontDescriptorFromData(Data(bytes: bytes, count: length) as CFData) else { return }
    overlayFont = CTFontCreateWithFontDescriptor(descriptor, 1, nil)
}

private var textPainter: (@convention(c) (UnsafePointer<CChar>?, Int, Int, UnsafeMutablePointer<Int64>?) -> UnsafeMutablePointer<UInt8>?)?
private var textFree: (@convention(c) (UnsafeMutablePointer<UInt8>?, Int) -> Void)?

@_cdecl("nrc_set_text_painter")
func setTextPainter(_ paint: @escaping @convention(c) (UnsafePointer<CChar>?, Int, Int, UnsafeMutablePointer<Int64>?) -> UnsafeMutablePointer<UInt8>?,
                    _ free: @escaping @convention(c) (UnsafeMutablePointer<UInt8>?, Int) -> Void) {
    textPainter = paint; textFree = free
}

private let sRGB = CGColorSpace(name: CGColorSpace.sRGB)!

struct PixelRect { let left: Int, top: Int, width: Int, height: Int }

struct Layer {
    let from: Double, to: Double
    var hides = false
    let draw: (CIImage, Double) -> CIImage
}

struct Painter {
    let width: Int, height: Int
    let blanked: [Span]
    let layers: [Layer]
    let begun: (_ from: Double) -> Double

    init(overlays value: Any?, blanked: [Span], width: Int, height: Int, begun: @escaping (_ from: Double) -> Double) {
        self.width = width; self.height = height; self.blanked = blanked; self.begun = begun
        let unit = Double(height) / 1080
        let scaled = { (value: Int) in max(1, Int((Double(value) * unit).rounded())) }
        layers = (value as? [[String: Any]] ?? []).compactMap { overlay in
            guard let kind = overlay["kind"] as? String, let from = overlay.number("startSeconds"), let to = overlay.number("endSeconds"),
                  let rect = pixelRect(left: overlay.number("left") ?? 0, top: overlay.number("top") ?? 0, width: overlay.number("width") ?? 0,
                                       height: overlay.number("height") ?? 0, frameWidth: width, frameHeight: height)
            else { return nil }
            let area = CGRect(x: rect.left, y: height - rect.top - rect.height, width: rect.width, height: rect.height)
            let colour = (overlay["colour"] as? NSNumber)?.uint32Value ?? 0
            switch kind {
            case "blur":
                let radius = min(64, max(1, scaled((overlay["strength"] as? NSNumber)?.intValue ?? 12)))
                return Layer(from: from, to: to, hides: true) { image, _ in
                    var blurred = image.cropped(to: area).clampedToExtent()
                    for _ in 0..<3 { blurred = blurred.applyingFilter("CIBoxBlur", parameters: [kCIInputRadiusKey: 2 * radius + 2]) }
                    return blurred.cropped(to: area).composited(over: image)
                }
            case "box":
                let fill = CIImage(color: ciColour(colour)).cropped(to: area)
                return Layer(from: from, to: to, hides: true) { image, _ in fill.composited(over: image) }
            case "arrow":
                let thickness = Double(scaled((overlay["thickness"] as? NSNumber)?.intValue ?? 8))
                let alpha = arrow(columns: rect.width, rows: rect.height, thickness: thickness, towards: overlay["towards"] as? String ?? "bottom_right")
                guard let stamp = stamp(alpha, colour: colour, width: rect.width, height: rect.height, at: area) else { return nil }
                return Layer(from: from, to: to) { image, _ in stamp.composited(over: image) }
            case "text" where (overlay["style"] as? String ?? "plain") != "plain" || !(overlay["emojis"] as? [Any] ?? []).isEmpty:
                guard let stamp = styledText(overlay, size: scaled((overlay["size"] as? NSNumber)?.intValue ?? 48), rect: rect, frameHeight: height)
                else { return nil }
                return Layer(from: from, to: to) { image, _ in stamp.composited(over: image).cropped(to: image.extent) }
            case "text":
                guard let content = overlay["content"] as? String,
                      let image = text(content, size: scaled((overlay["size"] as? NSNumber)?.intValue ?? 48), colour: colour,
                                       align: overlay["align"] as? String ?? "center", vertical: overlay["vertical"] as? String ?? "center",
                                       width: rect.width, height: rect.height)
                else { return nil }
                let stamp = CIImage(cgImage: image).transformed(by: CGAffineTransform(translationX: area.minX, y: area.minY))
                return Layer(from: from, to: to) { image, _ in stamp.composited(over: image) }
            case "sticker":
                guard let path = overlay["image"] as? String, let picture = sticker(at: path) else { return nil }
                if let motion = Motion(overlay["motion"]) {
                    guard let sheet = MovingSticker(picture, motion: motion, area: area) else { return nil }
                    return Layer(from: from, to: to) { image, seconds in sheet.stamp(at: seconds)?.composited(over: image) ?? image }
                }
                guard let image = contained(picture, width: rect.width, height: rect.height) else { return nil }
                let stamp = CIImage(cgImage: image).transformed(by: CGAffineTransform(translationX: area.minX, y: area.minY))
                return Layer(from: from, to: to) { image, _ in stamp.composited(over: image) }
            default:
                return nil
            }
        }
    }

    func paint(_ source: CIImage, at time: Double, shown: Double) -> CIImage {
        layered(uncovered(source, at: time), at: time, shown: shown)
    }

    func uncovered(_ source: CIImage, at time: Double) -> CIImage {
        blanked.contains(where: { time >= $0.from && time < $0.to }) ? CIImage(color: .black).cropped(to: source.extent) : source
    }

    func layered(_ source: CIImage, at time: Double, shown: Double, hiding: Bool = false) -> CIImage {
        var image = source
        for layer in layers where time >= layer.from && time < layer.to && (!hiding || layer.hides) {
            image = layer.draw(image, max(0, shown - begun(layer.from)))
        }
        return image
    }
}

func pixelRect(left: Double, top: Double, width: Double, height: Double, frameWidth: Int, frameHeight: Int) -> PixelRect? {
    guard frameWidth > 0, frameHeight > 0 else { return nil }
    let unit = { (value: Double) in min(1, max(0, value)) }
    let x = Int((unit(left) * Double(frameWidth)).rounded(.down))
    let y = Int((unit(top) * Double(frameHeight)).rounded(.down))
    let right = min(frameWidth, Int(((unit(left) + unit(width)) * Double(frameWidth)).rounded(.up)))
    let bottom = min(frameHeight, Int(((unit(top) + unit(height)) * Double(frameHeight)).rounded(.up)))
    guard right > x, bottom > y else { return nil }
    return PixelRect(left: x, top: y, width: right - x, height: bottom - y)
}

func sticker(at path: String) -> CGImage? {
    guard let source = CGImageSourceCreateWithURL(URL(fileURLWithPath: path) as CFURL, nil),
          let picture = CGImageSourceCreateImageAtIndex(source, 0, nil), picture.width > 0, picture.height > 0
    else { return nil }
    return picture
}

struct Motion {
    let columns: Int, width: Int, height: Int
    let delays: [Int]

    init?(_ value: Any?) {
        guard let value = value as? [String: Any], let columns = (value["columns"] as? NSNumber)?.intValue,
              let width = (value["width"] as? NSNumber)?.intValue, let height = (value["height"] as? NSNumber)?.intValue,
              let delays = (value["delays"] as? [NSNumber])?.map({ $0.intValue }),
              columns > 0, width > 0, height > 0, !delays.isEmpty, delays.allSatisfy({ $0 > 0 })
        else { return nil }
        self.columns = columns; self.width = width; self.height = height; self.delays = delays
    }

    func fits(_ sheet: CGImage) -> Bool {
        let rows = (delays.count + columns - 1) / columns
        return width <= sheet.width / columns && height <= sheet.height / rows
    }

    func frame(at seconds: Double) -> Int {
        var left = Int((max(0, seconds) * 1000).rounded()) % delays.reduce(0, +)
        for (frame, delay) in delays.enumerated() {
            if left < delay { return frame }
            left -= delay
        }
        return 0
    }
}

final class MovingSticker: @unchecked Sendable {
    private let sheet: CGImage, motion: Motion, area: CGRect
    private let lock = NSLock()
    private var shown: (frame: Int, stamp: CIImage?)?

    init?(_ picture: CGImage, motion: Motion, area: CGRect) {
        guard motion.fits(picture), let sheet = contained(picture, width: picture.width, height: picture.height) else { return nil }
        self.sheet = sheet; self.motion = motion; self.area = area
    }

    func stamp(at seconds: Double) -> CIImage? {
        let frame = motion.frame(at: seconds)
        lock.lock()
        defer { lock.unlock() }
        if let shown, shown.frame == frame { return shown.stamp }
        let cell = CGRect(x: frame % motion.columns * motion.width, y: frame / motion.columns * motion.height,
                          width: motion.width, height: motion.height)
        let picture = sheet.cropping(to: cell).flatMap { contained($0, width: Int(area.width), height: Int(area.height)) }
        let stamp = picture.map { CIImage(cgImage: $0).transformed(by: CGAffineTransform(translationX: area.minX, y: area.minY)) }
        shown = (frame: frame, stamp: stamp)
        return stamp
    }
}

func contained(_ picture: CGImage, width: Int, height: Int) -> CGImage? {
    guard width > 0, height > 0 else { return nil }
    let scale: Double = min(Double(width) / Double(picture.width), Double(height) / Double(picture.height))
    let innerWidth: Int = min(width, max(1, Int((Double(picture.width) * scale).rounded())))
    let innerHeight: Int = min(height, max(1, Int((Double(picture.height) * scale).rounded())))
    guard let context = CGContext(data: nil, width: width, height: height, bitsPerComponent: 8, bytesPerRow: width * 4, space: sRGB,
                                  bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue) else { return nil }
    let left: Int = (width - innerWidth) / 2
    let top: Int = (height - innerHeight) / 2
    context.interpolationQuality = .high
    context.draw(picture, in: CGRect(x: left, y: height - top - innerHeight, width: innerWidth, height: innerHeight))
    return context.makeImage()
}

func ciColour(_ colour: UInt32) -> CIColor {
    CIColor(red: CGFloat((colour >> 16) & 0xff) / 255, green: CGFloat((colour >> 8) & 0xff) / 255,
            blue: CGFloat(colour & 0xff) / 255, alpha: 1, colorSpace: sRGB)!
}

func stamp(_ alpha: [UInt8], colour: UInt32, width: Int, height: Int, at area: CGRect) -> CIImage? {
    let channels = [(colour >> 16) & 0xff, (colour >> 8) & 0xff, colour & 0xff].map { Int($0) }
    var pixels = [UInt8](repeating: 0, count: width * height * 4)
    for (index, cover) in alpha.enumerated() where cover > 0 {
        for channel in 0..<3 { pixels[index * 4 + channel] = UInt8((channels[channel] * Int(cover) + 127) / 255) }
        pixels[index * 4 + 3] = cover
    }
    return picture(Data(pixels), width: width, height: height, left: area.minX, bottom: area.minY)
}

func picture(_ pixels: Data, width: Int, height: Int, left: CGFloat, bottom: CGFloat) -> CIImage? {
    guard let provider = CGDataProvider(data: pixels as CFData),
          let image = CGImage(width: width, height: height, bitsPerComponent: 8, bitsPerPixel: 32, bytesPerRow: width * 4, space: sRGB,
                              bitmapInfo: CGBitmapInfo(rawValue: CGImageAlphaInfo.premultipliedLast.rawValue), provider: provider,
                              decode: nil, shouldInterpolate: false, intent: .defaultIntent)
    else { return nil }
    return CIImage(cgImage: image).transformed(by: CGAffineTransform(translationX: left, y: bottom))
}

func styledText(_ overlay: [String: Any], size: Int, rect: PixelRect, frameHeight: Int) -> CIImage? {
    var wanted: [String: Any] = ["kind": "text", "size": size]
    for key in ["content", "colour", "align", "vertical", "style", "emojis"] {
        if let value = overlay[key] { wanted[key] = value }
    }
    guard let paint = textPainter, let data = try? JSONSerialization.data(withJSONObject: wanted),
          let line = String(data: data, encoding: .utf8) else { return nil }
    var bounds = [Int64](repeating: 0, count: 4)
    guard let pixels = line.withCString({ paint($0, rect.width, rect.height, &bounds) }) else { return nil }
    let left = Int(bounds[0]), top = Int(bounds[1]), width = Int(bounds[2]), height = Int(bounds[3])
    let copy = Data(bytes: pixels, count: width * height * 4)
    textFree?(pixels, width * height * 4)
    return picture(copy, width: width, height: height, left: CGFloat(rect.left + left), bottom: CGFloat(frameHeight - rect.top - top - height))
}

private func heading(_ towards: String) -> (Int, Int) {
    switch towards {
    case "top_left": return (-1, -1)
    case "top_right": return (1, -1)
    case "bottom_left": return (-1, 1)
    case "top": return (0, -1)
    case "right": return (1, 0)
    case "bottom": return (0, 1)
    case "left": return (-1, 0)
    default: return (1, 1)
    }
}

private func ends(_ size: Double, way: Int, wing: Double) -> (Double, Double) {
    let last = size - 1
    switch way {
    case 1: return (0, max(0, last - wing))
    case -1: return (last, min(wing, last))
    default: return (last / 2, last / 2)
    }
}

func arrow(columns: Int, rows: Int, thickness: Double, towards: String) -> [UInt8] {
    let (width, height) = (Double(columns), Double(rows))
    let thickness = min(max(1, thickness), min(width, height))
    let half = thickness / 2
    let reach = min(max(min(width, height) * 0.3, thickness * 3), min(width, height) / 2)
    let wing = reach * 0.6
    let (wayX, wayY) = heading(towards)
    let (tailX, tipX) = ends(width, way: wayX, wing: wing)
    let (tailY, tipY) = ends(height, way: wayY, wing: wing)
    let (runX, runY) = (tipX - tailX, tipY - tailY)
    let length = max(1, hypot(runX, runY))
    let (unitX, unitY) = (runX / length, runY / length)
    let head = min(reach, length)
    let neck = length - head
    var alpha = [UInt8](repeating: 0, count: columns * rows)
    for y in 0..<rows {
        for x in 0..<columns {
            let alongX = Double(x) - tailX, alongY = Double(y) - tailY
            let forward = alongX * unitX + alongY * unitY
            let aside = abs(alongX * unitY - alongY * unitX)
            let shaft = (0...neck).contains(forward) ? min(1, max(0, half + 0.5 - aside)) : 0
            let back = length - forward
            let tip = (0...head).contains(back) ? min(1, max(0, back / head * wing + 0.5 - aside)) : 0
            alpha[y * columns + x] = UInt8((max(shaft, tip) * 255).rounded())
        }
    }
    return alpha
}

struct TextRow { let start: Int, seen: Int }

func wrappedRows(_ letters: [(letter: Character, advance: Double)], width: Double) -> [TextRow] {
    func hung(_ start: Int, _ end: Int) -> TextRow {
        var seen = end
        while seen > start, letters[seen - 1].letter == " " { seen -= 1 }
        return TextRow(start: start, seen: seen)
    }
    var rows: [TextRow] = []
    var start = 0, pen = 0.0
    var gap: Int?
    for (at, entry) in letters.enumerated() {
        if entry.letter == "\n" || entry.letter == "\r\n" {
            rows.append(pen > width ? hung(start, at) : TextRow(start: start, seen: at))
            start = at + 1; pen = 0; gap = nil
            continue
        }
        if entry.letter == " " {
            pen += entry.advance
            gap = at + 1
            continue
        }
        if pen > 0, pen + entry.advance > width {
            if let word = gap {
                rows.append(hung(start, word))
                start = word; gap = nil
                pen = letters[word..<at].reduce(0.0) { $0 + $1.advance }
            }
            if pen > 0, pen + entry.advance > width {
                rows.append(TextRow(start: start, seen: at))
                start = at; pen = 0
            }
        }
        pen += entry.advance
    }
    rows.append(pen > width ? hung(start, letters.count) : TextRow(start: start, seen: letters.count))
    return rows
}

func text(_ content: String, size: Int, colour: UInt32, align: String, vertical: String, width: Int, height: Int) -> CGImage? {
    let content = content.trimmingCharacters(in: .whitespacesAndNewlines)
    guard !content.isEmpty, let base = overlayFont else { return nil }
    let font = CTFontCreateCopyWithAttributes(base, CGFloat(max(1, min(512, max(4, size)))) / (CTFontGetAscent(base) + CTFontGetDescent(base)), nil, nil)
    let ascent = Double(CTFontGetAscent(font)), glyphHeight = ascent + Double(CTFontGetDescent(font))
    let lineHeight = glyphHeight + Double(CTFontGetLeading(font))
    var letters: [(letter: Character, advance: Double)] = [], glyphs: [CGGlyph] = []
    for character in content {
        var units = Array(String(character).utf16), found = [CGGlyph](repeating: 0, count: units.count)
        CTFontGetGlyphsForCharacters(font, &units, &found, units.count)
        var glyph = found[0], advance = CGSize.zero
        CTFontGetAdvancesForGlyphs(font, .horizontal, &glyph, &advance, 1)
        letters.append((character, Double(advance.width)))
        glyphs.append(glyph)
    }
    var lines: [(glyphs: [CGGlyph], positions: [Double], width: Double)] = wrappedRows(letters, width: Double(width)).map { row in
        var positions: [Double] = [], pen = 0.0
        for at in row.start..<row.seen {
            positions.append(pen)
            pen += letters[at].advance
        }
        return (Array(glyphs[row.start..<row.seen]), positions, pen)
    }
    let fitting = Int(max(0, ((Double(height) - glyphHeight) / lineHeight).rounded(.down))) + 1
    lines = Array(lines.prefix(fitting))
    let spareHeight = max(0, Double(height) - (glyphHeight + lineHeight * Double(lines.count - 1)))
    let top = vertical == "top" ? 0 : vertical == "bottom" ? spareHeight : spareHeight / 2
    guard let context = CGContext(data: nil, width: width, height: height, bitsPerComponent: 8, bytesPerRow: width * 4, space: sRGB,
                                  bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue) else { return nil }
    context.setFillColor(CGColor(colorSpace: sRGB, components: [CGFloat((colour >> 16) & 0xff) / 255, CGFloat((colour >> 8) & 0xff) / 255,
                                                               CGFloat(colour & 0xff) / 255, 1])!)
    for (row, line) in lines.enumerated() {
        let spare = max(0, Double(width) - line.width)
        let offset = align == "left" ? 0 : align == "right" ? spare : spare / 2
        let baseline = Double(height) - (top + ascent + lineHeight * Double(row))
        let positions = line.positions.map { CGPoint(x: offset + $0, y: baseline) }
        CTFontDrawGlyphs(font, line.glyphs, positions, line.glyphs.count, context)
    }
    return context.makeImage()
}
