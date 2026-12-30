import AVKit
import SwiftUI

/// Films and music. The buttons are our own, because those of iOS come with bars of their own that lie below ours.
struct FilmPage: View {
    let item: Entry
    let isHere: Bool
    let edges: EdgeInsets
    @Binding var isBare: Bool
    @State private var film: Film?
    @State private var hasFailed = false

    var body: some View {
        ZStack {
            if hasFailed || !item.isPlayed {
                // Another app may know this kind. There is no reason to bring all of it here before somebody wants that.
                Nothing(title: item.name, text: t("no_preview")) {
                    Button(t("open_with"), systemImage: Icon.openWith) { raff.actions.send([item]) }.buttonStyle(.bordered)
                }
            } else if let film, item.what == .sound {
                VStack(spacing: 32) {
                    Picture(item: item, size: 220, isLarge: item.hasLarge)
                    FilmButtons(film: film, name: item.name)
                }
                .padding(edges).padding(.horizontal, 24)
            } else if let film {
                Screen(player: film.player).contentShape(.rect).onTapGesture { withAnimation { isBare.toggle() } }
                    .accessibilityElement().accessibilityLabel(item.name)
                if !isBare {
                    FilmButtons(film: film, name: item.name)
                        .padding(14).background(.regularMaterial, in: .rect(cornerRadius: 18)).padding(12).padding(edges)
                        .frame(maxHeight: .infinity, alignment: .bottom).transition(.opacity)
                }
            } else if let still = picture(of: item, isLarge: item.hasLarge) {
                Still(request: still).modifier(Breathing())
            }
        }
        .task(id: isHere) {
            guard isHere, item.isPlayed else { film?.player.pause(); return }
            if film == nil { film = make().map(Film.init) }
            // Also when the switch at the side is on silent: somebody pressed on a film.
            try? AVAudioSession.sharedInstance().setCategory(.playback)
            try? AVAudioSession.sharedInstance().setActive(true)
            film?.player.play()
            guard let now = film?.player.currentItem else { return }
            for await status in now.publisher(for: \.status).values where status == .failed { hasFailed = true }
        }
        .task(id: isHere && film != nil) { if isHere { await film?.follow() } }
        // Nothing lies over a film for long while it plays, and at its end there is a way on.
        .task(id: [isHere, isBare, film?.isPlaying == true, film?.isMoving == true]) {
            guard isHere, item.what == .video, let film else { return }
            if !film.isPlaying { return withAnimation { isBare = false } }
            if isBare || film.isMoving || UIAccessibility.isVoiceOverRunning { return }
            try? await Task.sleep(for: .seconds(3))
            if !Task.isCancelled, raff.asked == nil { withAnimation { isBare = true } }
        }
        .onDisappear { film?.player.pause() }
    }

    private func make() -> AVPlayer? {
        if let here = raff.copies.have(item) { return AVPlayer(url: here) }
        guard let api = try? raff.login.api else { return nil }
        let address = api.at("files/\(item.id)/content", ["version": item.version])
        return AVPlayer(playerItem: AVPlayerItem(asset: AVURLAsset(url: address, options: ["AVURLAssetHTTPHeaderFieldsKey": api.headers])))
    }
}

/// Where it is now, and how somebody goes somewhere else in it.
@Observable private final class Film {
    let player: AVPlayer
    var time = 0.0
    var isMoving = false
    private(set) var length = 0.0
    private(set) var isPlaying = true
    init(player: AVPlayer) { self.player = player }

    func follow() async {
        while !Task.isCancelled {
            let (now, all, plays) = (player.currentTime().seconds, player.currentItem?.duration.seconds ?? 0, player.timeControlStatus != .paused)
            if !isMoving, now.isFinite, now != time { time = now }
            if all.isFinite, all != length { length = all }
            if plays != isPlaying { isPlaying = plays }
            try? await Task.sleep(for: .milliseconds(200))
        }
    }

    func go(to second: Double) {
        time = min(max(second, 0), length)
        player.seek(to: CMTime(seconds: time, preferredTimescale: 600), toleranceBefore: .zero, toleranceAfter: .zero)
    }

    func press() {
        if isPlaying { return player.pause() }
        if time >= length - 0.2 { go(to: 0) }
        player.play()
    }
}

private struct FilmButtons: View {
    @Bindable var film: Film
    let name: String

    var body: some View {
        VStack(spacing: 10) {
            Slider(value: $film.time, in: 0...max(film.length, 0.1)) { film.isMoving = $0; if !$0 { film.go(to: film.time) } }
                .accessibilityLabel(name).accessibilityValue(clock(film.time))
            HStack(spacing: 0) {
                Text(clock(film.time)).frame(maxWidth: .infinity, alignment: .leading)
                HStack(spacing: 28) {
                    button("gobackward.10") { film.go(to: film.time - 10) }.font(.title2)
                    button(film.isPlaying ? "pause.fill" : "play.fill") { film.press() }.font(.largeTitle)
                    button("goforward.10") { film.go(to: film.time + 10) }.font(.title2)
                }
                HStack(spacing: 4) {
                    Text(clock(film.length))
                    OtherScreens().frame(width: 36, height: 44)
                }
                .frame(maxWidth: .infinity, alignment: .trailing)
            }
            .font(.footnote.monospacedDigit()).foregroundStyle(Look.mute)
        }
        // Time goes to the right in every language.
        .environment(\.layoutDirection, .leftToRight).frame(maxWidth: 480)
    }

    private func button(_ icon: String, _ action: @escaping () -> Void) -> some View {
        Button(action: action) { Image(systemName: icon).foregroundStyle(Look.ink).frame(width: 44, height: 44).contentShape(.rect) }
    }

    private func clock(_ seconds: Double) -> String {
        Duration.seconds(seconds).formatted(.time(pattern: seconds >= 3600 ? .hourMinuteSecond : .minuteSecond))
    }
}

private struct Screen: UIViewRepresentable {
    let player: AVPlayer
    final class Layer: UIView {
        override class var layerClass: AnyClass { AVPlayerLayer.self }
    }
    func makeUIView(context: Context) -> Layer { Layer() }
    func updateUIView(_ view: Layer, context: Context) { (view.layer as? AVPlayerLayer)?.player = player }
}

/// The television, and everything else that can show it.
private struct OtherScreens: UIViewRepresentable {
    func makeUIView(context: Context) -> AVRoutePickerView {
        let view = AVRoutePickerView()
        view.prioritizesVideoDevices = true
        view.tintColor = UIColor(Look.mute)
        return view
    }
    func updateUIView(_ view: AVRoutePickerView, context: Context) {}
}
