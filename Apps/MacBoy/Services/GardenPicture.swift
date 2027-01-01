#if canImport(CoreGraphics)
import CoreGraphics
#endif
import BoyKit
import Foundation

/// The welcome screen's garden, dot by dot.
enum GardenPicture {
    static let across = 130, down = 78
    private static let greens = [0xBAC43C, 0x8C9E3E, 0x55713F, 0x2A4536]
    private static let bayer = [0, 8, 2, 10, 12, 4, 14, 6, 3, 11, 1, 9, 15, 7, 13, 5]

    /// The whole of it, at a time: for each dot, which green it is, and what colour it would be.
    static func draw(_ t: Double) -> CGImage? {
        var dots = [(Int, Int)](repeating: (0, 0x9ADCF8), count: across * down)
        func put(_ x: Int, _ y: Int, _ g: Int, _ c: Int) { if (0..<across).contains(x), (0..<down).contains(y) { dots[y * across + x] = (g, c) } }
        func shade(_ v: Double, _ x: Int, _ y: Int) -> Bool { v * 16 > Double(bayer[(y & 3) * 4 + (x & 3)]) + 0.5 }
        // The sun, and clouds.
        for y in -7...7 { for x in -7...7 where x * x + y * y < 46 { put(104 + x, 15 + y, 1, x + y < -3 ? 0xFFF6A8 : 0xFFD840) } }
        for (i, c) in [(20.0, 14, 9.0), (74, 9, 7), (128, 21, 8)].enumerated() {
            let cx = Int((c.0 - t * (1.6 + Double(i) * 0.5)).truncatingRemainder(dividingBy: 170))
            for (ox, oy, s) in [(-7.0, 1.0, 0.7), (0, -2, 1), (8, 1, 0.75)] {
                let r = c.2 * s
                for y in -9...4 { for x in -9...9 where Double(x * x) + Double(y * y) * 1.3 < r * r && y < 4 { put((cx < -20 ? cx + 170 : cx) + x + Int(ox), c.1 + y + Int(oy), y > 1 ? 1 : 0, y > 1 ? 0xCFE8F4 : 0xFFFFFF) } }
            }
        }
        // Hills behind hills.
        for x in 0..<across {
            let at = Double(x) + t * 2, far = Int(46 + 5 * sin(at / 17) + 2.5 * sin(at / 7.3)), near = Int(61 + 2.5 * sin((Double(x) + t * 7) / 11) + 1.2 * sin((Double(x) + t * 7) / 4.1))
            for y in far..<down { let dark = shade(Double(y - far) / 22, x, y); put(x, y, dark ? 2 : 1, dark ? 0x5C98A8 : 0x90C8B0) }
            for y in max(0, near)..<down { let dark = shade(Double(y - near) / 13, x, y); put(x, y, y == near ? 1 : dark ? 3 : 2, y == near ? 0xB8EC58 : dark ? 0x246038 : 0x58A83C) }
        }
        // Flowers go by at the speed of the nearest.
        for i in 0..<5 {
            let x = Int((Double(i) * 36 - t * 7).truncatingRemainder(dividingBy: 180)), fx = x < -10 ? x + 180 : x, top = 44 + i * 7 % 13
            for y in top..<70 { put(fx + Int(1.2 * sin(Double(y) / 5)), y, 3, 0x2C7838) }
            let petal = [0xF868A8, 0x7090F8, 0xF8F0FF, 0xF89048, 0xF868A8][i]
            for y in -5...5 { for x in -5...5 {
                let r = (Double(x * x + y * y)).squareRoot(), edge = 4 + 1.5 * cos(atan2(Double(y), Double(x)) * 5 + sin(t + Double(i)) * 0.3)
                if r < 1.6 { put(fx + x, top + y, 0, 0xFFE048) } else if r < edge { put(fx + x, top + y, r > edge - 1.1 ? 3 : 2, r > edge - 1.1 ? 0x702048 : petal) }
            } }
        }
        // The bee.
        let bx = 46 + Int((13 * sin(t * 0.6)).rounded()), by = 32 + Int((7 * sin(t * 1.7)).rounded()), up = Int(t * 14) % 2 == 0
        for y in -5...5 { for x in -7...7 {
            let e = Double(x * x) / 42 + Double(y * y) / 19
            if e < 1 { let line = e > 0.72 || x > 3 || (x + 7) % 4 == 0; put(bx + x, by + y, line ? 3 : 1, line ? 0x382010 : 0xFFC828) }
        } }
        for (ox, oy) in up ? [(-2, -7), (2, -7)] : [(-3, -4), (0, -4)] { for y in -3...3 { for x in -2...2 where x * x + y * y < 10 { let edge = x * x + y * y > 6; put(bx + ox + x, by + oy + y, edge ? 3 : 0, edge ? 0x607080 : 0xFFFFFF) } } }
        put(bx + 5, by - 1, 0, 0xFFFFFF)
        // Colour comes over it from the left, stays a while, and goes the same way.
        let cycle = t.truncatingRemainder(dividingBy: 24), edge = cycle < 9 ? -1.0 : cycle < 11 ? (cycle - 9) / 2 : cycle < 21 ? 1.1 : cycle < 23 ? (cycle - 21) / 2 : -1
        let px = dots.enumerated().map { i, d -> UInt32 in
            let x = Double(i % across) / Double(across), lit = cycle >= 21 ? (cycle < 23 ? x > edge : false) : x < edge
            let c = UInt32(lit ? d.1 : greens[d.0])
            return 0xFF00_0000 | (c & 0xFF) << 16 | c & 0xFF00 | c >> 16
        }
        return CGImage.pixels(px, width: across, height: down)
    }
}
