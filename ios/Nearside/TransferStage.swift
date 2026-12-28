import SwiftUI

// Only the two regions move when the window changes. Pickers and transfer tasks
// stay on the parent scene, so opening the device doesn't restart an operation.
struct TransferStage<Receive: View, Send: View>: View {
  @Environment(\.dynamicTypeSize) private var typeSize
  @Environment(\.colorScheme) private var scheme
  @ViewBuilder let receive: (Bool) -> Receive
  @ViewBuilder let send: () -> Send

  private func division(_ proxy: GeometryProxy) -> CGRect? {
    #if compiler(>=6.4) && !PRE_DUO_SDK
      if #available(iOS 27.1, *) {
        return proxy.reservedRegions(kind: .division).first?.frame
      }
    #endif
    return nil
  }

  private func pane<Content: View>(_ rect: CGRect, @ViewBuilder content: () -> Content)
    -> some View
  {
    ScrollView {
      content()
        .frame(maxWidth: 410)
        .padding(16)
        .frame(maxWidth: .infinity, minHeight: rect.height)
    }
    .scrollBounceBehavior(.basedOnSize)
    .frame(width: rect.width, height: rect.height)
    .position(x: rect.midX, y: rect.midY)
  }

  var body: some View {
    GeometryReader { proxy in
      let plan = TransferLayout.resolve(
        size: proxy.size, fold: division(proxy), accessibility: typeSize.isAccessibilitySize)
      switch plan {
      case .stack:
        ScrollView {
          VStack(spacing: 28) {
            receive(proxy.size.height < 550)
            send()
          }
          .frame(maxWidth: 440)
          .padding(18)
          .frame(maxWidth: .infinity, minHeight: proxy.size.height)
        }
        .scrollBounceBehavior(.basedOnSize)
      case .panes(let first, let second):
        pane(first) { receive(first.height < 360) }
        pane(second) { send() }
      }
    }
    .background {
      ZStack {
        Color(uiColor: .systemGroupedBackground)
        RadialGradient(
          colors: [Color.purple.opacity(scheme == .dark ? 0.19 : 0.09), .clear],
          center: .topLeading, startRadius: 0, endRadius: 610)
      }.ignoresSafeArea()
    }
  }
}

struct TransferOrbit: View {
  let symbol: String
  let compact: Bool

  var body: some View {
    ZStack {
      Ellipse().stroke(.tint.opacity(0.13)).frame(width: 186, height: 74).rotationEffect(
        .degrees(-18))
      Ellipse().stroke(.tint.opacity(0.26)).frame(width: 154, height: 60).rotationEffect(
        .degrees(-18))
      Circle().fill(
        LinearGradient(
          colors: [Color(red: 1, green: 0.88, blue: 0.73), .pink.opacity(0.78)],
          startPoint: .topLeading, endPoint: .bottomTrailing)
      )
      .frame(width: 17, height: 17).offset(x: -72, y: 25)
      Circle().fill(LinearGradient(colors: [.white, .purple], startPoint: .top, endPoint: .bottom))
        .frame(width: 12, height: 12).offset(x: 87, y: -30)
      Circle().fill(.background).frame(width: 86, height: 86)
        .shadow(color: .purple.opacity(0.22), radius: 21)
      Circle().fill(.tint.opacity(0.12)).frame(width: 86, height: 86)
      Image(systemName: symbol).font(.system(size: 34, weight: .medium)).foregroundStyle(.tint)
    }
    .scaleEffect(compact ? 0.65 : 1)
    .frame(maxWidth: .infinity)
    .frame(height: compact ? 76 : 114)
    .accessibilityHidden(true)
  }
}
