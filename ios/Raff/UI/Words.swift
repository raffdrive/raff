import Foundation

/// A text in the language of the phone. The texts are those of the Android app, see `made.ts`.
nonisolated func t(_ key: String, _ values: any CVarArg...) -> String {
    let text = Bundle.main.localizedString(forKey: key, value: nil, table: nil)
    return values.isEmpty ? text : String(format: text, locale: .current, arguments: values)
}

nonisolated enum Words {
    static func size(_ bytes: Int) -> String { Int64(bytes).formatted(.byteCount(style: .file, spellsOutZero: false)) }

    /// Several short things in one line. Each keeps its own direction, so an English name beside an Arabic date
    /// does not mix with it.
    static func line(_ parts: [String?]) -> String { parts.compactMap { $0 }.map { "\u{2068}\($0)\u{2069}" }.joined(separator: " · ") }

    static func number(_ number: Int) -> String { number.formatted() }

    /// Today only the time, and this year without the year.
    static func short(_ date: Date) -> String {
        let calendar = Calendar.current
        if calendar.isDateInToday(date) { return date.formatted(date: .omitted, time: .shortened) }
        if calendar.isDateInYesterday(date) { return t("yesterday") }
        let isThisYear = calendar.isDate(date, equalTo: .now, toGranularity: .year)
        return date.formatted(isThisYear ? .dateTime.day().month() : .dateTime.day().month().year())
    }

    static func long(_ date: Date) -> String { date.formatted(date: .long, time: .shortened) }

    /// "40 secs", "3 min". Not more exact than anybody can know it.
    static func roughly(_ seconds: Double) -> String {
        let (step, unit): (Double, Duration.UnitsFormatStyle.Unit) = switch seconds {
        case ..<55: (5, .seconds)
        case ..<5400: (60, .minutes)
        case ..<172_800: (3600, .hours)
        default: (86_400, .days)
        }
        let rounded = max(step, step == 5 ? (seconds / 5).rounded(.up) * 5 : (seconds / step).rounded() * step)
        return Duration.seconds(rounded).formatted(.units(allowed: [unit], width: .abbreviated))
    }
}

/// The server writes a date with or without parts of a second.
nonisolated func date(_ text: String) -> Date {
    (try? Date(text, strategy: .iso8601.year().month().day().time(includingFractionalSeconds: true).timeZone(separator: .omitted)))
        ?? (try? Date(text, strategy: .iso8601)) ?? .distantPast
}
