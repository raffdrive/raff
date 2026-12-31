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

    @Test func theDaysOfASearchAreThoseOfThisPlace() {
        let days = [1, 4].map { Calendar.current.date(from: DateComponents(year: 2026, month: 3, day: $0, hour: 12))! }
        #expect(Wanted.days(days[0], days[1]) == "2026-03-01..2026-03-04")
        #expect(Wanted.days(days[0], days[0]) == "2026-03-01")
    }

    @Test func aPictureTurnsWithItsPart() {
        var changes = PhotoChanges()
        changes.part = Part(left: 0.1, top: 0.2, right: 0.5, bottom: 0.6)
        let before = changes
        for _ in 0..<4 { changes.turn(1) }
        #expect(abs(changes.part.left - 0.1) < 1e-9 && abs(changes.part.bottom - 0.6) < 1e-9 && changes.turns == 0)
        changes = before
        changes.turn(1)
        #expect(changes.left(of: CGSize(width: 400, height: 300), 1) == CGSize(width: 120, height: 160))
        // To the right and then in the mirror is the same as in the mirror and then to the left.
        changes.mirror()
        #expect(changes.isMirrored && changes.turns == 3)
        #expect(changes.edit("v", CGSize(width: 400, height: 300)).width == nil)
    }

    @Test func aPartStaysInItsPicture() {
        let size = CGSize(width: 300, height: 300)
        let part = Part(left: 0.2, top: 0.2, right: 0.8, bottom: 0.8)
        #expect(part.handle(at: CGPoint(x: 62, y: 238), in: size) == .init(across: -1, down: 1))
        #expect(part.handle(at: CGPoint(x: 150, y: 150), in: size) == .init())
        #expect(part.pulled(.init(across: 1, down: 0), 5, 5) == Part(left: 0.2, top: 0.2, right: 1, bottom: 0.8))
        #expect(part.pulled(.init(), -5, 0).left == 0)
        #expect(part.pulled(.init(across: -1, down: 0), 5, 0).width > 0)
    }

    @Test func columnsHaveLetters() { #expect([0, 25, 26, 701, 702].map(lettersOf) == ["A", "Z", "AA", "ZZ", "AAA"]) }

    /// The example of the standard itself, RFC 8291.
    @Test func onlyTheRightKeyOpensAMessage() throws {
        func data(_ text: String) -> Data {
            let plain = text.replacing("-", with: "+").replacing("_", with: "/")
            return Data(base64Encoded: plain + String(repeating: "=", count: (4 - plain.count % 4) % 4))!
        }
        let key = PushKey(secret: data("q1dXpw3UpT5VOmu_cf_v6ih07Aems3njxI-JWgLcM94"), auth: data("BTBZMqHH6r4Tts7J_aSIgg"))
        let message = data(
            "DGv6ra1nlYgDCS1FRnbzlwAAEABBBP4z9KsN6nGRTbVYI_c7VJSPQTBtkgcy27mlmlMoZIIgDll6e3vCYLocInmYWAmS6TlzAC8wEqKK6PBru3jl7A_yl95bQpu6cVPTpK4Mqgkf1CXztLVBSt2Ks3oZwbuwXPXLWyouBWLVWGNWQexSgSxsj_Qulcy4a-fN")
        #expect(try key.unlock(message) == Data("When I grow up, I want to be a watermelon".utf8))
        #expect(throws: (any Error).self) { try PushKey.new().unlock(message) }
        for count in [0, 20, 21, 86, message.count - 1] { #expect(throws: (any Error).self) { try key.unlock(message.prefix(count)) } }
    }

    /// Otherwise there are no messages, and nobody notices.
    @Test func aTicketIsOnlyGoodIfTheServerStillHasIt() {
        var ticket = Ticket(place: "https://relay.example/a", secret: "s", token: "1", server: "key")
        let there = MyPush(endpoint: ticket.place, key: "key")
        #expect(ticket.isFine("1", there))
        #expect(!ticket.isFine("2", there))
        #expect(!ticket.isFine("1", MyPush(endpoint: ticket.place, key: "another")))
        #expect(!ticket.isFine("1", MyPush(endpoint: nil, key: "key")))
        ticket.since = .now - 31 * Ticket.day
        #expect(!ticket.isFine("1", there))
    }

    @Test func aMessageSaysWhatHappened() throws {
        let text = #"{"id":"1","kind":"shared","at":"2026-12-30T01:02:03Z","by":"Sam","item":"2","isFolder":false,"name":"Taxes.pdf","isSeen":false,"others":2}"#
        let told = try #require(Told(Data(text.utf8)))
        #expect(told.others == 2 && told.title.contains("Sam") && told.title.contains("3"))
        #expect(Told(told.info)?.news == told.news)
        #expect(Told(Data(text.replacing("shared", with: "somethingNew").utf8)) == nil)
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
