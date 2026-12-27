// Draws the app icon's layers:  swiftc Tools/icon/draw.swift -o build/draw-icon && build/draw-icon
// (Apps/MacBoy/Resources/AppIcon.icon/icon.json puts them together.)
import AppKit

let out = URL(fileURLWithPath: "Apps/MacBoy/Resources/AppIcon.icon/Assets")
let size = 1024.0
func layer(_ name: String, _ draw: (CGContext) -> Void) {
    let c = CGContext(data: nil, width: Int(size), height: Int(size), bitsPerComponent: 8, bytesPerRow: 0, space: CGColorSpace(name: CGColorSpace.sRGB)!, bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)!
    draw(c)
    try! NSBitmapImageRep(cgImage: c.makeImage()!).representation(using: .png, properties: [:])!.write(to: out.appendingPathComponent(name + ".png"))
}
func colour(_ r: Double, _ g: Double, _ b: Double, _ a: Double = 1) -> CGColor { CGColor(srgbRed: r, green: g, blue: b, alpha: a) }
/// The whole icon's a picture, 32 dots across, as the old green screens drew them; and a bee that's too big for it, in colour.
let dot = size / 32
func box(_ c: CGContext, _ x: Int, _ y: Int, _ w: Int, _ h: Int, _ k: CGColor) {
    c.setFillColor(k)
    c.fill(CGRect(x: Double(x) * dot, y: size - Double(y + h) * dot, width: Double(w) * dot + 0.5, height: Double(h) * dot + 0.5))
}

// Hills behind hills, and the gaps between the dots.
layer("hills") { c in
    let greens = [colour(0.57, 0.65, 0.26), colour(0.31, 0.44, 0.25), colour(0.13, 0.24, 0.20)]
    for (n, (base, tall, wide, from)) in [(20.0, 2.4, 5.2, 0.4), (24.5, 1.8, 4.1, 2.6), (28.6, 1.2, 3.3, 0.9)].enumerated() {
        for x in 0..<32 {
            let y = Int((base - tall * sin(Double(x) / wide + from)).rounded())
            box(c, x, y, 1, 32 - y, greens[n])
        }
    }
    c.setFillColor(colour(0.13, 0.24, 0.20, 0.14))
    for i in 0...32 { c.fill(CGRect(x: Double(i) * dot - 1.5, y: 0, width: 3, height: size)); c.fill(CGRect(x: 0, y: Double(i) * dot - 1.5, width: size, height: 3)) }
}

let paints: [Character: CGColor] = [
    "#": colour(0.16, 0.09, 0.15), "y": colour(1, 0.80, 0.20), "o": colour(0.95, 0.58, 0.14), "w": colour(1, 1, 1), "b": colour(0.80, 0.87, 0.95), "r": colour(0.86, 0.24, 0.50),
]
func draw(_ c: CGContext, _ x: Int, _ y: Int, _ rows: [String]) {
    for (j, row) in rows.enumerated() { for (i, k) in row.enumerated() { if let p = paints[k] { box(c, x + i, y + j, 1, 1, p) } } }
}
layer("wings") { c in
    draw(c, 8, 5, [
        "..####...####...",
        ".#wwww#.#wwww#..",
        "#wwwwww#wwwwww#.",
        "#wwwwww#wwwwww#.",
        "#bwwwww#bwwwww#.",
        ".#bwwww##bwwww#.",
        "..#bbww#.#bbww#.",
        "...####...####..",
    ])
}
layer("bee") { c in
    draw(c, 5, 11, [
        ".................#...#",
        "................#...#.",
        ".....##########.#..#..",
        "...##yyy##yyy#######..",
        "..#yyyy##yyyy##yyyyy#.",
        ".##yyyy##yyyy##yyw##y#",
        "###yyyy##yyyy##yyw##y#",
        ".##yyyy##yyyy##yyyyyy#",
        ".##oyyy##oyyy##yrryyy#",
        "..#oooo##oooo##oyyyy#.",
        "...##ooo##ooo#######..",
        ".....##########.......",
        "......#...#...#.......",
    ])
}
