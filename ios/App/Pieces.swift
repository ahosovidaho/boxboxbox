import BoxCore
import SwiftUI

struct Tile<Content: View>: View {
    let title: String
    @ViewBuilder var content: Content

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            Text(title.uppercased()).font(Theme.label).foregroundStyle(Theme.dim)
            content
        }
        .frame(maxWidth: .infinity, minHeight: 130, alignment: .topLeading)
        .padding(12)
        .background(Theme.panel)
        .clipShape(RoundedRectangle(cornerRadius: 14))
    }
}

struct Row: View {
    let label: String
    let value: String
    var big = false
    var color: Color = Theme.text

    init(_ label: String, _ value: String, big: Bool = false, color: Color = Theme.text) {
        self.label = label
        self.value = value
        self.big = big
        self.color = color
    }

    var body: some View {
        HStack(alignment: .firstTextBaseline) {
            Text(label).font(.footnote).foregroundStyle(Theme.dim)
            Spacer(minLength: 6)
            Text(value).font(big ? Theme.big : .system(.body, design: .rounded).weight(.semibold))
                .monospacedDigit().foregroundStyle(color).lineLimit(1).minimumScaleFactor(0.6)
        }
    }
}

struct Banner: View {
    let text: String
    let color: Color
    var big = false

    var body: some View {
        Text(text)
            .font(.system(size: big ? 26 : 19, weight: .heavy, design: .rounded))
            .italic(big)
            .multilineTextAlignment(.leading)
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(.horizontal, 14).padding(.vertical, big ? 16 : 12)
            .background(color)
            .foregroundStyle(color == Theme.warn ? Color.black : Color.white)
            .clipShape(RoundedRectangle(cornerRadius: 14))
            .animation(.easeOut(duration: 0.2), value: text)
    }
}

/// Engine speed against the shift light window of GT7 (green → red)
struct RevBar: View {
    let rpm: Double
    let from: Double
    let to: Double

    var body: some View {
        GeometryReader { g in
            let top = max(to, rpm, 1) * 1.02
            let x = min(1, rpm / top)
            ZStack(alignment: .leading) {
                Capsule().fill(Theme.panel2)
                Capsule().fill(rpm >= to && to > 0 ? Theme.red : rpm >= from && from > 0 ? Theme.warn : Theme.green)
                    .frame(width: g.size.width * x)
            }
        }
        .frame(height: 8)
        .animation(.linear(duration: 0.07), value: rpm)
    }
}

/// The state of the whole way from GT7, not only of the connection to the server
struct FeedBadge: View {
    let feed: Feed

    var body: some View {
        HStack(spacing: 5) {
            Circle().fill(color).frame(width: 9, height: 9)
            Text(feed.title).font(Theme.label).foregroundStyle(Theme.dim)
        }
        .accessibilityElement(children: .combine)
    }

    private var color: Color {
        switch feed {
        case .driving: return Theme.green
        case .idle: return Theme.green.opacity(0.5)
        case .demo: return Theme.purple
        case .connecting, .searching, .silent: return Theme.warn
        case .noServer: return Theme.red
        }
    }
}

/// Compounds to tap: the server's code big, the one from the Czech game under it
struct CompoundPicker: View {
    let choices: [String]
    let current: String?
    let pick: (String) -> Void
    @State private var wet = false

    private var isWet: Bool { wet || Tyre.wet.contains(current ?? "") }

    var body: some View {
        HStack(spacing: 8) {
            ForEach(isWet ? Tyre.wet : choices, id: \.self) { c in
                Button { pick(c) } label: {
                    VStack(spacing: 0) {
                        Text(c).font(.system(size: 24, weight: .heavy, design: .rounded))
                        Text(Tyre.inGame(c).map { "ve hře \($0)" } ?? Tyre.name(c)).font(.caption2)
                    }
                    .frame(maxWidth: .infinity, minHeight: 56)
                    .background(c == current ? Theme.warn : Theme.panel2)
                    .foregroundStyle(c == current ? Color.black : Theme.text)
                    .clipShape(RoundedRectangle(cornerRadius: 12))
                }
                .accessibilityLabel(Tyre.name(c))
            }
            Button { wet = !isWet } label: {
                Image(systemName: isWet ? "sun.max.fill" : "cloud.rain.fill")
                    .frame(width: 48, height: 56)
                    .background(Theme.panel2)
                    .foregroundStyle(Theme.dim)
                    .clipShape(RoundedRectangle(cornerRadius: 12))
            }
            .accessibilityLabel(isWet ? "Suché směsi" : "Směsi do deště")
        }
        .buttonStyle(.plain)
    }
}

struct Panel<Content: View>: View {
    @ViewBuilder var content: Content

    var body: some View {
        VStack(alignment: .leading, spacing: 6) { content }
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(12)
            .background(Theme.panel)
            .clipShape(RoundedRectangle(cornerRadius: 14))
    }
}

enum Theme {
    static let bg = Color(red: 0.03, green: 0.03, blue: 0.04)
    static let panel = Color(red: 0.08, green: 0.08, blue: 0.10)
    static let panel2 = Color(red: 0.14, green: 0.14, blue: 0.17)
    static let text = Color(white: 0.95)
    static let dim = Color(white: 0.55)
    static let red = Color(red: 0.88, green: 0.02, blue: 0.0)
    static let warn = Color(red: 0.95, green: 0.76, blue: 0.19)
    static let green = Color(red: 0.18, green: 0.83, blue: 0.42)
    static let purple = Color(red: 0.70, green: 0.36, blue: 1.0)
    static let brand = Font.system(size: 22, weight: .black, design: .default).italic()
    static let label = Font.system(size: 12, weight: .bold, design: .default).width(.condensed)
    static let big = Font.system(size: 30, weight: .heavy, design: .rounded)

    static func color(_ level: String) -> Color {
        switch level {
        case "box": return red
        case "warn": return warn
        default: return panel2
        }
    }

    static func delta(_ ms: Int?) -> Color {
        guard let ms else { return text }
        return ms <= 0 ? green : red
    }

    /// GT7 colours: soft red, medium yellow, hard white, intermediate green, wet blue
    static func compound(_ c: String?) -> Color {
        if c == "IM" { return green }
        if c == "W" { return Color(red: 0.29, green: 0.64, blue: 1.0) }
        switch c?.last {
        case "S": return Color(red: 1.0, green: 0.27, blue: 0.24)
        case "M": return warn
        case "H": return text
        default: return text
        }
    }
}
