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

  var body: some View {
    NavigationStack {
      List {
        if model.busy || !model.status.isEmpty {
          Section {
            if let code = model.code {
              Text(code).font(.largeTitle.monospacedDigit().bold()).tracking(5)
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
            if model.busy { Button("Cancel", role: .cancel) { model.cancel() } }
          }
        }
        if model.peer == nil {
          Section {
            Label("Pair your PC", systemImage: "desktopcomputer").font(.title2.bold())
            Text(
              "Join the same private network. Open Transfers in Nearside on Windows and scan the code here."
            )
            Button {
              scanCode()
            } label: {
              Label("Scan pairing code", systemImage: "qrcode.viewfinder")
            }
          }.disabled(model.busy)
        } else {
          Section {
            Button {
              model.receive()
            } label: {
              Label("Receive from PC", systemImage: "arrow.down.circle.fill")
            }
          } footer: {
            Text(
              "Clipboard items replace the current clipboard. For a file, choose where to save it.")
          }
          .disabled(model.busy)
          Section {
            HStack {
              Text("Send clipboard")
              Spacer()
              PasteButton(supportedContentTypes: [.image, .plainText]) { providers in
                if let first = providers.first { model.paste(first) }
              }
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
          } header: {
            Text("Send to PC")
          } footer: {
            Text("Keep Nearside open on both devices. Send one item at a time.")
          }
          .disabled(model.busy)
          Section("Paired PC") {
            HStack {
              Text("Address")
              TextField("Private IPv4", text: $model.address).keyboardType(.decimalPad)
                .multilineTextAlignment(.trailing)
            }
            Button("Forget PC", role: .destructive) { forgetting = true }
          }.disabled(model.busy)
        }
      }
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
      .sheet(item: $model.export) { file in ExportSheet(file: file).onDisappear { file.remove() } }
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
