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

extension View {
    func noticed() -> some View { modifier(NoticeLine()) }

    /// Everything that comes from below: with a handle, our colours, and lines that say what happened.
    func sheeted() -> some View { noticed().themed().presentationDragIndicator(.visible) }
}
