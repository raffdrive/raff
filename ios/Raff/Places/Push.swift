import CryptoKit
import SwiftUI
import UserNotifications

/// What a server needs to send messages to this iPhone.
nonisolated struct Ticket: Codable {
    /// Where the server sends to.
    var place: String
    /// Only the relay and this iPhone know it. With it, the ticket can be withdrawn.
    var secret: String
    /// What it was made for: this iPhone, and the key of the server.
    var token: String
    var server: String
    var since = Date.now
    static let day = 86_400.0

    /// Whether nobody needs a new one. The server forgets a ticket that the relay does not take any more, so one that it does not have is no good.
    func isFine(_ token: String, _ there: MyPush) -> Bool {
        (self.token, server, place) == (token, there.key, there.endpoint) && abs(since.timeIntervalSinceNow) < 30 * Self.day
    }
}

/// News also when Raff is closed. They go from the server of somebody to a small relay, and from there to Apple,
/// who alone may wake an iPhone. Both only see that there is one: this iPhone has the only key.
///
/// The server never learns the address that this iPhone has with Apple, or it could send for ever. It gets a ticket
/// from the relay, which only works together with the key of that server. See relay/README.md.
@Observable final class Push {
    private(set) var isOn = Common.get(Ticket.self, "ticket") != nil
    /// Somebody told iOS that Raff may show nothing.
    private(set) var isForbidden = false
    /// Where somebody has just moved the switch to, until it is done.
    private(set) var turning: Bool?
    @ObservationIgnored private var isBusy = false
    @ObservationIgnored private var tries = 0
    private(set) var trouble: (any Error)?
    private let api: () throws -> Api
    private var waiting: CheckedContinuation<Data, any Error>?
    private var asked: (secret: String, goOn: CheckedContinuation<String, any Error>)?

    init(_ api: @escaping () throws -> Api) { self.api = api }

    /// Who hands the messages of this app to Apple. Without one there are none.
    static let relay = (Bundle.main.infoDictionary?["RaffRelay"] as? String).flatMap { URL(string: $0) }.flatMap { $0.host() == nil ? nil : $0 }

    /// Whenever the app opens. Apple can give an iPhone another address, and the server may have forgotten it.
    func follow() {
        Task {
            // As long as nobody is logged in, nobody can send. The switch stays as it is for when they are back.
            // Without our key this is a copy of another iPhone, which still needs the ticket.
            if raff.login.key == nil, PushKey.saved != nil, let ticket = Common.get(Ticket.self, "ticket") { drop(ticket) }
            await withdraw()
            guard raff.login.key != nil else { return }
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
                    // Also without the server: once the ticket is withdrawn, it forgets this iPhone by itself.
                    let api = try? self.api()
                    end()
                    try? await api?.tell("DELETE", "news/push")
                }
            } catch { trouble = error }
        }
    }

    private func signUp() async throws {
        guard let relay = Self.relay, let account = raff.login.account else { return }
        let token = try await token().map { String(format: "%02x", $0) }.joined()
        let saved = PushKey.saved
        let key = saved ?? .new()
        let there: MyPush = try await api().get("news/push")
        let old = Common.get(Ticket.self, "ticket")
        let ticket = if let old, old.isFine(token, there) { old } else { try await self.ticket(from: relay, token, there.key) }
        // Somebody else can have logged in while we waited.
        func check() throws {
            guard raff.login.account?.id == account.id, raff.login.account?.address == account.address, raff.login.key != nil else { throw CancellationError() }
        }
        if saved == nil || there.endpoint != ticket.place {
            do {
                try check()
                try await api().tell("PUT", "news/push", NewPush(auth: key.auth.base64Url, endpoint: ticket.place, key: key.open.base64Url))
                try check()
            } catch {
                if ticket.place != old?.place { drop(ticket) }
                throw error
            }
        }
        key.save()
        Common.set("ticket", ticket)
        isOn = true
        // If Apple gave another address, the old one is dead, or belongs to the iPhone that this one was copied from.
        if let old, old.place != ticket.place, old.token == token { drop(old) }
    }

    /// The address that Apple gave to this iPhone.
    private func token() async throws -> Data {
        try await withCheckedThrowingContinuation { goOn in
            waiting?.resume(throwing: CancellationError())
            waiting = goOn
            UIApplication.shared.registerForRemoteNotifications()
            failSoon()
        }
    }

    /// It comes back through Apple. So whoever only knows the address of an iPhone never gets one for it.
    private func ticket(from relay: URL, _ token: String, _ server: String) async throws -> Ticket {
        struct Ask: Encodable { var deviceToken, serverKey, secret: String; var isSandbox: Bool }
        let secret = SymmetricKey(size: .bits128).withUnsafeBytes { Data($0) }.base64Url
        var request = URLRequest(url: relay.appending(path: "ticket"), timeoutInterval: 20)
        request.httpMethod = "POST"
        request.httpBody = try JSONEncoder().encode(Ask(deviceToken: token, serverKey: server, secret: secret, isSandbox: Self.isSandbox))
        let ticket = try await withCheckedThrowingContinuation { goOn in
            asked?.goOn.resume(throwing: CancellationError())
            asked = (secret, goOn)
            failSoon()
            Task { [request] in
                do {
                    let (_, answer) = try await URLSession.shared.data(for: request)
                    if (answer as? HTTPURLResponse)?.statusCode != 201 { throw URLError(.badServerResponse) }
                } catch { if asked?.secret == secret { fail(error) } }
            }
        }
        return Ticket(place: relay.appending(path: ticket).absoluteString, secret: secret, token: token, server: server)
    }

    /// Without a network iOS says nothing at all.
    private func failSoon() {
        tries += 1
        Task { [tries] in
            try? await Task.sleep(for: .seconds(20))
            if tries == self.tries { fail(URLError(.timedOut)) }
        }
    }

    /// Nobody can send with it any more, also not a server that does not forget it. If that does not work now, it does the next time.
    private func drop(_ ticket: Ticket) {
        // After a year they are of no use to anybody.
        let old = (Common.get([Ticket].self, "old tickets") ?? []).filter { $0.since > .now - 365 * Ticket.day && $0.place != ticket.place }
        Common.set("old tickets", old + [ticket])
        Task { await withdraw() }
    }

    private func withdraw() async {
        for ticket in Common.get([Ticket].self, "old tickets") ?? [] {
            guard let url = URL(string: ticket.place) else { continue }
            var request = URLRequest(url: url, timeoutInterval: 20)
            request.httpMethod = "DELETE"
            request.setValue("Bearer \(ticket.secret)", forHTTPHeaderField: "Authorization")
            // 404: it is too old, or the relay does not know its own tickets any more.
            guard let (_, answer) = try? await URLSession.shared.data(for: request), [204, 404].contains((answer as? HTTPURLResponse)?.statusCode) else { continue }
            Common.set("old tickets", (Common.get([Ticket].self, "old tickets") ?? []).filter { $0.place != ticket.place })
        }
    }

    /// A message without anything to see. Only what we just asked for counts.
    func take(_ info: [AnyHashable: Any]) {
        guard let ticket = info["ticket"] as? String, let asked, info["secret"] as? String == asked.secret else { return }
        self.asked = nil
        asked.goOn.resume(returning: ticket)
    }

    func take(_ token: Data) {
        waiting?.resume(returning: token)
        waiting = nil
    }

    func fail(_ error: any Error) {
        waiting?.resume(throwing: error)
        asked?.goOn.resume(throwing: error)
        (waiting, asked) = (nil, nil)
    }

    /// Somebody pressed a message: what it is about, or else the list.
    func open(_ told: Told?) {
        if let told, told.others == 0, told.news.leads { raff.open(told.news) } else { raff.open(Place.news) }
    }

    private func end() {
        isOn = false
        if let ticket = Common.get(Ticket.self, "ticket") { drop(ticket) }
        Common.set("ticket", nil as Ticket?)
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
    private static let isSandbox: Bool = {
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
