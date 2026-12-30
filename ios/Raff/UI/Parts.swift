import SwiftUI

/// One row of small tiles that fills from where reading starts. It shows how much of something is done,
/// wherever other apps let a circle turn.
struct Mosaic: View {
    var done: Double
    /// On something that has our main colour already.
    var isOnColour = false
    var body: some View {
        let (track, full, other) = (isOnColour ? .white.opacity(0.3) : Look.track, isOnColour ? .white : Look.accent, isOnColour ? Look.gold : Look.second)
        // iOS also draws on other threads.
        Canvas { @Sendable [done] canvas, size in
            let count = max(1, Int((size.width / 23).rounded()))
            let gap = 3.0
            let width = (size.width - gap * Double(count - 1)) / Double(count)
            for index in 0..<count {
                let filled = min(max(done * Double(count) - Double(index), 0), 1)
                let box = CGRect(x: Double(index) * (width + gap), y: 0, width: width, height: size.height)
                canvas.fill(Path(roundedRect: box, cornerRadius: 1.5), with: .color(track))
                var part = box
                part.size.width = width * filled
                canvas.fill(Path(roundedRect: part, cornerRadius: 1.5), with: .color(index % 4 == 3 ? other : full))
            }
        }
        .frame(height: 7).flipsForRightToLeftLayoutDirection(true).animation(.linear(duration: 0.25), value: done)
        .accessibilityElement().accessibilityValue(done.formatted(.percent.precision(.fractionLength(0))))
    }
}

/// It breathes while something is on its way.
struct Breathing: ViewModifier {
    @State private var isLow = false
    @Environment(\.accessibilityReduceMotion) private var isStill
    func body(content: Content) -> some View {
        content.opacity(isLow ? 0.45 : 1).onAppear {
            if !isStill { withAnimation(.easeInOut(duration: 0.9).repeatForever()) { isLow = true } }
        }
    }
}

/// A piece of a screen that is still on its way, in the shape of what comes.
struct Bone: View {
    var width: CGFloat?
    var height: CGFloat = 13
    var body: some View { RoundedRectangle(cornerRadius: min(6, height / 2)).fill(Look.line).frame(width: width, height: height) }
}

/// What is here in a tenth of a second needs no skeleton before it.
struct Bones<Content: View>: View {
    @ViewBuilder var content: Content
    @State private var isShown = false
    var body: some View {
        content.modifier(Breathing()).opacity(isShown ? 1 : 0).accessibilityElement().accessibilityLabel(t("loading"))
            .task {
                try? await Task.sleep(for: .milliseconds(100))
                isShown = true
            }
    }
}

/// Pulling a list down asks for what is new. Tiles say that it does.
private struct Pulls: ViewModifier {
    let refresh: () async -> Void
    @State private var isBusy = false
    func body(content: Content) -> some View {
        content
            .refreshable {
                isBusy = true
                await refresh()
                isBusy = false
            }
            .overlay(alignment: .top) {
                if isBusy { Mosaic(done: 1).modifier(Breathing()).padding(.horizontal, 16).padding(.top, 10).allowsHitTesting(false) }
            }
    }
}

/// A name has one line. With very large letters it gets more, or nobody could read it.
private struct OneLine: ViewModifier {
    @Environment(\.dynamicTypeSize) private var size
    func body(content: Content) -> some View { content.lineLimit(size.isAccessibilitySize ? 4 : 1).truncationMode(.middle) }
}

/// Beside each other, or below each other with very large letters.
struct Beside<Content: View>: View {
    @ViewBuilder let content: Content
    @Environment(\.dynamicTypeSize) private var size
    var body: some View {
        if size.isAccessibilitySize { VStack(alignment: .leading, spacing: 8) { content } } else { HStack { content } }
    }
}

/// The one main thing that somebody can do here.
struct MainButton: View {
    let text: String
    var isBusy = false
    let action: () -> Void
    @Environment(\.isEnabled) private var isOn

    init(_ text: String, isBusy: Bool = false, action: @escaping () -> Void) {
        (self.text, self.isBusy, self.action) = (text, isBusy, action)
    }

    var body: some View {
        Button(action: action) {
            Text(text).fontWeight(.semibold).frame(maxWidth: .infinity).padding(.vertical, 14)
                .overlay(alignment: .bottom) {
                    if isBusy { Mosaic(done: 1, isOnColour: true).modifier(Breathing()).padding(.horizontal, 14).padding(.bottom, 4) }
                }
        }
        .foregroundStyle(.white).background(Look.button, in: .rect(cornerRadius: 12)).opacity(isOn ? 1 : 0.5)
    }
}

/// Instead of a list: nothing here, and why.
struct Nothing<Action: View>: View {
    let title: String
    var text: String?
    @ViewBuilder var action: Action

    var body: some View {
        VStack(spacing: 8) {
            Text(title).font(.headline).foregroundStyle(Look.ink).accessibilityAddTraits(.isHeader)
            if let text { Text(text).font(.subheadline).foregroundStyle(Look.mute) }
            action.padding(.top, 10)
        }
        .multilineTextAlignment(.center).frame(maxWidth: 340).padding(24).frame(maxWidth: .infinity, minHeight: 320)
    }
}

extension Nothing where Action == EmptyView {
    init(_ title: String, _ text: String? = nil) { self.init(title: title, text: text) { EmptyView() } }
}

/// Something did not work, and here is the way on.
struct TroubleNote: View {
    let error: any Error
    let again: () async -> Void
    @State private var isBusy = false
    var body: some View {
        Nothing(title: explain(error)) {
            Button(t("try_again"), action: go)
                .buttonStyle(.bordered).disabled(isBusy)
                .overlay(alignment: .bottom) { if isBusy { Mosaic(done: 1).modifier(Breathing()).offset(y: 14) } }
        }
        // Nobody has to press it only because the network was gone.
        .onChange(of: raff.files.isOffline) { if !raff.files.isOffline, !isBusy { go() } }
    }

    private func go() {
        isBusy = true
        Task { await again(); isBusy = false }
    }
}

/// Rows in groups, like the settings of an iPhone, in our colours.
struct Groups<Content: View>: View {
    var picked: Binding<Set<String>>?
    @ViewBuilder let content: Content

    var body: some View {
        let rows = Group { content }.listRowBackground(Look.card).listRowSeparatorTint(Look.line)
        Group {
            if let picked { List(selection: picked) { rows } } else { List { rows } }
        }
        .listStyle(.insetGrouped).scrollContentBackground(.hidden).background(Look.ground)
    }
}

/// What is chosen now, in a row that opens something.
struct Opens<Content: View>: View {
    @ViewBuilder let content: Content
    var body: some View {
        HStack(spacing: 8) {
            content
            Image(systemName: "chevron.forward").font(.footnote.weight(.semibold)).foregroundStyle(Look.field).accessibilityHidden(true)
        }
    }
}

/// An icon, a name and maybe a line below it.
struct RowLabel: View {
    let icon: String, name: String
    var text: String?
    init(_ icon: String, _ name: String, _ text: String? = nil) { (self.icon, self.name, self.text) = (icon, name, text) }

    var body: some View {
        Label {
            VStack(alignment: .leading, spacing: 2) {
                Text(name).foregroundStyle(Look.ink)
                if let text { Text(text).font(.footnote).foregroundStyle(Look.mute) }
            }
        } icon: { Image(systemName: icon).foregroundStyle(Look.accent) }
    }
}

/// Lines that say what happened, often with a way back.
@Observable final class Notices {
    struct Notice: Identifiable {
        let id = UUID()
        var text: String
        var name: String?
        var action: (() -> Void)?
        var goesOn = false
        /// How much of it is done, if it is known.
        var part: Double?
    }
    private(set) var now: Notice?
    @ObservationIgnored private var end: Task<Void, Never>?

    func tell(_ text: String, _ name: String? = nil, action: (() -> Void)? = nil) {
        show(Notice(text: text, name: name, action: action))
        UIAccessibility.post(notification: .announcement, argument: text)
        end = Task {
            // Whoever listens to the screen needs longer to get there.
            try? await Task.sleep(for: .seconds(UIAccessibility.isVoiceOverRunning ? 20 : action == nil ? 4 : 7))
            if !Task.isCancelled { withAnimation { now = nil } }
        }
    }

    /// As long as something takes, it says so.
    func tellWhile<T>(_ text: String, _ work: () async throws -> T) async rethrows -> T { try await tellPart(text) { _ in try await work() } }

    /// With how much of it is done, and a way to stop it.
    func tellPart<T>(
        _ text: String, stop: (() -> Void)? = nil, _ work: (@escaping @MainActor @Sendable (Double) -> Void) async throws -> T
    ) async rethrows -> T {
        let notice = Notice(text: text, name: stop == nil ? nil : t("cancel"), action: stop, goesOn: true)
        show(notice)
        defer { if now?.id == notice.id { withAnimation { now = nil } } }
        return try await work { [weak self] part in if self?.now?.id == notice.id { self?.now?.part = part } }
    }

    private func show(_ notice: Notice) {
        end?.cancel()
        withAnimation(.snappy) { now = notice }
    }

    func close() { withAnimation { now = nil } }
}

private struct NoticeLine: ViewModifier {
    func body(content: Content) -> some View {
        content.overlay(alignment: .bottom) {
            if let notice = raff.notices.now {
                VStack(spacing: 8) {
                    HStack(spacing: 12) {
                        Text(notice.text).font(.subheadline).frame(maxWidth: .infinity, alignment: .leading).lineLimit(3)
                        if let name = notice.name {
                            Button(name) { notice.action?(); raff.notices.close() }.fontWeight(.semibold)
                        }
                    }
                    if let part = notice.part {
                        Mosaic(done: part)
                    } else if notice.goesOn { Mosaic(done: 1).modifier(Breathing()) }
                }
                .padding(14).background(.regularMaterial, in: .rect(cornerRadius: 14)).shadow(color: .black.opacity(0.15), radius: 8, y: 2)
                .padding(.horizontal, 12).padding(.bottom, 84)
                .transition(.move(edge: .bottom).combined(with: .opacity))
                .onTapGesture { if !notice.goesOn { raff.notices.close() } }
            }
        }
    }
}

private struct Finger: ViewModifier {
    @Environment(\.dynamicTypeSize) private var size
    func body(content: Content) -> some View {
        content.frame(minWidth: 44, minHeight: 44).contentShape(.rect).padding(.vertical, size.isAccessibilitySize ? 0 : -11)
    }
}

extension View {
    /// Large enough for a finger, without a higher row: rows of a list have 11 points above and below.
    func finger() -> some View { modifier(Finger()) }

    /// Our colours, in the light or the dark that somebody chose. Every sheet needs it too.
    func themed() -> some View { tint(Look.accent).preferredColorScheme(raff.choices.now.theme.scheme) }

    func noticed() -> some View { modifier(NoticeLine()) }

    /// Everything that comes from below: with a handle, our colours, and lines that say what happened.
    func sheeted() -> some View { noticed().themed().presentationDragIndicator(.visible) }

    func pulls(_ refresh: @escaping () async -> Void) -> some View { modifier(Pulls(refresh: refresh)) }

    func oneLine() -> some View { modifier(OneLine()) }

    /// Asks for one name, for example of a new folder.
    func naming(_ title: String, isOn: Binding<Bool>, text: Binding<String>, yes: String, _ action: @escaping () -> Void) -> some View {
        alert(title, isPresented: isOn) {
            TextField(t("name"), text: text)
            Button(yes, action: action)
            Button(t("cancel"), role: .cancel) {}
        }
    }
}

/// Two leaves of a shelf, until there is a logo.
struct Logo: View {
    var body: some View {
        // The same as the icon of the app.
        let (blue, gold, large, small) = (Color(0x1c3f94, 0x1c3f94), Color(0xf0b429, 0xf0b429), star(38), star(17.9))
        Canvas { @Sendable place, size in
            place.scaleBy(x: size.width / 108, y: size.height / 108)
            place.fill(Path(roundedRect: CGRect(x: 0, y: 0, width: 108, height: 108), cornerRadius: 24), with: .color(blue))
            place.fill(large, with: .color(.white))
            place.fill(small, with: .color(gold))
        }
        .aspectRatio(1, contentMode: .fit).accessibilityHidden(true)
    }

    /// Eight points: two squares, one of them on its corner.
    private func star(_ far: Double) -> Path {
        let corners = (0..<8).map { Double($0) * .pi / 4 }.map { CGPoint(x: 54 + far * cos($0), y: 54 + far * sin($0)) }
        var path = Path()
        for first in 0...1 { path.addLines([0, 2, 4, 6].map { corners[$0 + first] }); path.closeSubpath() }
        return path
    }
}

/// The beginning of a name, for a person.
struct Badge: View {
    let name: String
    var size: CGFloat = 30
    var body: some View {
        let letters = name.split(separator: " ").prefix(2).compactMap(\.first).map(String.init).joined()
        Text(letters.uppercased()).font(.system(size: size * 0.42, weight: .semibold)).foregroundStyle(Look.softInk)
            .frame(width: size, height: size).background(Look.soft, in: .circle)
    }
}
