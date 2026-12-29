import AVFoundation
import PhotosUI
import SwiftUI
import VisionKit

@main
struct Companion: App {
  init() { try? FileManager.default.removeItem(at: SharedFile.root) }
  var body: some Scene {
    WindowGroup { TransfersView() }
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
    case .scan, .receive, nil: EmptyView()
    case .file: Button("Choose file again") { picking = true }
    case .photo: Button("Choose photo or video again") { choosingPhoto = true }
    case .paste: Text("Use Paste again to send your current clipboard.")
    }
  }

  @Environment(\.scenePhase) private var phase
  @State private var settings = false
  @State private var editedAddress = ""

  private var foregroundPC: Peer? { phase == .active ? model.target : nil }

  private var pairedPC: some View {
    NavigationStack {
      Form {
        Section {
          TextField("PC address", text: $editedAddress).keyboardType(.decimalPad)
            .accessibilityLabel("PC address")
        } header: {
          Text("Windows address")
        } footer: {
          Text("Use the address shown in Transfers. Shortcuts also use this address.")
        }
        Section("Shared clipboard") {
          Text("Enable Shared clipboard in Transfers on Windows.")
          Text(
            "In Shortcuts, use Get Windows Text → Copy to Clipboard or Get Clipboard → Send Text to Windows. Image actions are also available."
          )
          Text("Assign your shortcuts in Settings → Accessibility → Touch → Back Tap.")
        }
        Section {
          Button("Forget PC", role: .destructive) { forgetting = true }
            .confirmationDialog("Remove this pairing?", isPresented: $forgetting) {
              Button("Forget PC", role: .destructive) {
                settings = false
                model.forget()
              }
            }
        }
      }
      .navigationTitle("Paired PC").navigationBarTitleDisplayMode(.inline)
      .toolbar {
        ToolbarItem(placement: .cancellationAction) { Button("Cancel") { settings = false } }
        ToolbarItem(placement: .confirmationAction) {
          Button("Done") {
            do {
              if editedAddress != model.address {
                model.peer = try Pairing.updateAddress(editedAddress)
                model.address = editedAddress
              }
              model.status = ""
              model.recovery = nil
            } catch {
              model.status = error.localizedDescription
            }
            settings = false
          }.disabled(!Invitation.isPrivate(editedAddress))
        }
      }
    }.presentationDetents([.medium, .large])
  }

  private func action(_ title: String, _ symbol: String, perform: @escaping () -> Void)
    -> some View
  {
    Button(action: perform) {
      Label(title, systemImage: symbol)
        .font(.headline).frame(maxWidth: .infinity, minHeight: 36)
    }
    .buttonStyle(.borderedProminent)
    .tint(Color(red: 0.39, green: 0.21, blue: 0.77))
    .foregroundStyle(.white)
    .buttonBorderShape(.roundedRectangle(radius: 16))
  }

  private func heading(_ title: String) -> some View {
    Text(title).font(.title2.bold()).accessibilityAddTraits(.isHeader)
  }

  @ViewBuilder private var activity: some View {
    if let code = model.code {
      Text(code).font(.largeTitle.monospacedDigit().bold()).tracking(4)
        .lineLimit(1).minimumScaleFactor(0.45)
        .accessibilityLabel(code.map(String.init).joined(separator: " "))
    } else if let percent = model.progress {
      ProgressView(value: Double(percent), total: 100) {
        Text("\(percent)%").font(.title2.bold().monospacedDigit())
      }
    } else {
      ProgressView()
    }
    Text(model.status).font(.headline)
    Button("Cancel", role: .cancel) { model.cancel() }.buttonStyle(.bordered)
  }

  @ViewBuilder private var notice: some View {
    if !model.status.isEmpty {
      Text(model.status).font(.callout.weight(.medium))
      recovery
    }
  }

  private func incoming(_ preview: PendingItem) -> some View {
    let item = preview.item
    let size = ByteCountFormatter.string(fromByteCount: Int64(item.size), countStyle: .file)
    return VStack(spacing: 12) {
      Text("From Windows · \(size)").font(.subheadline).foregroundStyle(.secondary)
      heading(item.name ?? (item.kind == .text ? "Clipboard text" : "Clipboard image"))
      if item.kind == .file {
        action("Save or share", "square.and.arrow.up") { model.receive(preview) }
      } else {
        action("Copy to clipboard", "doc.on.doc") { model.receive(preview) }
      }
    }
  }

  @ViewBuilder private func receive(compact: Bool) -> some View {
    VStack(spacing: 12) {
      if model.busy {
        activity
      } else if model.peer == nil {
        TransferOrbit(symbol: "desktopcomputer", compact: compact)
        heading("Pair with Windows")
        Text(
          "On the same network, open Nearside on your PC and choose Transfers → Start transfers."
        )
        .foregroundStyle(.secondary)
        notice
      } else {
        switch model.inbox {
        case .incoming(let preview):
          TransferOrbit(
            symbol: preview.item.kind == .file ? "doc" : "doc.on.clipboard", compact: compact)
          incoming(preview)
        case .unsupported(let error):
          TransferOrbit(symbol: "exclamationmark.triangle", compact: compact)
          heading("Can’t receive this item")
          Text(error.localizedDescription)
          Text("Cancel the offer on Windows or send another item.").foregroundStyle(.secondary)
        case .blocked(let error):
          heading("Check connection")
          Text(error.localizedDescription)
          if error == .localNetwork {
            Button("Open Settings") {
              if let url = URL(string: UIApplication.openSettingsURLString) { openURL(url) }
            }
          }
        case .checking:
          ProgressView("Connecting to Windows…")
          notice
        case .waiting:
          TransferOrbit(symbol: "desktopcomputer", compact: compact)
          heading("Waiting for PC")
          Text("On Windows, open Transfers and choose Receive from device or send an item.")
            .foregroundStyle(.secondary)
          Button("Receive manually") { model.receive() }
          notice
        case .connected:
          TransferOrbit(symbol: "desktopcomputer", compact: compact)
          heading("PC connected")
          if model.status.isEmpty {
            Text("Items sent from Windows will appear here.").foregroundStyle(.secondary)
          } else {
            notice
          }
        }
      }
    }.multilineTextAlignment(.center).frame(maxWidth: .infinity)
  }

  private func source(_ label: String, _ symbol: String, _ color: Color) -> some View {
    HStack(spacing: 12) {
      Image(systemName: symbol).foregroundStyle(color)
        .frame(width: 36, height: 36).background(color.opacity(0.12), in: .rect(cornerRadius: 11))
      Text(label).font(.body.weight(.medium))
      Spacer(minLength: 0)
    }
  }

  private func picker(
    _ label: String, _ symbol: String, _ color: Color, select: @escaping () -> Void
  )
    -> some View
  {
    Button(action: select) {
      HStack {
        source(label, symbol, color)
        Image(systemName: "chevron.right").font(.footnote.bold()).foregroundStyle(.tertiary)
      }.padding(.vertical, 11).contentShape(Rectangle())
    }.buttonStyle(.plain)
  }

  @ViewBuilder private var send: some View {
    if model.peer == nil {
      VStack(spacing: 12) {
        action("Scan pairing code", "qrcode.viewfinder", perform: scanCode)
        Text("Pair only if the six digits match.").font(.footnote).foregroundStyle(.secondary)
      }
    } else {
      VStack(alignment: .leading, spacing: 12) {
        Text("Send to Windows").font(.title3.bold()).accessibilityAddTraits(.isHeader)
        VStack(spacing: 0) {
          ViewThatFits(in: .horizontal) {
            HStack {
              source("Clipboard", "doc.on.clipboard", .accentColor).fixedSize(
                horizontal: true, vertical: false)
              Spacer(minLength: 6)
              paste
            }
            VStack(alignment: .leading) {
              source("Clipboard", "doc.on.clipboard", .accentColor)
              paste
            }
          }.padding(.vertical, 11)
          Divider()
          picker("Photos & videos", "photo.on.rectangle", .pink) { choosingPhoto = true }
          Divider()
          picker("Files", "folder", .blue) { picking = true }
        }
        .padding(.horizontal, 14)
        .background(Color(uiColor: .secondarySystemGroupedBackground), in: .rect(cornerRadius: 22))
        Text("Paste sends copied text or an image. Approve on Windows.")
          .font(.footnote).foregroundStyle(.secondary)
      }
    }
  }

  private var paste: some View {
    PasteButton(supportedContentTypes: [.image, .plainText]) { providers in
      if let first = providers.first { model.paste(first) }
    }
    .tint(Color(red: 0.39, green: 0.21, blue: 0.77))
    .accessibilityHint("Send copied text or an image to Windows")
  }

  private var sendingDisabled: Bool {
    if model.busy { return true }
    guard model.peer != nil else { return false }
    switch model.inbox {
    // Windows declines a send while its own offer is pending.
    case .incoming, .unsupported, .blocked: return true
    case .checking, .waiting, .connected: return false
    }
  }

  var body: some View {
    NavigationStack {
      TransferStage { compact in
        receive(compact: compact)
      } send: {
        send.disabled(sendingDisabled).opacity(sendingDisabled ? 0.5 : 1)
      }
      .navigationBarTitleDisplayMode(.inline)
      .toolbar {
        ToolbarItem(placement: .principal) {
          HStack(spacing: 7) {
            Image("LaunchMark").resizable().frame(width: 26, height: 26).accessibilityHidden(true)
            Text("Nearside").font(.headline)
          }
        }
        if model.peer != nil {
          ToolbarItem(placement: .topBarTrailing) {
            Button {
              editedAddress = model.address
              settings = true
            } label: {
              Image(systemName: "slider.horizontal.3")
            }
            .accessibilityLabel("Paired PC settings").disabled(model.busy)
          }
        }
      }
      .task(id: foregroundPC) {
        if let pc = foregroundPC { await model.observe(pc) }
      }
      .sheet(isPresented: $settings) { pairedPC }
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
