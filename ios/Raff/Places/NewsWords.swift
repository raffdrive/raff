import Foundation

nonisolated extension News {
    /// The same words as on the website.
    var title: String {
        let name = name ?? ""
        return switch kind {
        case .shared: t("news_shared", by ?? t("news_somebody"), name)
        case .newDevice: t("news_device", name)
        case .virus: t("news_virus", name)
        case .diskLow: t("news_disk_low")
        case .diskFull: t("news_disk_full")
        case .damaged: t("news_damaged", count ?? 1)
        case .scannerGone: t("news_scanner")
        case .unknown: name
        }
    }

    /// What it means, and what somebody can do.
    var text: String? {
        switch kind {
        case .shared, .unknown: nil
        case .newDevice: t("news_device_text")
        case .virus: t(item == nil ? "news_virus_other" : "news_virus_text")
        case .diskLow: t("news_disk_low_text")
        case .diskFull: t("news_disk_full_text")
        case .damaged: t("news_damaged_text")
        case .scannerGone: t("news_scanner_text")
        }
    }
}
