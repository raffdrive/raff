import Foundation

/// Why something did not work, in words that help.
func explain(_ error: any Error) -> String {
    switch error {
    case Trouble.refused(let status, let why):
        if status == 426 { return t("app_too_old") }
        if let why, !why.isEmpty { return why }
        if status == 429 { return t("too_many_tries") }
        if status == 507 { return t("no_room") }
        return t("server_problem")
    case Trouble.strange: return t("too_old")
    case Trouble.noRaff: return t("server_unknown")
    case Trouble.serverTooOld: return t("server_too_old")
    case Trouble.notLoggedIn: return t("logged_out")
    case Trouble.networkNotAllowed: return t("network_not_allowed")
    case Trouble.full: return t("phone_full")
    case Trouble.unreadable: return t("upload_unreadable")
    case let error as URLError where error.code == .timedOut: return t("slow_problem")
    case let error as CocoaError where error.code == .fileWriteOutOfSpace: return t("phone_full")
    default: return t("offline_problem")
    }
}

/// Somebody left the screen while it was asking, or did not want to show who they are. That is no trouble.
nonisolated func isCancelled(_ error: any Error) -> Bool {
    if case Trouble.refused(status: 428, _) = error { return true }
    return error is CancellationError || (error as? URLError)?.code == .cancelled
}
