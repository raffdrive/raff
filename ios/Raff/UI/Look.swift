import SwiftUI

/// Every value comes from DESIGN.md and stands in `Made/Hue.swift`. Other colours do not exist.
struct Colours {
    let paper, panel, ink, mute, line, field, bar, barInk, barOn, barOnInk, button, soft, softInk, selected, accent: Color
    let second, number, track, danger, pdf, doc, sheet, picture, video, zip: Color
}

extension Color {
    /// One for the light, and one for the dark. iOS asks for them on any thread.
    init(_ light: UInt32, _ dark: UInt32) {
        self.init(uiColor: UIColor { @Sendable in $0.userInterfaceStyle == .dark ? UIColor(dark) : UIColor(light) })
    }
}

private nonisolated extension UIColor {
    convenience init(_ hex: UInt32) {
        let parts = [16, 8, 0].map { CGFloat(hex >> $0 & 0xff) / 255 }
        self.init(red: parts[0], green: parts[1], blue: parts[2], alpha: 1)
    }
}

enum Hue: String, Codable, CaseIterable {
    case blue, green, purple, brown, grey

    var colours: Colours {
        switch self {
        case .blue: .blue
        case .green: .green
        case .purple: .purple
        case .brown: .brown
        case .grey: .grey
        }
    }
    var name: String {
        switch self {
        case .blue: t("hue_blue")
        case .green: t("hue_green")
        case .purple: t("hue_purple")
        case .brown: t("hue_brown")
        case .grey: t("hue_grey")
        }
    }
}

enum Theme: String, Codable, CaseIterable {
    case system, light, dark

    var scheme: ColorScheme? { self == .system ? nil : self == .dark ? .dark : .light }
    var name: String {
        switch self {
        case .system: t("theme_system")
        case .light: t("theme_light")
        case .dark: t("theme_dark")
        }
    }
}

/// The colours that somebody chose. A screen that uses them changes with them.
@dynamicMemberLookup enum Look {
    static subscript(dynamicMember path: KeyPath<Colours, Color>) -> Color { Choices.one.now.hue.colours[keyPath: path] }
    /// Behind groups of rows, and the rows themselves. In the light the rows are lighter, and in the dark too.
    static var ground: Color { mix(self.panel, self.paper) }
    static var card: Color { mix(self.paper, self.panel) }
    private static func mix(_ light: Color, _ dark: Color) -> Color {
        Color(uiColor: UIColor { @Sendable in UIColor($0.userInterfaceStyle == .dark ? dark : light).resolvedColor(with: $0) })
    }
    /// Behind white words. The lighter ones of the dark could not be read there.
    static var dangerFill: Color { light(self.danger) }
    static var goldFill: Color { light(self.number) }
    private static func light(_ one: Color) -> Color { Color(uiColor: UIColor(one).resolvedColor(with: .init(userInterfaceStyle: .light))) }
    static let gold = Color(0xf0b429, 0xf0b429)
    static let goldInk = Color(0x221802, 0x221802)
    static let night = Color(0x0a0d14, 0x0a0d14)
}

/// How somebody wants this app to look. It belongs to the device, and not to who is logged in.
@Observable final class Choices {
    struct Now: Codable, Equatable {
        var isTiles = false
        var sort = Sort.name
        var theme = Theme.system
        var hue = Hue.blue
        var isLocked = false
        /// Whether to ask above the news if they should come also when Raff is closed.
        var offersPush = true
    }
    static let one = Choices()
    var now = Common.get(Now.self, "choices") ?? Now() { didSet { if now != oldValue { Common.set("choices", now) } } }
}

/// How a list is sorted. Folders come first, always.
nonisolated enum Sort: String, Codable, CaseIterable, Sendable {
    case name, newest, oldest, largest

    var order: String {
        switch self {
        case .name: "place"
        case .newest: "changedAt desc, place"
        case .oldest: "changedAt, place"
        case .largest: "bytes desc, place"
        }
    }
}

let isPad = UIDevice.current.userInterfaceIdiom == .pad

/// The icons of the whole app. The same word always has the same one.
enum Icon {
    static let files = "folder", shared = "person.2", recent = "clock", places = "ellipsis", more = "ellipsis"
    static let search = "magnifyingglass", saveSearch = "bookmark", similar = "text.magnifyingglass", add = "plus"
    static let star = "star", unstar = "star.slash", link = "link", clean = "checkmark.shield", unchecked = "shield", notChecked = "questionmark.diamond"
    static let virus = "ladybug", password = "lock", expired = "calendar.badge.exclamationmark", expires = "calendar.badge.clock"
    static let tiles = "square.grid.2x2", list = "list.bullet", versions = "clock.arrow.circlepath", copy = "doc.on.doc"
    static let failed = "exclamationmark.triangle", newFolder = "folder.badge.plus", photos = "photo.on.rectangle"
    static let upload = "doc.badge.plus", uploadFolder = "folder", camera = "camera", offline = "icloud.slash"
    static let openWith = "arrow.up.forward.app", rename = "pencil", move = "folder.badge.gearshape", bin = "trash"
    static let edit = "slider.horizontal.3", look = "eye", about = "info.circle", send = "square.and.arrow.up", unpack = "shippingbox", kept = "iphone"
    static let keptNot = "minus.circle", settings = "gearshape", website = "safari", lock = "faceid", tag = "tag"
    static let computer = "desktopcomputer", network = "network", logOut = "rectangle.portrait.and.arrow.right"
    static let drive = "externaldrive", bell = "bell", admin = "person.badge.shield.checkmark", restore = "arrow.uturn.backward"
    static let close = "xmark", pause = "pause.fill", play = "play.fill", again = "arrow.clockwise", check = "checkmark"
}
