import AVFoundation
import PhotosUI
import SwiftUI
import VisionKit

@main
struct Companion: App {
  init() { try? FileManager.default.removeItem(at: SharedFile.root) }
  var body: some Scene {
    WindowGroup { TransfersView().tint(Color(red: 0.02, green: 0.56, blue: 0.51)) }
  }
}

struct TransfersView: View {
  @StateObject private var model = Transfers()
  @State private var scan = false
  @State private var picking = false
  @State private var forgetting = false
  @State private var photo: PhotosPickerItem?
  @State private var choosingPhoto = false
  @Environment(\.openURL) private var openURL

  private func scanCode() {
    model.recovery = nil
    Task {
      guard DataScannerViewController.isSupported else {
        model.status = "This device doesn’t support camera scanning."
        return
      }
      guard await AVCaptureDevice.requestAccess(for: .video) else {
        model.status = "Allow Camera in Settings to scan your PC’s pairing code."
        model.recovery = .settings
        return
      }
      guard DataScannerViewController.isAvailable else {
        model.status = "The camera is unavailable. Check camera restrictions and try again."
        model.recovery = .scan
        return
      }
      scan = true
    }
  }

  @ViewBuilder private var recovery: some View {
    switch model.recovery {
    case .settings:
      Button("Open Settings") {
        if let url = URL(string: UIApplication.openSettingsURLString) { openURL(url) }
      }
    case .scan: Button("Scan again") { scanCode() }
    case .receive: Button("Try receiving again") { model.receive() }
    case .file: Button("Choose file again") { picking = true }
    case .photo: Button("Choose photo or video again") { choosingPhoto = true }
    case .paste: Text("Use Paste again to send your current clipboard.")
    case nil: EmptyView()
    }
  }

  @Environment(\.scenePhase) private var phase

  @Environment(\.horizontalSizeClass) private var widthClass
  @Environment(\.dynamicTypeSize) private var typeSize

  private func layout(width: CGFloat) -> AnyLayout {
    if TransferLayout.sideBySide(
      width: width, regular: widthClass == .regular,
      accessibility: typeSize.isAccessibilitySize)
    {
      return AnyLayout(HStackLayout(alignment: .top, spacing: 16))
    }
    return AnyLayout(VStackLayout(spacing: 16))
  }

  private func card<Content: View>(
    _ title: String, _ symbol: String,
    @ViewBuilder content: () -> Content
  ) -> some View {
    VStack(alignment: .leading, spacing: 14) {
      Label(title, systemImage: symbol).font(.headline).accessibilityAddTraits(.isHeader)
      content()
    }
    .frame(maxWidth: .infinity, alignment: .leading)
    .padding(18)
    .background(Color(uiColor: .secondarySystemGroupedBackground), in: .rect(cornerRadius: 20))
  }

  private var activity: some View {
    VStack(alignment: .leading, spacing: 12) {
      if let code = model.code {
        Text(code).font(.largeTitle.monospacedDigit().bold()).tracking(4)
          .lineLimit(1).minimumScaleFactor(0.45)
          .accessibilityLabel(code.map(String.init).joined(separator: " "))
      }
      HStack {
        if model.busy && model.progress == nil { ProgressView() }
        Text(model.status)
      }
      if let percent = model.progress {
        ProgressView(value: Double(percent), total: 100) {
          Text("\(percent)%").monospacedDigit()
        }
      }
      recovery
      if model.busy { Button("Cancel", role: .cancel) { model.cancel() }.buttonStyle(.bordered) }
    }
    .frame(maxWidth: .infinity, alignment: .leading)
    .padding().background(.tint.opacity(0.10), in: .rect(cornerRadius: 20))
  }

  @ViewBuilder private var pairing: some View {
    card("On Windows", "desktopcomputer") {
      Text("Join the same private network on both devices.")
      Text("Open Transfers in Nearside and choose Start transfers.")
    }
    card("Connect this device", "qrcode.viewfinder") {
      Text("Scan the QR code, then check that both devices show the same six digits.")
      Button("Scan pairing code", action: scanCode).buttonStyle(.borderedProminent)
    }
  }

  @ViewBuilder private var actions: some View {
    card("From Windows", "arrow.down.circle.fill") {
      Text("Send an item from Transfers on your PC, then receive it here.")
      Button("Receive from PC") { model.receive() }.buttonStyle(.borderedProminent)
      Text("Text and images replace your clipboard. Choose where to save files.")
        .font(.footnote).foregroundStyle(.secondary)
    }
    card("To Windows", "arrow.up.circle.fill") {
      Text("Choose one item, then approve it on your PC.")
      PasteButton(supportedContentTypes: [.image, .plainText]) { providers in
        if let first = providers.first { model.paste(first) }
      }
      Button {
        picking = true
      } label: {
        Label("Choose a file", systemImage: "folder")
      }
      Button {
        choosingPhoto = true
      } label: {
        Label("Photo or video", systemImage: "photo.on.rectangle")
      }
    }.buttonStyle(.bordered)
  }

  private var settings: some View {
    card("Paired PC", "desktopcomputer") {
      TextField("Private IPv4", text: $model.address).keyboardType(.decimalPad)
        .textFieldStyle(.roundedBorder).accessibilityLabel("PC address")
      Button("Forget PC", role: .destructive) { forgetting = true }.buttonStyle(.bordered)
    }
  }

  private func transferCards(width: CGFloat) -> some View {
    let columns = layout(width: width)
    return VStack(spacing: 16) {
      if model.busy || !model.status.isEmpty { activity.id("activity") }
      columns {
        if model.peer == nil { pairing } else { actions }
      }.disabled(model.busy)
      if model.peer != nil { settings.disabled(model.busy) }
    }
    .frame(maxWidth: 900)
    .padding(16)
    .frame(maxWidth: .infinity)
  }

  private var content: some View {
    GeometryReader { proxy in
      ScrollViewReader { reader in
        ScrollView { transferCards(width: proxy.size.width) }
          .onChange(of: model.status) { _, _ in reader.scrollTo("activity", anchor: .top) }
      }
    }
  }

  var body: some View {
    NavigationStack {
      content
        .background(Color(uiColor: .systemGroupedBackground))
        .navigationBarTitleDisplayMode(.inline)
        .navigationTitle("Nearside")
        .scrollDismissesKeyboard(.immediately)
        .confirmationDialog("Remove this pairing?", isPresented: $forgetting) {
          Button("Forget PC", role: .destructive) { model.forget() }
        }
        .sheet(isPresented: $scan) {
          NavigationStack {
            Scanner { raw in
              scan = false
              if let raw { model.pair(raw) } else { model.status = "Unable to start the camera." }
            }.toolbar { Button("Cancel") { scan = false } }
          }
        }
        .sheet(item: $model.export) { file in ExportSheet(file: file).onDisappear { file.remove() }
        }
        .fileImporter(isPresented: $picking, allowedContentTypes: [.item]) { result in
          switch result {
          case .success(let url): model.sendFile(url)
          case .failure:
            model.recovery = .file
            model.status = "Unable to open the selected file."
          }
        }
        .photosPicker(
          isPresented: $choosingPhoto, selection: $photo,
          matching: .any(of: [.images, .videos]), preferredItemEncoding: .current
        )
        .onChange(of: photo) { _, value in
          if let value {
            photo = nil
            model.sendPhoto(value)
          }
        }
        .onChange(of: phase) { _, value in
          if value == .background { model.cancel() }
        }
    }
  }
}

struct Scanner: UIViewControllerRepresentable {
  let finish: (String?) -> Void
  func makeCoordinator() -> Coordinator { Coordinator(finish) }
  func makeUIViewController(context: Context) -> DataScannerViewController {
    let scanner = DataScannerViewController(recognizedDataTypes: [.barcode(symbologies: [.qr])])
    scanner.delegate = context.coordinator
    DispatchQueue.main.async {
      do { try scanner.startScanning() } catch { finish(nil) }
    }
    return scanner
  }
  func updateUIViewController(_ controller: DataScannerViewController, context: Context) {}
  static func dismantleUIViewController(
    _ controller: DataScannerViewController, coordinator: Coordinator
  ) {
    controller.stopScanning()
  }

  @MainActor final class Coordinator: NSObject, DataScannerViewControllerDelegate {
    var finish: ((String?) -> Void)?
    init(_ finish: @escaping (String?) -> Void) { self.finish = finish }
    func dataScanner(
      _ dataScanner: DataScannerViewController, didAdd addedItems: [RecognizedItem],
      allItems: [RecognizedItem]
    ) {
      for case .barcode(let barcode) in addedItems {
        if let code = barcode.payloadStringValue, code.hasPrefix("nearside:") {
          dataScanner.stopScanning()
          finish?(code)
          finish = nil
          return
        }
      }
    }
  }
}
