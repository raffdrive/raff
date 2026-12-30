import SwiftUI

extension Path {
    /// The way that SVG writes a shape, as far as our tiles use it.
    init(svg: String) {
        self.init()
        var reader = Reader(text: Array(svg.utf8))
        var (at, start, order) = (CGPoint.zero, CGPoint.zero, UInt8(0))
        while let next = reader.order(after: order) {
            order = next
            let isNear = order >= 97
            func point() -> CGPoint {
                let (x, y) = (reader.number(), reader.number())
                return isNear ? CGPoint(x: at.x + x, y: at.y + y) : CGPoint(x: x, y: y)
            }
            switch order | 32 {
            case UInt8(ascii: "m"):
                at = point()
                start = at
                move(to: at)
                order = isNear ? UInt8(ascii: "l") : UInt8(ascii: "L")
            case UInt8(ascii: "l"): at = point(); addLine(to: at)
            case UInt8(ascii: "h"): at.x = reader.number() + (isNear ? at.x : 0); addLine(to: at)
            case UInt8(ascii: "v"): at.y = reader.number() + (isNear ? at.y : 0); addLine(to: at)
            case UInt8(ascii: "c"):
                let (one, two, end) = (point(), point(), point())
                addCurve(to: end, control1: one, control2: two)
                at = end
            case UInt8(ascii: "a"):
                let radius = reader.number()
                _ = (reader.number(), reader.number())
                let (isLarge, isClockwise) = (reader.number() == 1, reader.number() == 1)
                let end = point()
                addArc(from: at, to: end, radius: radius, isLarge: isLarge, isClockwise: isClockwise)
                at = end
            default:
                closeSubpath()
                at = start
            }
        }
    }

    /// A piece of a circle, by its two ends.
    private mutating func addArc(from: CGPoint, to: CGPoint, radius: CGFloat, isLarge: Bool, isClockwise: Bool) {
        let (dx, dy) = (to.x - from.x, to.y - from.y)
        let half = hypot(dx, dy) / 2
        let radius = max(radius, half)
        let up = (radius * radius - half * half).squareRoot() * (isLarge == isClockwise ? 1 : -1)
        let middle = CGPoint(x: (from.x + to.x) / 2 + up * dy / (2 * half), y: (from.y + to.y) / 2 - up * dx / (2 * half))
        let angle = { (it: CGPoint) in Angle(radians: atan2(it.y - middle.y, it.x - middle.x)) }
        addArc(center: middle, radius: radius, startAngle: angle(from), endAngle: angle(to), clockwise: !isClockwise)
    }

    private struct Reader {
        let text: [UInt8]
        var place = 0

        private mutating func skip() { while place < text.count, text[place] == 32 || text[place] == 44 { place += 1 } }

        /// A letter, or the one before again if only numbers follow.
        mutating func order(after last: UInt8) -> UInt8? {
            skip()
            guard place < text.count else { return nil }
            if text[place] | 32 >= 97 { place += 1; return text[place - 1] }
            return last | 32 == UInt8(ascii: "z") ? nil : last
        }

        mutating func number() -> CGFloat {
            skip()
            let start = place
            var hasDot = false
            while place < text.count {
                let it = text[place]
                let isDot = it == UInt8(ascii: ".")
                let isPart = (48...57).contains(it) || (it == UInt8(ascii: "-") && place == start) || (isDot && !hasDot)
                if !isPart { break }
                hasDot = hasDot || isDot
                place += 1
            }
            return CGFloat(Double(String(decoding: text[start..<place], as: UTF8.self)) ?? 0)
        }
    }
}
