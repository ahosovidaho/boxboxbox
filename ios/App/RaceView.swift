import BoxCore
import SwiftUI

/// The race on one screen: the engineer's call on top, questions after a stop, then gear and
/// speed, fuel, next stop, tyres and lap times.
struct RaceView: View {
    let s: Snapshot
    let act: Act

    private var plan: Plan? { s.strategy }

    var body: some View {
        if let c = plan?.mainCall { Banner(text: c.text, color: Theme.color(c.level), big: c.level == "box") }
        StopQuestions(plan: plan, act: act)
        LazyVGrid(columns: [GridItem(.adaptive(minimum: 165), spacing: 10)], spacing: 10) {
            DriveTile(s: s)
            fuelTile
            boxTile
            tyreTile
            TimesTile(s: s)
        }
        planLine
        otherCalls
    }

    private var fuelTile: some View {
        Tile(title: "Palivo") {
            Row("V nádrži", Fmt.num(s.fuel) + " l", big: true)
            Row("Na kolo", Fmt.num(plan?.fuelPerLap ?? s.fuelPerLap, 2) + " l")
            Row("Do cíle", plan?.margin ?? "–", color: (plan?.fuelMarginLaps ?? 0) < 0 ? Theme.warn : Theme.text)
        }
    }

    private var boxTile: some View {
        Tile(title: "Zastávka") {
            if let add = plan?.stopAdd {
                Row("Dotankuj", "+" + Fmt.num(add) + " l", big: true, color: Theme.red)
                Row("Na", Fmt.laps(plan?.stopAddLaps ?? 0))
            } else if let t = plan?.targetLap {
                Row("Box v kole", "\(t)", big: true)
                Row("Dotankovat", plan?.nextStopFuel.map { "+" + Fmt.num($0) + " l" } ?? "–")
                Row("Nasadit", plan?.options?.best?.stops.first?.compound ?? "–")
            } else {
                Row("Plán", (plan?.stopsNeeded ?? 0) == 0 && plan?.fuelMarginLaps != nil ? "do cíle" : "–", big: true)
                if plan?.pitRequired == true { Row("Povinná", plan?.pitDone == true ? "✓" : "ještě ne") }
            }
        }
    }

    private var tyreTile: some View {
        Tile(title: "Gumy") {
            Row("Směs", plan?.compound ?? "–", big: true, color: Theme.compound(plan?.compound))
            Row("Kol na sadě", Fmt.num(plan?.stintLaps, 0))
            if let w = plan?.wearNow {
                Row("Opotřebení", "≈ " + Fmt.num(w, 0) + " %", color: w >= (plan?.wearLimit ?? 70) ? Theme.warn : Theme.text)
            }
            if let m = plan?.mandatory { Row("Povinně \(m)", plan?.mandatoryDone == true ? "✓" : "ještě ne") }
        }
    }

    // MARK: Plan and the rest of the calls

    @ViewBuilder private var planLine: some View {
        if let best = plan?.options?.best {
            Panel {
                Text(plan?.following == "custom" ? "VLASTNÍ PLÁN" : "PLÁN").font(Theme.label).foregroundStyle(Theme.dim)
                Text(best.stints.map { "\($0.compound) \($0.laps)" }.joined(separator: " → "))
                    .font(.system(.title3, design: .rounded).weight(.bold))
                if !best.stops.isEmpty {
                    Text(best.stops.map { "box \($0.lap)" + ($0.fuel > 0.05 ? " +\(Fmt.num($0.fuel, 0)) l" : "") }.joined(separator: " · "))
                        .font(.footnote).foregroundStyle(Theme.dim)
                }
                if let note = plan?.customNote { Text(note).font(.footnote).foregroundStyle(Theme.warn) }
            }
        }
    }

    @ViewBuilder private var otherCalls: some View {
        let main = plan?.mainCall
        let rest = (plan?.calls ?? []).filter { $0 != main }
        if !rest.isEmpty {
            Panel {
                ForEach(rest, id: \.self) { c in
                    HStack(alignment: .top, spacing: 8) {
                        Circle().fill(Theme.color(c.level)).frame(width: 8, height: 8).padding(.top, 6)
                        Text(c.text).font(.callout)
                    }
                }
            }
        }
    }
}

/// After a stop: what is on the car now. The plan guesses, only the driver knows.
struct StopQuestions: View {
    let plan: Plan?
    let act: Act

    var body: some View {
        if plan?.stopAdd == nil, plan?.tyreQuestion == true {
            question("ZASTÁVKA?", "Ťukni na novou směs, nebo řekni, že se gumy neměnily.") {
                picker { c in act { try await $0.action(["action": "new_tyres", "compound": c]) } }
                HStack(spacing: 8) {
                    answer("Stejné gumy", "same_tyres")
                    answer("Nebyla to zastávka", "no_stop")
                }
            }
        } else if plan?.stopAdd == nil, plan?.compoundAsk == true {
            question("NASAZENO?", "Odhad podle plánu – ťukni na směs, kterou máš na autě.") {
                picker { c in act { try await $0.setCompound(c) } }
            }
        }
    }

    private func picker(_ pick: @escaping (String) -> Void) -> some View {
        CompoundPicker(choices: Tyre.choices(plan), current: plan?.compound, pick: pick)
    }

    private func answer(_ title: String, _ action: String) -> some View {
        Button { act { try await $0.action(["action": action]) } } label: {
            Text(title).font(.callout.weight(.semibold)).frame(maxWidth: .infinity, minHeight: 44)
                .background(Theme.panel2).clipShape(RoundedRectangle(cornerRadius: 12))
        }
        .buttonStyle(.plain)
    }

    private func question<C: View>(_ title: String, _ hint: String, @ViewBuilder _ content: () -> C) -> some View {
        VStack(alignment: .leading, spacing: 8) {
            Text(title).font(Theme.label).foregroundStyle(Theme.warn)
            content()
            Text(hint).font(.footnote).foregroundStyle(Theme.dim)
        }
        .padding(12)
        .background(Theme.warn.opacity(0.10))
        .overlay(RoundedRectangle(cornerRadius: 14).stroke(Theme.warn, lineWidth: 1.5))
        .clipShape(RoundedRectangle(cornerRadius: 14))
    }
}

struct DriveTile: View {
    let s: Snapshot

    var body: some View {
        Tile(title: position.map { "Jízda · \($0)" } ?? "Jízda") {
            HStack(alignment: .firstTextBaseline) {
                Text(s.gearText).font(.system(size: 64, weight: .black, design: .rounded)).monospacedDigit()
                Spacer()
                VStack(alignment: .trailing) {
                    Text(Fmt.num(s.speedKmh, 0)).font(Theme.big).monospacedDigit()
                    Text("km/h").font(Theme.label).foregroundStyle(Theme.dim)
                }
            }
            RevBar(rpm: s.rpm ?? 0, from: Double(s.rpmAlertMin ?? 0), to: Double(s.rpmAlertMax ?? 0))
        }
    }

    /// GT7 sends the grid position only until the start: shown before it, not as the present one
    private var position: String? {
        guard let p = s.position, p > 0, let n = s.cars, n > 0, (s.lap ?? 0) == 0 else { return nil }
        return "start \(p)/\(n)"
    }
}

struct TimesTile: View {
    let s: Snapshot

    var body: some View {
        Tile(title: "Časy") {
            Row("Poslední", Fmt.lap(s.lastLapMs), big: true)
            Row("Nejlepší", Fmt.lap(s.bestLapMs), color: Theme.purple)
            Row("Delta", Fmt.delta(s.liveDeltaMs), color: Theme.delta(s.liveDeltaMs))
        }
    }
}

#Preview("Závod Spa (ukázka)") {
    DemoPreview()
}

private struct DemoPreview: View {
    @StateObject private var live = LiveConnection()

    var body: some View {
        DriveView().environmentObject(live).environmentObject(Announcer()).environmentObject(LocalServer())
            .preferredColorScheme(.dark)
            .onAppear { live.startDemo() }
    }
}
