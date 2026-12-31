import Nuke
import NukeUI
import SwiftUI

/// A picture that does not move by itself.
struct Still: View {
    let request: ImageRequest
    var body: some View {
        LazyImage(request: request) { state in
            if let image = state.image { image.resizable().scaledToFit() } else { Color.clear }
        }
    }
}

/// First the small picture that is here already, then a sharp one. Two fingers make it larger.
struct PhotoPage: View {
    let item: Entry
    @Binding var isBare: Bool
    @Binding var isHeld: Bool
    @State private var image: UIImage?
    @State private var trouble: (any Error)?
    @State private var tries = 0
    @State private var part = 0.0

    var body: some View {
        ZStack {
            if let image {
                Zoom(image: image, isHeld: $isHeld) { withAnimation { isBare.toggle() } }
            } else if let trouble {
                TroubleNote(error: trouble) { tries += 1 }
            } else if let small = picture(of: item) {
                Still(request: small).modifier(Breathing())
            } else {
                Loading(item: item, part: part)
            }
        }
        .accessibilityElement(children: image == nil ? .contain : .ignore).accessibilityLabel(item.name).accessibilityAddTraits(.isImage)
        .task(id: "\(item.version ?? "") \(tries)") { await load() }
    }

    private func load() async {
        trouble = nil
        let pipeline = ImagePipeline.shared
        if let small = picture(of: item), let known = pipeline.cache[small]?.image, image == nil { image = known }
        do { image = try await sharp(item) { part = $0 } } catch { if image == nil, !isCancelled(error) { trouble = error } }
    }
}

/// The picture as sharp as somebody can see it.
func sharp(_ item: Entry, tell: @escaping @MainActor @Sendable (Double) -> Void = { _ in }) async throws -> UIImage {
    if let here = raff.copies.have(item), item.isDrawn, let whole = await draw(here) { return whole }
    if let large = picture(of: item, isLarge: true) { return try await ImagePipeline.shared.image(for: large) }
    if item.isDrawn, let whole = await draw(try await raff.copies.get(item, tell: tell)) { return whole }
    if let small = picture(of: item) { return try await ImagePipeline.shared.image(for: small) }
    throw Trouble.unreadable
}

/// As large as somebody can see it, even if a camera made it much larger.
@concurrent private nonisolated func draw(_ file: URL) async -> UIImage? {
    let how: [CFString: Any] = [
        kCGImageSourceCreateThumbnailFromImageAlways: true, kCGImageSourceCreateThumbnailWithTransform: true,
        kCGImageSourceShouldCacheImmediately: true, kCGImageSourceThumbnailMaxPixelSize: 4096,
    ]
    guard let source = CGImageSourceCreateWithURL(file as CFURL, nil) else { return nil }
    if CGImageSourceGetCount(source) > 1, file.pathExtension.lowercased() == "gif" { return moving(source) }
    return CGImageSourceCreateThumbnailAtIndex(source, 0, how as CFDictionary).map { UIImage(cgImage: $0) }
}

private nonisolated func moving(_ source: CGImageSource) -> UIImage? {
    let count = min(CGImageSourceGetCount(source), 300)
    var time = 0.0
    let all = (0..<count).compactMap { index -> UIImage? in
        let about = CGImageSourceCopyPropertiesAtIndex(source, index, nil) as? [CFString: Any]
        let gif = about?[kCGImagePropertyGIFDictionary] as? [CFString: Any]
        time += max(gif?[kCGImagePropertyGIFUnclampedDelayTime] as? Double ?? 0.1, 0.02)
        return CGImageSourceCreateImageAtIndex(source, index, nil).map { UIImage(cgImage: $0) }
    }
    return UIImage.animatedImage(with: all, duration: time)
}

/// Moves and grows like the pictures in Photos.
private struct Zoom: UIViewRepresentable {
    let image: UIImage
    @Binding var isHeld: Bool
    let onTap: () -> Void

    func makeCoordinator() -> Coordinator { Coordinator(self) }

    func makeUIView(context: Context) -> ZoomView {
        let view = ZoomView()
        view.delegate = context.coordinator
        let twice = UITapGestureRecognizer(target: context.coordinator, action: #selector(Coordinator.twice))
        twice.numberOfTapsRequired = 2
        let once = UITapGestureRecognizer(target: context.coordinator, action: #selector(Coordinator.once))
        once.require(toFail: twice)
        view.addGestureRecognizer(twice)
        view.addGestureRecognizer(once)
        return view
    }

    func updateUIView(_ view: ZoomView, context: Context) {
        context.coordinator.parent = self
        if view.picture.image !== image { view.show(image) }
    }

    final class Coordinator: NSObject, UIScrollViewDelegate {
        var parent: Zoom
        init(_ parent: Zoom) { self.parent = parent }
        func viewForZooming(in view: UIScrollView) -> UIView? { (view as? ZoomView)?.picture }
        func scrollViewDidZoom(_ view: UIScrollView) { (view as? ZoomView)?.centre() }
        func scrollViewDidEndZooming(_ view: UIScrollView, with: UIView?, atScale scale: CGFloat) { parent.isHeld = scale > 1.01 }
        @objc func once() { parent.onTap() }
        @objc func twice(_ tap: UITapGestureRecognizer) {
            guard let view = tap.view as? ZoomView else { return }
            if view.zoomScale > 1.01 {
                view.setZoomScale(1, animated: true)
            } else {
                let at = tap.location(in: view.picture)
                view.zoom(to: CGRect(x: at.x - view.bounds.width / 6, y: at.y - view.bounds.height / 6, width: view.bounds.width / 3, height: view.bounds.height / 3), animated: true)
            }
        }
    }
}

private final class ZoomView: UIScrollView {
    let picture = UIImageView()
    private var size = CGSize.zero

    init() {
        super.init(frame: .zero)
        (maximumZoomScale, showsVerticalScrollIndicator, showsHorizontalScrollIndicator) = (8, false, false)
        contentInsetAdjustmentBehavior = .never
        addSubview(picture)
    }

    required init?(coder: NSCoder) { nil }

    func show(_ image: UIImage) {
        let isSame = picture.image.map { abs($0.size.width / $0.size.height - image.size.width / image.size.height) < 0.02 } ?? false
        picture.image = image
        // A sharper one of the same picture stays as large as somebody made it.
        if !isSame { size = .zero; setNeedsLayout() }
    }

    override func layoutSubviews() {
        super.layoutSubviews()
        guard size != bounds.size, bounds.width > 0, let image = picture.image else { return }
        size = bounds.size
        zoomScale = 1
        let scale = min(bounds.width / image.size.width, bounds.height / image.size.height)
        picture.frame = CGRect(x: 0, y: 0, width: image.size.width * scale, height: image.size.height * scale)
        contentSize = picture.frame.size
        centre()
    }

    func centre() {
        let (x, y) = (max(0, (bounds.width - picture.frame.width) / 2), max(0, (bounds.height - picture.frame.height) / 2))
        contentInset = UIEdgeInsets(top: y, left: x, bottom: y, right: x)
    }
}
