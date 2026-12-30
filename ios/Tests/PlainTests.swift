import Foundation
import GRDB
import Testing

@testable import Raff

/// What needs no server and no screen.
struct PlainTests {
    @Test func namesStandInTheOrderPeopleExpect() {
        let sorted = ["File 10", "file 9", "Émile", "emil", "File 009", "zebra", "2024", "7"].sorted { placeOf($0) < placeOf($1) }
        #expect(sorted == ["7", "2024", "emil", "Émile", "File 009", "file 9", "File 10", "zebra"])
    }

    @Test func datesOfTheServerAreRead() {
        #expect(date("2026-12-30T01:02:03Z").timeIntervalSince1970 == 1_798_592_523)
        #expect(abs(date("2026-12-30T01:02:03.250481Z").timeIntervalSince1970 - 1_798_592_523.25) < 0.01)
        #expect(date("nonsense") == .distantPast)
    }

    @Test(arguments: [
        ("192.168.1.4", true), ("10.0.0.1", true), ("172.20.1.1", true), ("172.40.1.1", false), ("100.90.1.2", true),
        ("nas", true), ("nas.local", true), ("files.example.com", false), ("8.8.8.8", false), ("fd00::1", true),
    ])
    func onlyAtHomeItMayBeOpen(host: String, atHome: Bool) { #expect(isAtHome(host) == atHome) }

    @Test func aSearchIsTheSameAsOnTheWebsite() {
        let wanted = Wanted(text: "tax + 50%", filters: [.in: "abc", .type: "pdf"])
        #expect(Wanted.of(wanted.address) == wanted)
        #expect(Wanted.of("text=two+words").text == "two words")
        #expect(!Wanted(filters: [.in: "abc"]).isAsked)
    }

    @Test func whatBelongsTogetherIsThreeDaysAround() {
        let day = Calendar.current.date(from: DateComponents(year: 2026, month: 3, day: 1, hour: 12))!
        #expect(Wanted.around(day).filters[.date] == "2026-02-26..2026-03-04")
    }

    /// Screens only stay up to date because the database says what changed.
    @Test func everyTableTellsWhenItChanges() async throws {
        let store = try Store(at: .temporaryDirectory.appending(path: UUID().uuidString))
        for table in ["settings", "items", "known", "lists", "uploads", "photos", "kept"] {
            let withoutRows = try await store.base.read { try Bool.fetchOne($0, sql: "select wr from pragma_table_list where name = ?", arguments: [table]) }
            #expect(withoutRows == false, "\(table)")
        }
    }
}
