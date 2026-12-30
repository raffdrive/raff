import SwiftUI
import UserNotifications

/// News also when Raff is closed. They go from the server of somebody to a small relay, and from there to Apple,
/// who alone may wake an iPhone. Both only see that there is one: this iPhone has the only key.
@Observable final class Push {
    private(set) var isOn = Common.get(String.self, "push") != nil
    /// Somebody told iOS that Raff may show nothing.
    private(set) var isForbidden = false
    /// Where somebody has just moved the switch to, until it is done.
    private(set) var turning: Bool?
    @ObservationIgnored private var isBusy = false
    @ObservationIgnored private var tries = 0
    private(set) var trouble: (any Error)?
    private let api: () throws -> Api
    private var waiting: CheckedContinuation<Data, any Error>?

    init(_ api: @escaping () throws -> Api) { self.api = api }

    /// Who hands the messages of this app to Apple. Without one there are none.
    static let relay = (Bundle.main.infoDictionary?["RaffRelay"] as? String).flatMap { URL(string: $0) }.flatMap { $0.host() == nil ? nil : $0 }

    /// Whenever the app opens. Apple can give an iPhone another address, and the server may have forgotten it.
    func follow() {
        Task {
            await look()
            guard isOn, !isForbidden, !isBusy else { return }
            isBusy = true
            defer { isBusy = false }
            try? await signUp()
        }
    }

    private func look() async {
        isForbidden = await UNUserNotificationCenter.current().notificationSettings().authorizationStatus == .denied
    }

    func turn(_ on: Bool) {
        if turning != nil { return }
        (turning, trouble) = (on, nil)
        Task {
            defer { (turning, isBusy) = (nil, false) }
            // It may be signing up again just now.
            while isBusy { try? await Task.sleep(for: .milliseconds(100)) }
            isBusy = true
            do {
                if on {
                    isForbidden = (try? await UNUserNotificationCenter.current().requestAuthorization(options: [.alert, .sound])) != true
                    if isForbidden { return }
                    try await signUp()
                    raff.choices.now.offersPush = false // asked once
                } else {
                    try await api().tell("DELETE", "news/push")
                    end()
                }
            } catch { trouble = error }
        }
    }

    private func signUp() async throws {
        guard let relay = Self.relay, let account = raff.login.account else { return }
        let token = try await withCheckedThrowingContinuation { goOn in
            waiting?.resume(throwing: CancellationError())
            waiting = goOn
            UIApplication.shared.registerForRemoteNotifications()
            tries += 1
            Task { [tries] in
                // Without a network iOS says nothing at all.
                try? await Task.sleep(for: .seconds(20))
                if tries == self.tries { fail(URLError(.timedOut)) }
            }
        }
        let saved = PushKey.saved
        let key = saved ?? .new()
        let place = relay.appending(path: (Self.isTest ? "test/" : "") + token.map { String(format: "%02x", $0) }.joined()).absoluteString
        let there: MyPush = try await api().get("news/push")
        // Somebody else can have logged in while we waited.
        guard raff.login.account == account, raff.login.key != nil else { throw CancellationError() }
        if saved == nil || there.endpoint != place || Common.get(String.self, "push") != place {
            try await api().tell("PUT", "news/push", NewPush(auth: key.auth.base64Url, endpoint: place, key: key.open.base64Url))
        }
        key.save()
        Common.set("push", place)
        isOn = true
    }

    func take(_ token: Data) {
        waiting?.resume(returning: token)
        waiting = nil
    }

    func fail(_ error: any Error) {
        waiting?.resume(throwing: error)
        waiting = nil
    }

    /// Somebody pressed a message: what it is about, or else the list.
    func open(_ told: Told?) {
        if let told, told.others == 0, told.news.leads { raff.open(told.news) } else { raff.open(Place.news) }
    }

    private func end() {
        isOn = false
        Common.set("push", nil as String?)
        Keychain.save("push", nil)
        UIApplication.shared.unregisterForRemoteNotifications()
    }

    func forgetAll() {
        UNUserNotificationCenter.current().removeAllDeliveredNotifications()
        guard isOn else { return }
        end()
        raff.choices.now.offersPush = true
    }

    /// An app that did not come from the App Store has an address with Apple that only works for tests.
    private static let isTest: Bool = {
        guard let url = Bundle.main.url(forResource: "embedded", withExtension: "mobileprovision"), let data = try? Data(contentsOf: url) else { return false }
        return String(decoding: data, as: UTF8.self).contains(/<key>aps-environment<\/key>\s*<string>development/)
    }()
}

struct PushSwitch: View {
    @Environment(\.openURL) private var openURL
    var body: some View {
        let push = raff.push
        if Push.relay != nil {
            Toggle(isOn: Binding { push.turning ?? (push.isOn && !push.isForbidden) } set: { push.turn($0) }) {
                RowLabel(Icon.bell, t("push"), push.trouble.map(explain) ?? t(push.isForbidden ? "push_forbidden" : "push_text"))
            }
            .disabled(push.turning != nil)
            if push.isForbidden, let settings = URL(string: UIApplication.openNotificationSettingsURLString) { Button(t("push_settings")) { openURL(settings) } }
        }
    }
}

/// Asked once, above the list. After that it is in the settings.
struct PushOffer: View {
    var body: some View {
        let push = raff.push
        if Push.relay != nil, raff.choices.now.offersPush, !push.isOn {
            VStack(alignment: .leading, spacing: 10) {
                Text(t("push_offer")).foregroundStyle(Look.ink)
                if let trouble = push.trouble { Text(explain(trouble)).font(.footnote).foregroundStyle(Look.danger) }
                HStack(spacing: 20) {
                    Spacer()
                    Button(t("not_now")) { raff.choices.now.offersPush = false }
                    Button(t("switch_on")) { push.turn(true) }.fontWeight(.semibold).disabled(push.turning != nil)
                }
                .buttonStyle(.borderless)
                if push.turning != nil { Mosaic(done: 1).modifier(Breathing()) }
            }
            .padding(14).background(Look.panel, in: .rect(cornerRadius: 14)).listRowSeparator(.hidden).listRowInsets(.init(top: 8, leading: 16, bottom: 8, trailing: 16))
        }
    }
}
