import SwiftUI

/// Files beside each other, one at a time. A `ScrollView` with pages sometimes shows another one than it says:
/// the first instead of the second, or the one after the next when one is removed.
struct Pager<Page: View>: UIViewControllerRepresentable {
    let ids: [String]
    @Binding var here: String?
    let isHeld: Bool
    @ViewBuilder let page: (String) -> Page

    func makeCoordinator() -> Turner { Turner(self) }

    func makeUIViewController(context: Context) -> UIPageViewController {
        let pages = UIPageViewController(transitionStyle: .scroll, navigationOrientation: .horizontal, options: [.interPageSpacing: 16])
        (pages.dataSource, pages.delegate) = (context.coordinator, context.coordinator)
        if let here { pages.setViewControllers([context.coordinator.screen(here)], direction: .forward, animated: false) }
        return pages
    }

    func updateUIViewController(_ pages: UIPageViewController, context: Context) { context.coordinator.update(pages, self) }

    final class Screen: UIHostingController<Page> {
        let id: String
        init(_ id: String, _ page: Page) {
            self.id = id
            super.init(rootView: page)
            // Every page knows itself where the bars end.
            safeAreaRegions = []
            view.backgroundColor = .clear
        }
        @available(*, unavailable) required dynamic init?(coder: NSCoder) { nil }
        // Without this line here and below, Swift 6.2 crashes when it builds the app for the store.
        nonisolated deinit {}
    }

    final class Turner: NSObject, UIPageViewControllerDataSource, UIPageViewControllerDelegate {
        private var now: Pager
        /// The one that is shown, and those beside it.
        private var screens: [String: Screen] = [:]
        private var isTurning = false

        init(_ now: Pager) { self.now = now }
        nonisolated deinit {}

        func screen(_ id: String) -> Screen {
            if let known = screens[id] { return known }
            let new = Screen(id, now.page(id))
            screens[id] = new
            return new
        }

        func update(_ pages: UIPageViewController, _ new: Pager) {
            let old = now
            now = new
            for case let list as UIScrollView in pages.view.subviews where list.isScrollEnabled == new.isHeld { list.isScrollEnabled = !new.isHeld }
            for (id, screen) in screens { screen.rootView = new.page(id) }
            let shown = (pages.viewControllers?.first as? Screen)?.id
            if let here = new.here, new.ids.contains(here), here != shown, !isTurning {
                let isForward = old.ids.firstIndex(of: here) ?? 0 >= shown.flatMap { old.ids.firstIndex(of: $0) } ?? 0
                isTurning = true
                pages.setViewControllers([screen(here)], direction: isForward ? .forward : .reverse, animated: true) { [weak self, weak pages] _ in
                    self?.isTurning = false
                    if let pages { self?.forget(pages) }
                }
            } else if old.ids != new.ids, !isTurning { forget(pages) }
        }

        /// It remembers what was beside this one, and that can be something else now. While it still turns, it would show nothing.
        private func forget(_ pages: UIPageViewController) {
            Task { [weak self, weak pages] in
                guard let self, let pages, !isTurning, let here = now.here, now.ids.contains(here) else { return }
                pages.setViewControllers([screen(here)], direction: .forward, animated: false)
                keepNear(here)
            }
        }

        private func keepNear(_ id: String) {
            guard let at = now.ids.firstIndex(of: id) else { return }
            let near = now.ids[max(at - 1, 0)...min(at + 1, now.ids.count - 1)]
            screens = screens.filter { near.contains($0.key) }
        }

        private func beside(_ controller: UIViewController, _ step: Int) -> Screen? {
            guard let id = (controller as? Screen)?.id, let at = now.ids.firstIndex(of: id), now.ids.indices.contains(at + step) else { return nil }
            return screen(now.ids[at + step])
        }

        func pageViewController(_ pages: UIPageViewController, viewControllerBefore it: UIViewController) -> UIViewController? { beside(it, -1) }
        func pageViewController(_ pages: UIPageViewController, viewControllerAfter it: UIViewController) -> UIViewController? { beside(it, 1) }

        func pageViewController(_ pages: UIPageViewController, didFinishAnimating _: Bool, previousViewControllers _: [UIViewController], transitionCompleted isDone: Bool) {
            guard isDone, let id = (pages.viewControllers?.first as? Screen)?.id else { return }
            now.here = id
            keepNear(id)
        }
    }
}
