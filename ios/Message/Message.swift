import UserNotifications

/// iOS wakes this for every message, before somebody sees it. It opens it and makes the words, in the language of
/// this iPhone. If that does not work, iOS shows only that there is something.
final class Message: UNNotificationServiceExtension {
    override func didReceive(_ request: UNNotificationRequest, withContentHandler show: @escaping (UNNotificationContent) -> Void) {
        guard let locked = request.content.userInfo["message"] as? String, let data = Data(base64Encoded: locked), let open = try? PushKey.saved?.unlock(data),
            let told = Told(open), let content = request.content.mutableCopy() as? UNMutableNotificationContent
        else { return show(request.content) }
        // iOS cuts a title after one line, so a sentence without anything below it stands there itself.
        let text = told.news.text
        content.title = text == nil ? "" : told.title
        content.body = text ?? told.title
        content.userInfo = told.info
        show(content)
    }
}
