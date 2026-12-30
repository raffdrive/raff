import LocalAuthentication
import SwiftUI

/// Only who can unlock this iPhone gets in: with a face, a finger, or its code.
@Observable final class Lock {
    static let one = Lock()
    /// Somebody showed a moment ago that this is their iPhone.
    var isOpen = false { didSet { if isOpen { wasOpen = true } } }
    private(set) var wasOpen = false
    /// The app is on the screen.
    private(set) var isHere = false
    @ObservationIgnored private var leftAt: ContinuousClock.Instant?
    @ObservationIgnored private var isAsking = false

    /// Nothing if this iPhone has no code.
    func ask() async -> Bool? {
        let question = LAContext()
        guard question.canEvaluatePolicy(.deviceOwnerAuthentication, error: nil) else { return nil }
        if isAsking { return false }
        isAsking = true
        defer { isAsking = false }
        return (try? await question.evaluatePolicy(.deviceOwnerAuthentication, localizedReason: t("lock_title"))) == true
    }

    /// Whoever only took a photo or picked a file meanwhile is still the same person.
    func sceneIs(_ phase: ScenePhase) {
        isHere = phase == .active
        if phase == .background { leftAt = .now }
        if phase == .active, let leftAt {
            if ContinuousClock.now - leftAt > .seconds(60) { isOpen = false }
            self.leftAt = nil
        }
    }
}

/// What is behind the lock, if there is one. Whoever comes back finds everything as it was.
struct Locked<Content: View>: View {
    @ViewBuilder let content: Content
    @Environment(\.scenePhase) private var phase

    var body: some View {
        let lock = Lock.one
        let isLocked = raff.choices.now.isLocked
        // The list of open apps shows a small picture of each one. Not of this one.
        let isCovered = isLocked && (!lock.isOpen || phase != .active)
        // Nothing is read from the server and nothing drawn before somebody was in once.
        Group { if isLocked, !lock.wasOpen { Look.paper.ignoresSafeArea() } else { content } }
            .onChange(of: phase, initial: true) { lock.sceneIs(phase) }
            .onChange(of: isCovered, initial: true) { Cover.one.show(isCovered) }
            .onDisappear { Cover.one.show(false) }
    }
}

/// It lies in a window of its own, above every file, sheet and question that may be open.
final class Cover {
    static let one = Cover()
    private var window: UIWindow?

    func show(_ isShown: Bool) {
        guard isShown else {
            window?.isHidden = true
            window = nil
            return
        }
        guard window == nil, let scene = UIApplication.shared.connectedScenes.compactMap({ $0 as? UIWindowScene }).first else { return }
        scene.windows.forEach { $0.endEditing(true) }
        let new = UIWindow(windowScene: scene)
        new.windowLevel = .alert + 1
        new.rootViewController = UIHostingController(rootView: Closed().themed())
        new.accessibilityViewIsModal = true
        new.isHidden = false
        window = new
        dress()
    }

    private struct Closed: View {
        var body: some View {
            let isClosed = !Lock.one.isOpen
            VStack(spacing: 24) {
                Logo().frame(width: 72, height: 72)
                if isClosed {
                    Text(t("locked")).font(.headline).foregroundStyle(Look.ink)
                    MainButton(t("lock_title")) { Task { await open() } }.frame(width: 220)
                }
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity).background(Look.paper)
            .task(id: Lock.one.isHere && isClosed) { if Lock.one.isHere, isClosed { await open() } }
        }

        /// Without a code on this iPhone there is nothing to ask for.
        private func open() async { if await Lock.one.ask() != false { Lock.one.isOpen = true } }
    }
}

struct LockSwitch: View {
    var body: some View {
        Toggle(isOn: Binding { raff.choices.now.isLocked } set: { isOn in
            // Turning it on or off needs the same as getting in.
            Task {
                switch await Lock.one.ask() {
                case true: (Lock.one.isOpen, raff.choices.now.isLocked) = (true, isOn)
                case nil where isOn: raff.notices.tell(t("lock_here_none"))
                case nil: raff.choices.now.isLocked = false
                default: break
                }
            }
        }) { RowLabel(Icon.lock, t("lock_here"), t("lock_here_hint")) }
    }
}
