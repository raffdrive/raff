import SwiftUI

/// The first thing that somebody sees: where is your Raff?
struct LoginScreen: View {
    @State private var typed = raff.login.account?.address.absoluteString ?? ""
    @State private var door: Door?
    @State private var isBusy = false
    @State private var trouble: String?
    @FocusState private var isTyping: Bool

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 16) {
                Logo().frame(width: 56, height: 56).padding(.bottom, 12)
                if raff.login.account == nil {
                    Text(t("server_title")).font(.title.bold())
                    Text(t("server_text")).foregroundStyle(Look.mute)
                } else {
                    Text(t("logged_out")).font(.title2.bold())
                }
                TextField(t("server_address"), text: $typed, prompt: Text(t("server_example")))
                    .keyboardType(.asciiCapable).textContentType(.URL).textInputAutocapitalization(.never)
                    .autocorrectionDisabled().submitLabel(.go).focused($isTyping).onSubmit(go)
                    .padding(14).background(Look.paper, in: .rect(cornerRadius: 12))
                    .overlay { RoundedRectangle(cornerRadius: 12).stroke(isTyping ? Look.accent : Look.field) }
                    .onChange(of: typed) { (door, trouble) = (nil, nil) }
                if let trouble { Text(trouble).foregroundStyle(Look.danger).accessibilityAddTraits(.updatesFrequently) }
                if let door, door.isOpenToAll { Text(t("server_open")).foregroundStyle(Look.ink) }
                MainButton(door == nil ? t("go_on") : t("go_on_anyway"), isBusy: isBusy, action: go)
                    .disabled(typed.trimmingCharacters(in: .whitespaces).isEmpty)
            }
            .padding(24).frame(maxWidth: 480).frame(maxWidth: .infinity)
        }
        .scrollBounceBehavior(.basedOnSize).background(Look.paper)
    }

    private func go() {
        guard !isBusy else { return }
        (isBusy, trouble) = (true, nil)
        Task {
            defer { isBusy = false }
            do {
                let found = if let door { door } else { try await findDoor(typed) }
                if !found.start.isSetUp {
                    trouble = t("server_new")
                } else if found.isOpenToAll, door == nil {
                    door = found // They have to see first that others can read along.
                } else {
                    _ = try await raff.login.enter(found)
                }
            } catch {
                let isAway = error is URLError
                trouble = isAway && raff.login.account == nil ? t("server_unreachable") : explain(error)
            }
        }
    }
}
