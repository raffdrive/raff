import BackgroundTasks
import GRDB
import Nuke
import SwiftUI

/// Everything that the screens share. There is one of it, as long as the app runs.
let raff = Raff()

@Observable final class Raff {
    let store: Store
    let login: Login
    let choices = Choices.one
    let files: Files
    let answers: Answers
    let copies: Copies
    let uploads: Uploads
    let photos: PhotoUpload
    let notices = Notices()
    let actions: Actions
    let search: Searches
    let push: Push

    /// Where somebody is in every main place. Each keeps its own way, so nobody loses where they were.
    var tab = Tab.files
    var ways: [Tab: [Place]] = [:]
    /// The file that is open over everything, and those before and after it.
    var viewing: Viewing?
    /// What somebody asked about files, over everything else.
    var asked: Asked?

    init() {
        store = Raff.openStore()
        let login = Login()
        let api = { try login.api }
        self.login = login
        files = Files(store, api) { login.wasLoggedOut() }
        answers = Answers(api)
        copies = Copies(files, api)
        uploads = Uploads(store, files, api)
        photos = PhotoUpload(store, uploads)
        actions = Actions(files, answers, notices, api)
        search = Searches(store, api)
        push = Push(api)
        files.onNew = FilesDoor.tellNew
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
        // My files are where the first tab begins.
        if case .folder(let id, _) = place, id == login.account?.folder { (tab, ways[.files]) = (.files, []); return }
        guard ways[tab, default: []].last != place else { return }
        ways[tab, default: []].append(place)
    }

    /// The folder that is open, if it is one.
    var folder: String? {
        guard let place = ways[tab, default: []].last else { return tab == .files ? login.account?.folder : nil }
        if case .folder(let id, _) = place { return id }
        return nil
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
        push.forgetAll()
        Common.set("handed to", nil as Above?)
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
                .themed().environment(\.isOffline, raff.files.isOffline)
                .onChange(of: raff.choices.now.theme, initial: true) { dress() }
                .onChange(of: raff.login.account, initial: true) { FilesDoor.set() }
                .onChange(of: raff.choices.now.isLocked) { FilesDoor.set() }
                .task(id: [phase == .active, raff.login.key != nil]) {
                    if phase == .active { raff.push.follow() }
                    guard phase == .active, raff.login.key != nil else { return }
                    // Also when somebody has just logged in again.
                    Task { await raff.uploads.takeHanded() }
                    raff.uploads.wakeUp()
                    FilesDoor.set()
                    FilesDoor.tryAgain()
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
        UNUserNotificationCenter.current().delegate = self
        // The circle of iOS while a list looks for something new. Ours are tiles, see `pulls`.
        UIRefreshControl.appearance().tintColor = .clear
        return true
    }

    /// Uploads went on while the app was closed, and iOS wants to know when we have seen it.
    func application(_ app: UIApplication, handleEventsForBackgroundURLSession id: String, completionHandler: @escaping () -> Void) {
        guard id.hasPrefix(Handed.name) else { return raff.uploads.line.whenSeen = completionHandler }
        // What came through the share menu is there, or did not work.
        Task {
            await raff.uploads.takeHanded()
            await raff.uploads.line.settle()
            completionHandler()
        }
    }

    func application(_ app: UIApplication, didRegisterForRemoteNotificationsWithDeviceToken token: Data) { raff.push.take(token) }
    func application(_ app: UIApplication, didFailToRegisterForRemoteNotificationsWithError error: any Error) { raff.push.fail(error) }
    func application(_ app: UIApplication, didReceiveRemoteNotification info: [AnyHashable: Any]) async -> UIBackgroundFetchResult {
        raff.push.take(info)
        return .noData
    }
}

extension Delegate: UNUserNotificationCenterDelegate {
    /// Whoever has the app open sees it there.
    func userNotificationCenter(_ center: UNUserNotificationCenter, willPresent note: UNNotification) async -> UNNotificationPresentationOptions {
        Task { try? await raff.files.askNow() }
        return []
    }

    func userNotificationCenter(_ center: UNUserNotificationCenter, didReceive answer: UNNotificationResponse) async {
        raff.push.open(Told(answer.notification.request.content.userInfo))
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
