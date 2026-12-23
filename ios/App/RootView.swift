import BoxCore
import SwiftUI

/// Pages swiped sideways, with dots at the bottom: the native driving screen first (race or
/// practice), then the full web dashboard of the server (strategy, coach, recap…).
struct RootView: View {
    @SceneStorage("page") private var page = 0

    var body: some View {
        TabView(selection: $page) {
            DriveView().tag(0)
            DashboardPage(visible: page == 1).tag(1)
        }
        .tabViewStyle(.page(indexDisplayMode: .always))
        .indexViewStyle(.page(backgroundDisplayMode: .interactive))
        .background(Theme.bg.ignoresSafeArea())
        .ignoresSafeArea(edges: .bottom)
    }
}
