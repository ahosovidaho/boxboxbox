import BoxCore
import SwiftUI

/// Practice: which tyres the laps are written to, the last laps, and what is known per compound.
struct PracticeView: View {
    let s: Snapshot
    let act: Act
    @EnvironmentObject private var live: LiveConnection
    @State private var info: PracticeInfo?

    private var p: PracticeState? { s.strategy?.practice }

    var body: some View {
        if let hint = p?.raceHint { Banner(text: hint, color: Theme.warn) }
        if p?.question != nil { Banner(text: "Nový okruh – na druhé stránce potvrď, který to je.", color: Theme.warn) }
        if let w = p?.layoutWarning { Banner(text: w, color: Theme.warn) }
        tyres
        LazyVGrid(columns: [GridItem(.adaptive(minimum: 165), spacing: 10)], spacing: 10) {
            DriveTile(s: s)
            TimesTile(s: s)
        }
        figures
        lastLaps
            .task(id: Key(laps: p?.laps, track: p?.track, car: s.carName, connected: live.status == .connected)) {
                guard live.status == .connected, let api = live.api else { return }
                if let new = try? await api.practice() { info = new }
            }
    }

    /// The figures are read again when one of these changes
    private struct Key: Equatable {
        var laps: Int?
        var track: String?
        var car: String?
        var connected: Bool
    }

    private var tyres: some View {
        Panel {
            HStack {
                Text(p?.track.flatMap { $0.isEmpty ? nil : $0 } ?? "Trať poznám po prvním kole").font(.headline)
                Spacer()
                if let k = p?.kind, k != "trénink", !k.isEmpty { Text(k.uppercased()).font(Theme.label).foregroundStyle(Theme.dim) }
            }
            if let n = p?.missedLaps, n > 0 {
                Text("\(Fmt.laps(n)) bez zápisu – vyber gumy, které máš na autě.").font(.callout.weight(.semibold)).foregroundStyle(Theme.warn)
            }
            CompoundPicker(choices: Tyre.choices(s.strategy), current: p?.compound) { c in
                act { try await $0.action(["action": "practice_compound", "compound": c]) }
            }
            HStack {
                Text("Na sadě: \(Fmt.laps(p?.setAge ?? 0))").font(.callout).foregroundStyle(Theme.dim)
                Spacer()
                Button("Nová sada") { act { try await $0.action(["action": "practice_new_set"]) } }
                    .buttonStyle(.bordered).tint(Theme.text)
            }
            Toggle("Počítat kola", isOn: Binding(
                get: { p?.counting != false },
                set: { on in act { try await $0.action(["action": "practice_counting", "value": on ? "1" : "0"]) } }))
                .font(.callout)
        }
    }

    @ViewBuilder private var figures: some View {
        let known = (info?.summary?.compounds ?? []).filter { ($0.laps ?? 0) > 0 }
        if !known.isEmpty {
            Panel {
                Text("SMĚSI").font(Theme.label).foregroundStyle(Theme.dim)
                ForEach(known, id: \.compound) { c in
                    HStack(alignment: .firstTextBaseline) {
                        Text(c.compound).font(.system(.title3, design: .rounded).weight(.heavy)).foregroundStyle(Theme.compound(c.compound))
                            .frame(width: 44, alignment: .leading)
                        VStack(alignment: .leading) {
                            Text("typicky \(Fmt.lap(c.typicalMs))").monospacedDigit()
                            Text("nejlepší \(Fmt.lap(c.bestMs)) · \(Fmt.laps(c.laps ?? 0))").font(.footnote).foregroundStyle(Theme.dim)
                        }
                        Spacer()
                        if let d = c.deg { Text("+\(Fmt.num(d, 2)) s za kolo stáří").font(.footnote).foregroundStyle(Theme.dim) }
                    }
                }
                if let f = info?.summary?.fuelPerLap { Row("Spotřeba na kolo", Fmt.num(f, 2) + " l") }
            }
        }
    }

    private var lastLaps: some View {
        Panel {
            Text("POSLEDNÍ KOLA").font(Theme.label).foregroundStyle(Theme.dim)
            let laps = Array((info?.laps ?? []).prefix(6))
            if laps.isEmpty {
                Text("Zatím nic. Kolo se zapíše po projetí cílem.").font(.callout).foregroundStyle(Theme.dim)
            }
            ForEach(laps, id: \.index) { e in
                let on = e.lap.clean == true && e.lap.counted == true
                HStack {
                    Text(e.lap.compound ?? "–").foregroundStyle(Theme.compound(e.lap.compound)).frame(width: 36, alignment: .leading)
                    Text(Fmt.lap(e.lap.ms)).monospacedDigit().fontWeight(.semibold)
                    Spacer()
                    Text(on ? (e.lap.fuel ?? 0 > 0 ? Fmt.num(e.lap.fuel, 2) + " l" : "") : "nepočítá se").font(.footnote).foregroundStyle(Theme.dim)
                }
                .opacity(on ? 1 : 0.55)
            }
        }
    }
}
