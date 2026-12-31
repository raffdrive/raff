import SwiftUI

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
        /// Most things are over in a moment. Nobody has to read about those.
        var isEarly = false
    }
    private(set) var now: Notice?
    var shown: Notice? { now?.isEarly == false ? now : nil }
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

    /// With how much of it is done, and a way to stop it. `says` puts that into words too.
    func tellPart<T>(
        _ text: String, stop: (() -> Void)? = nil, says: ((Double) -> String)? = nil, _ work: (@escaping @MainActor @Sendable (Double) -> Void) async throws -> T
    ) async rethrows -> T {
        let notice = Notice(text: text, name: stop == nil ? nil : t("cancel"), action: stop, goesOn: true)
        showSoon(notice)
        defer { if now?.id == notice.id { withAnimation { now = nil } } }
        return try await work { [weak self] part in
            guard let self, now?.id == notice.id else { return }
            now?.part = part
            if let says { now?.text = says(part) }
        }
    }

    private func show(_ notice: Notice) {
        end?.cancel()
        withAnimation(.snappy) { now = notice }
    }

    private func showSoon(_ notice: Notice) {
        var early = notice
        early.isEarly = true
        show(early)
        end = Task {
            try? await Task.sleep(for: .milliseconds(500))
            if !Task.isCancelled, now?.id == notice.id { withAnimation(.snappy) { now?.isEarly = false } }
        }
    }

    func close() { withAnimation { now = nil } }
}

/// What it says, a way back, and how much of it is done.
struct NoticeText: View {
    let notice: Notices.Notice
    /// In a capsule there is only room for the most important.
    var isSmall = false

    var body: some View {
        VStack(spacing: isSmall ? 5 : 8) {
            HStack(spacing: 12) {
                Text(notice.text).font(.subheadline).frame(maxWidth: .infinity, alignment: .leading).lineLimit(!isSmall ? 3 : notice.goesOn ? 1 : 2).truncationMode(.middle)
                if let name = notice.name {
                    Button(name) { notice.action?(); raff.notices.close() }.fontWeight(.semibold)
                }
            }
            if let part = notice.part {
                Mosaic(done: part)
            } else if notice.goesOn { Mosaic(done: 1).modifier(Breathing()) }
        }
        .padding(.horizontal, isSmall ? 18 : 14).padding(.vertical, isSmall ? 0 : 14).contentShape(.rect)
        .onTapGesture { if !notice.goesOn { raff.notices.close() } }
    }
}

/// In the main places it stands above the bar at the bottom, as the uploads do.
struct NoticeBar: View {
    var body: some View {
        if let notice = raff.notices.shown {
            NoticeText(notice: notice).background(.bar).overlay(alignment: .top) { Divider() }.transition(.opacity)
        }
    }
}

/// Everywhere else it lies over the page.
private struct NoticeLine: ViewModifier {
    func body(content: Content) -> some View {
        content.overlay(alignment: .bottom) {
            if let notice = raff.notices.shown {
                NoticeText(notice: notice)
                    .background(.regularMaterial, in: .rect(cornerRadius: 14)).shadow(color: .black.opacity(0.15), radius: 8, y: 2)
                    .padding(.horizontal, 12).padding(.bottom, 84)
                    .transition(.move(edge: .bottom).combined(with: .opacity))
            }
        }
    }
}

extension View {
    func noticed() -> some View { modifier(NoticeLine()) }

    /// Everything that comes from below: with a handle, our colours, and lines that say what happened.
    func sheeted() -> some View { noticed().themed().presentationDragIndicator(.visible) }
}
