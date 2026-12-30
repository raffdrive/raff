import SwiftUI

extension Filter {
    var name: String {
        switch self {
        case .in: t("place")
        case .type: t("filter_type")
        case .date: t("changed")
        case .opened: t("link_opened")
        case .by: t("changed_by")
        case .from: t("shared_by")
        case .tag: t("tags")
        case .size: t("size")
        case .like: t("similar_files")
        case .starred, .unknown: t("starred")
        }
    }
    static let withDays: Set<Filter> = [.date, .opened]
    static let inOrder: [Filter] = [.like, .in, .type, .date, .opened, .by, .from, .tag, .size, .starred]
}

/// What is on, and what else there is to choose. One row that goes on at the side.
struct FilterBar: View {
    @Binding var wanted: Wanted
    let about: AboutSearch?
    /// The list below says already that something went wrong.
    let isSaid: Bool
    let again: () -> Void
    @State private var choosing: Filter?

    var body: some View {
        let narrow = about?.narrow
        ScrollView(.horizontal) {
            HStack(spacing: 8) {
                ForEach(Filter.inOrder.filter { wanted.filters[$0] != nil }, id: \.self) { filter in
                    let value = wanted.filters[filter] ?? ""
                    let said = narrow?.active.first { $0.filter == filter && $0.value == value }?.label
                    let name = said ?? raff.search.names[value] ?? filter.name
                    let canChange = filter != .starred && filter != .like && narrow != nil
                    HStack(spacing: 0) {
                        Button { if canChange { choosing = filter } } label: {
                            Text(name).fontWeight(.semibold).foregroundStyle(Look.ink).lineLimit(1).frame(maxWidth: 220).fixedSize()
                                .padding(.leading, 14).frame(minHeight: 44).contentShape(.rect)
                        }
                        Button { wanted.filters[filter] = nil } label: {
                            Image(systemName: Icon.close).imageScale(.small).foregroundStyle(Look.mute).frame(width: 40, height: 44).contentShape(.rect)
                        }
                        .accessibilityLabel(t("filter_remove", name))
                    }
                    // A finger needs more room than the eye.
                    .background { Capsule().fill(Look.selected).padding(.vertical, 4) }
                }
                ForEach((narrow?.menus ?? []).filter { wanted.filters[$0.filter] == nil && $0.filter != .unknown }, id: \.filter) { menu in
                    let filter = menu.filter
                    Button { if filter == .starred { wanted.filters[filter] = "true" } else { choosing = filter } } label: {
                        HStack(spacing: 6) {
                            Text(filter.name)
                            Image(systemName: filter == .starred ? Icon.star : "chevron.down").imageScale(.small)
                        }
                        .foregroundStyle(Look.mute).padding(.horizontal, 14).frame(minHeight: 44).contentShape(.rect)
                        .overlay { Capsule().stroke(Look.field).padding(.vertical, 4) }
                    }
                }
                if about == nil {
                    Bones { HStack(spacing: 8) { ForEach([76, 104, 112, 90], id: \.self) { Bone(width: $0, height: 36) } }.frame(height: 44) }
                } else if let trouble = about?.trouble, !isGone(trouble), !isSaid, !raff.files.isOffline {
                    Button(t("try_again"), action: again).buttonStyle(.bordered)
                    Text(explain(trouble)).foregroundStyle(Look.danger)
                }
            }
            .frame(minHeight: 44).buttonStyle(.plain).font(.subheadline).padding(.horizontal, 16).padding(.vertical, 4)
        }
        // They would slide over each other.
        .scrollIndicators(.hidden).transaction { $0.animation = nil }
        .sheet(item: $choosing) { filter in Choose(filter: filter, wanted: $wanted, narrow: narrow).sheeted() }
    }
}

extension Filter: Identifiable { var id: String { rawValue } }

/// One filter, with how much each choice leaves.
private struct Choose: View {
    let filter: Filter
    @Binding var wanted: Wanted
    let narrow: Narrow?
    @State private var asksDays = false
    @State private var days: Set<DateComponents> = []
    @Environment(\.dismiss) private var close
    @Environment(\.calendar) private var calendar

    var body: some View {
        let chosen = wanted.filters[filter]
        let all = narrow?.menus.first { $0.filter == filter }?.choices ?? []
        // It is still there if nothing fits, or if somebody chose their own days.
        let mine = chosen.flatMap { raff.search.names[$0] }.flatMap { name in all.contains { $0.value == chosen } ? nil : Choice(count: narrow?.count ?? 0, label: name, value: chosen ?? "") }
        NavigationStack {
            Group {
                if asksDays {
                    // Two days and everything between them. Whoever only presses one means that one.
                    MultiDatePicker(t("days_title"), selection: Binding(get: { between }, set: { press($0) }), in: ..<Date.now.addingTimeInterval(86400)).padding()
                        .frame(maxHeight: .infinity, alignment: .top)
                } else {
                    Groups {
                        ForEach([mine].compactMap { $0 } + all, id: \.value) { one in
                            Button {
                                raff.search.names[one.value] = one.label
                                wanted.filters[filter] = one.value
                                close()
                            } label: {
                                LabeledContent { Text(countOf(one.count, narrow?.isMore == true)) } label: {
                                    HStack {
                                        Text(one.label).foregroundStyle(Look.ink)
                                        if one.value == chosen { Image(systemName: Icon.check).foregroundStyle(Look.accent) }
                                    }
                                }
                            }
                            .accessibilityAddTraits(one.value == chosen ? .isSelected : [])
                        }
                        if Filter.withDays.contains(filter) { Button(t("days_own")) { asksDays = true } }
                    }
                }
            }
            .navigationTitle(asksDays ? t("days_title") : filter.name).navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button(t("close"), systemImage: Icon.close) { close() } }
                if asksDays {
                    ToolbarItem(placement: .confirmationAction) {
                        Button(t("days_choose")) {
                            let ends = days.compactMap(calendar.date).sorted()
                            guard let from = ends.first, let until = ends.last else { return }
                            let value = Wanted.days(from, until)
                            raff.search.names[value] = from == until ? Words.short(from) : "\(Words.short(from)) – \(Words.short(until))"
                            wanted.filters[filter] = value
                            close()
                        }
                        .disabled(days.isEmpty)
                    }
                }
            }
        }
        .presentationDetents(asksDays ? [.large] : [.medium, .large])
    }

    /// Both ends, and all days between them.
    private var between: Set<DateComponents> {
        let ends = days.compactMap(calendar.date).sorted()
        guard let first = ends.first, let last = ends.last, first < last else { return days }
        let count = calendar.dateComponents([.day], from: first, to: last).day ?? 0
        return Set((0...min(count, 4000)).compactMap { calendar.date(byAdding: .day, value: $0, to: first) }.map(plain))
    }

    private func plain(_ day: Date) -> DateComponents { calendar.dateComponents([.calendar, .era, .year, .month, .day], from: day) }

    private func press(_ new: Set<DateComponents>) {
        guard let pressed = new.symmetricDifference(between).first else { return }
        days = days.count == 1 ? days.union([pressed]) : [pressed]
    }
}
