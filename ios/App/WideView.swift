import BoxCore
import SwiftUI

/// The phone on its side in a holder: few things, readable from the seat. In a race the call,
/// fuel to the finish, the stop and the delta; in practice the lap times.
struct WideView: View {
    let s: Snapshot
    let feed: Feed
    let act: Act

    private var plan: Plan? { s.strategy }

    var body: some View {
        VStack(spacing: 8) {
            top
            HStack(spacing: 8) {
                VStack(spacing: 0) {
                    Text(s.gearText).font(.system(size: 110, weight: .black, design: .rounded)).minimumScaleFactor(0.5).lineLimit(1)
                    RevBar(rpm: s.rpm ?? 0, from: Double(s.rpmAlertMin ?? 0), to: Double(s.rpmAlertMax ?? 0))
                }
                .padding(8).frame(maxWidth: 150, maxHeight: .infinity)
                .background(Theme.panel).clipShape(RoundedRectangle(cornerRadius: 14))
                cell("DELTA", Fmt.delta(s.liveDeltaMs), under: "poslední " + Fmt.lap(s.lastLapMs), color: Theme.delta(s.liveDeltaMs))
                if s.practice {
                    cell("NEJLEPŠÍ", Fmt.lap(s.bestLapMs), under: plan?.practice?.track ?? "", color: Theme.purple)
                    cell("SADA", plan?.practice?.compound ?? "–", under: Fmt.laps(plan?.practice?.setAge ?? 0), color: Theme.compound(plan?.practice?.compound))
                } else {
                    cell("PALIVO DO CÍLE", plan?.margin ?? "–", under: "na kolo " + Fmt.num(plan?.fuelPerLap, 2) + " l",
                         color: (plan?.fuelMarginLaps ?? 0) < 0 ? Theme.warn : Theme.text)
                    box
                }
            }
        }
    }

    /// One line on top: a problem with the data, a question after the stop, or the call
    @ViewBuilder private var top: some View {
        if !feed.fresh, let advice = feed.advice {
            Banner(text: advice, color: Theme.panel2)
        } else if !s.practice, plan?.stopAdd == nil, plan?.compoundAsk == true {
            HStack(spacing: 8) {
                Text("NASAZENO?").font(Theme.label).foregroundStyle(Theme.warn)
                CompoundPicker(choices: Tyre.choices(plan), current: plan?.compound) { c in act { try await $0.setCompound(c) } }
            }
        } else if !s.practice, plan?.stopAdd == nil, plan?.tyreQuestion == true {
            HStack(spacing: 8) {
                Text("NOVÉ GUMY?").font(Theme.label).foregroundStyle(Theme.warn)
                CompoundPicker(choices: Tyre.choices(plan), current: nil) { c in
                    act { try await $0.action(["action": "new_tyres", "compound": c]) }
                }
                Button("Stejné") { act { try await $0.action(["action": "same_tyres"]) } }.buttonStyle(.bordered).tint(Theme.text)
            }
        } else if !s.practice, let c = plan?.mainCall {
            Banner(text: c.text, color: Theme.color(c.level), big: c.level == "box")
        }
    }

    @ViewBuilder private var box: some View {
        if let add = plan?.stopAdd {
            cell("DOTANKUJ", "+" + Fmt.num(add), under: "na " + Fmt.laps(plan?.stopAddLaps ?? 0), color: Theme.red)
        } else if let t = plan?.targetLap {
            cell("BOX V KOLE", "\(t)", under: plan?.nextStopFuel.map { "+" + Fmt.num($0) + " l" } ?? "", color: (plan?.lapsToBox ?? 9) <= 0 ? Theme.red : Theme.text)
        } else {
            cell("GUMY", plan?.compound ?? "–", under: Fmt.num(plan?.stintLaps, 0) + " kol", color: Theme.compound(plan?.compound))
        }
    }

    private func cell(_ title: String, _ value: String, under: String, color: Color) -> some View {
        VStack(spacing: 4) {
            Text(title).font(Theme.label).foregroundStyle(Theme.dim)
            Spacer(minLength: 0)
            Text(value).font(.system(size: 54, weight: .heavy, design: .rounded)).monospacedDigit()
                .foregroundStyle(color).lineLimit(1).minimumScaleFactor(0.4)
            Spacer(minLength: 0)
            Text(under).font(.callout).foregroundStyle(Theme.dim).lineLimit(1).minimumScaleFactor(0.6)
        }
        .padding(10).frame(maxWidth: .infinity, maxHeight: .infinity)
        .background(Theme.panel).clipShape(RoundedRectangle(cornerRadius: 14))
        .accessibilityElement(children: .combine)
    }
}
