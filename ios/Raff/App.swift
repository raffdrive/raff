import BackgroundTasks
import GRDB
import Nuke
import SwiftUI

/// Everything that the screens share. There is one of it, as long as the app runs.
let raff = Raff()

@Observable final class Raff {
    let store: Store
    let login: Login
    let choices: Choices
    let files: Files
    let answers: Answers
    let copies: Copies
    let uploads: Uploads
    let photos: PhotoUpload
    let notices = Notices()
    let actions: Actions
    let search: Searches

    /// Where somebody is in every main place. Each keeps its own way, so nobody loses where they were.
    var tab = Tab.files
    var ways: [Tab: [Place]] = [:]
    /// The file that is open over everything, and those before and after it.
    var viewing: Viewing?
    /// What somebody asked about files, over everything else.
    var asked: Asked?

    init() {
        store = Raff.openStore()
        let login = Login(store)
        let api = { try login.api }
        self.login = login
        choices = Choices(store)
        files = Files(store, api) { login.wasLoggedOut() }
        answers = Answers(api)
        copies = Copies(files, api)
        uploads = Uploads(store, files, api)
        photos = PhotoUpload(store, uploads)
        actions = Actions(files, answers, notices, api)
        search = Searches(store, api)
        login.forgetAll = { [weak self] in await self?.forgetAll() }
        ImagePipeline.shared = ImagePipeline(configuration: .withDataCache(name: "pictures", sizeLimit: 250_000_000))
    }

    /// What waits to be uploaded stands only in there. So it is never deleted, whatever is wrong with it.
    private static func openStore() -> Store {
        let folder = URL.applicationSupportDirectory.appending(path: "store")
        do { return try Store(at: folder) } catch let error as DatabaseError where [.SQLITE_CORRUPT, .SQLITE_NOTADB].contains(error.resultCode) {
            // A broken file never gets better. It lies beside the new one, in case somebody misses something.
            let aside = URL.applicationSupportDirectory.appending(path: "store broken \(Int(Date.now.timeIntervalSince1970))")
            try? FileManager.default.moveItem(at: folder, to: aside)
        } catch {
            // No room on this iPhone, most likely. What is only a copy can go.
            for name in (try? FileManager.default.contentsOfDirectory(atPath: URL.cachesDirectory.path(percentEncoded: false))) ?? [] {
                try? FileManager.default.removeItem(at: .cachesDirectory.appending(path: name))
            }
        }
        // iOS can also start us before somebody unlocked the iPhone for the first time. Then it works the next time.
        do { return try Store(at: folder) } catch { fatalError("This iPhone does not let Raff save anything: \(error)") }
    }

    func open(_ place: Place) {
        viewing = nil
        guard ways[tab, default: []].last != place else { return }
        ways[tab, default: []].append(place)
    }

    /// Nobody stays in a folder that they have just deleted.
    func leave(_ gone: Set<String>) {
        for (tab, way) in ways {
            let at = way.firstIndex { if case .folder(let id, _) = $0 { gone.contains(id) } else { false } }
            if let at { ways[tab] = Array(way[..<at]) }
        }
    }

    private func forgetAll() async {
        (ways, viewing, asked, tab) = ([:], nil, nil, .files)
        await uploads.forgetAll()
        photos.forgetAll()
        copies.forgetAll()
        await files.forgetAll()
        answers.forgetAll()
        search.forgetAll()
        ImagePipeline.shared.cache.removeAll()
        await store.forgetAll()
    }
}

@main struct RaffApp: App {
    @UIApplicationDelegateAdaptor private var delegate: Delegate
    @Environment(\.scenePhase) private var phase

    var body: some Scene {
        WindowGroup {
            Root()
                .themed()
                .onChange(of: raff.choices.now.theme, initial: true) { dress() }
                .task(id: [phase == .active, raff.login.key != nil]) {
                    guard phase == .active, raff.login.key != nil else { return }
                    // Also when somebody has just logged in again.
                    raff.uploads.wakeUp()
                    raff.photos.look(afresh: true)
                    raff.copies.catchUp()
                    Task { try? await raff.login.lookAgain() }
                    await raff.files.follow()
                }
                .onChange(of: phase, initial: true) {
                    dress()
                    if phase == .background {
                        raff.uploads.handOver()
                        raff.photos.look()
                        raff.photos.plan()
                    }
                }
        }
    }
}

/// Menus and questions belong to the window, and only look at what it says.
func dress() {
    let style: UIUserInterfaceStyle = switch raff.choices.now.theme { case .system: .unspecified; case .light: .light; case .dark: .dark }
    for case let scene as UIWindowScene in UIApplication.shared.connectedScenes { scene.windows.forEach { $0.overrideUserInterfaceStyle = style } }
}

final class Delegate: NSObject, UIApplicationDelegate {
    func application(_ app: UIApplication, didFinishLaunchingWithOptions options: [UIApplication.LaunchOptionsKey: Any]?) -> Bool {
        raff.photos.register()
        // The circle of iOS while a list looks for something new. Ours are tiles, see `pulls`.
        UIRefreshControl.appearance().tintColor = .clear
        return true
    }

    /// Uploads went on while the app was closed, and iOS wants to know when we have seen it.
    func application(_ app: UIApplication, handleEventsForBackgroundURLSession id: String, completionHandler: @escaping () -> Void) {
        raff.uploads.line.whenSeen = completionHandler
    }
}

private struct Root: View {
    var body: some View {
        if raff.login.key == nil {
            LoginScreen()
        } else {
            Locked { Places() }
        }
    }
}
