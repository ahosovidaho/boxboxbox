import BoxCore
import SwiftUI

/// The driving page: header with the state of the data and the mode, under it the race or the
/// practice, whichever GT7 (or the driver) says. On its side: the big race screen for a holder.
struct DriveView: View {
    @EnvironmentObject private var live: LiveConnection
    @Environment(\.verticalSizeClass) private var height
    @State private var settings = false
    @State private var problem: String?

    private var s: Snapshot { (live.snapshot ?? Snapshot()).shown(fresh: feed.fresh) }
    private var feed: Feed { Feed(live) }

    var body: some View {
        ZStack {
            Theme.bg.ignoresSafeArea()
            if height == .compact {
                VStack(spacing: 6) {
                    header
                    WideView(s: s, feed: feed, act: act)
                }
                .padding(.horizontal, 12)
                .padding(.bottom, 24) // the page dots
            } else {
                ScrollView {
                    VStack(spacing: 10) {
                        header
                        notices
                        if s.practice { PracticeView(s: s, act: act) } else { RaceView(s: s, act: act) }
                    }
                    .padding(12)
                    .padding(.bottom, 24)
                }
            }
        }
        .sheet(isPresented: $settings) { SettingsView() }
        .alert("Nepovedlo se", isPresented: Binding(get: { problem != nil }, set: { if !$0 { problem = nil } })) {
            Button("OK", role: .cancel) {}
        } message: {
            Text(problem ?? "")
        }
    }

    private var header: some View {
        HStack(spacing: 10) {
            Text("BOX\(Text("BOX").foregroundColor(Theme.red))BOX").font(Theme.brand).lineLimit(1).minimumScaleFactor(0.7)
            Spacer(minLength: 4)
            if let lap = lapText { Text(lap).font(Theme.label).foregroundStyle(Theme.text).lineLimit(1) }
            FeedBadge(feed: feed)
            modeMenu
            Button { settings = true } label: {
                Image(systemName: "gearshape.fill").foregroundStyle(Theme.dim).frame(width: 36, height: 44)
            }
            .accessibilityLabel("Nastavení")
        }
    }

    private var modeMenu: some View {
        let p = s.strategy?.practice
        let mode = DriveMode(p)
        return Menu {
            Picker("Režim", selection: Binding(get: { mode }, set: { m in act { try await $0.setMode(m) } })) {
                Text("Automaticky podle GT7").tag(DriveMode.auto)
                Text("Trénink").tag(DriveMode.practice)
                Text("Závod").tag(DriveMode.race)
            }
        } label: {
            HStack(spacing: 4) {
                Text(s.practice ? "TRÉNINK" : "ZÁVOD").font(Theme.label)
                if mode == .auto { Text("AUTO").font(.system(size: 9, weight: .bold)).foregroundStyle(Theme.dim) }
            }
            .padding(.horizontal, 10).frame(minHeight: 32)
            .background(Theme.panel2)
            .foregroundStyle(Theme.text)
            .clipShape(Capsule())
        }
        .disabled(live.api == nil || live.status != .connected)
    }

    private var lapText: String? {
        guard let lap = s.lap, lap > 0 else { return nil }
        if let total = s.totalLaps, total > 0 { return "KOLO \(min(lap, total))/\(total)" }
        return "KOLO \(lap)"
    }

    @ViewBuilder private var notices: some View {
        if live.outdated { Banner(text: "Server je novější než aplikace – aktualizuj ji.", color: Theme.warn) }
        if let advice = feed.advice { Banner(text: advice, color: Theme.panel2) }
    }

    /// Sends something to the server and says when it did not arrive.
    private func act(_ what: @escaping (BoxAPI) async throws -> Void) {
        guard live.status == .connected, let api = live.api else {
            problem = live.status == .demo ? "S ukázkovými daty nejde nic měnit." : "Server není připojený."
            return
        }
        Task {
            do { try await what(api) } catch { problem = error.localizedDescription }
        }
    }
}

/// Sends an action to the server (`DriveView.act`)
typealias Act = (@escaping (BoxAPI) async throws -> Void) -> Void
