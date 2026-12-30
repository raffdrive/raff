import SwiftUI

/// What iOS opens when somebody chooses Raff in the share menu of another app.
@objc(ShareController) final class ShareController: UIViewController {
    override func viewDidLoad() {
        super.viewDidLoad()
        let given = (extensionContext?.inputItems ?? []).compactMap { $0 as? NSExtensionItem }.flatMap { $0.attachments ?? [] }
        let page = UIHostingController(rootView: SharePage(given: Given(given)) { [weak self] in
            self?.extensionContext?.completeRequest(returningItems: nil)
        })
        switch Choices.one.now.theme {
        case .system: break
        case .light: overrideUserInterfaceStyle = .light
        case .dark: overrideUserInterfaceStyle = .dark
        }
        addChild(page)
        page.view.frame = view.bounds
        page.view.autoresizingMask = [.flexibleWidth, .flexibleHeight]
        view.addSubview(page.view)
        page.didMove(toParent: self)
    }
}
