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

@MainActor
final class Transfers: ObservableObject {
  @Published var peer: Peer?
  @Published var address = ""
  @Published var status = ""
  @Published var code: String?
  @Published var export: SharedFile?
  @Published private(set) var busy = false
  private var channel: Channel?
  private var operation: Task<Void, Never>?

  init() {
    do {
      peer = try Pairing.load()
      address = peer?.host ?? ""
    } catch { status = TransferError.storage.localizedDescription }
  }

  func forget() {
    do {
      try Pairing.forget()
      peer = nil
      address = ""
      status = "On Windows, choose Forget phone before pairing again."
    } catch { status = error.localizedDescription }
  }

  func cancel() {
    operation?.cancel()
    channel?.close()
  }

  private func start(_ work: @escaping () async throws -> Void) {
    guard !busy else { return }
    busy = true
    status = "Preparing…"
    operation = Task {
      defer {
        channel?.close()
        channel = nil
        code = nil
        busy = false
        operation = nil
      }
      do { try await work() } catch {
        if Task.isCancelled {
          status = "Cancelled."
        } else {
          status = (error as? TransferError ?? .network).localizedDescription
        }
      }
    }
  }

  private func connect(_ pc: Peer) throws -> Channel {
    try Task.checkCancellation()
    guard Invitation.isPrivate(pc.host) else { throw TransferError.invitation }
    let socket = Channel(peer: pc)
    channel = socket
    return socket
  }

  func pair(_ raw: String) {
    start { [self] in
      let invitation = try Invitation(raw)
      let pc = try Pairing.newPeer(invitation)
      let socket = try connect(pc)
      status = "Connecting to \(pc.host)…"
      try await socket.send(
        Request(action: "pair", token: pc.token, invite: invitation.invite).frame())
      let response = try await socket.reply("confirm")
      guard let digits = response.code, digits.count == 6, digits.allSatisfy(\.isNumber)
      else { throw TransferError.invalid }
      code = digits
      status = "Only approve on your PC if both codes match."
      _ = try await socket.reply("ok")
      try Task.checkCancellation()
      try Pairing.save(pc)
      peer = pc
      address = pc.host
      status = "Paired with your PC."
    }
  }

  private func paired() throws -> Peer {
    guard let peer, Invitation.isPrivate(address) else { throw TransferError.network }
    return Peer(host: address, pin: peer.pin, token: peer.token)
  }

  func receive() {
    start { [self] in
      let pc = try paired()
      let socket = try connect(pc)
      status = "Checking for an item…"
      try await socket.send(Request(action: "get", token: pc.token).frame())
      guard let item = try await socket.reply("item").item else { throw TransferError.invalid }
      try item.validate()
      status = "Receiving…"
      if let name = item.name {
        let file = try SharedFile.location(name)
        do {
          try await socket.download(file.url, size: item.size)
          try Task.checkCancellation()
          export = file
          status = "Received. Choose where to save your file."
        } catch {
          file.remove()
          throw error
        }
      } else {
        let bytes = try await socket.read(item.size)
        try Task.checkCancellation()
        try Clipboard.write(item, data: bytes)
        status = "Copied to your clipboard."
      }
      try await socket.send(Request(action: "done").frame())
    }
  }

  private func send(_ item: Item, write: (Channel) async throws -> Void) async throws {
    try item.validate()
    let pc = try paired()
    let socket = try connect(pc)
    status = "Accept the transfer on your PC."
    try await socket.send(Request(action: "put", token: pc.token, item: item).frame())
    _ = try await socket.reply("ready")
    status = "Sending…"
    try await write(socket)
    _ = try await socket.reply("ok")
    status =
      item.kind == .file ? "Saved to Downloads → Nearside." : "Copied to the Windows clipboard."
  }

  func paste(_ provider: NSItemProvider) {
    start { [self] in
      let (kind, bytes) = try await Clipboard.readPaste(provider)
      try await send(Item(kind: kind, size: bytes.count)) { try await $0.send(bytes) }
    }
  }

  private func upload(_ url: URL) async throws {
    let item = try SharedFile.metadata(url)
    try await send(item) { try await $0.upload(url, size: item.size) }
  }

  func sendFile(_ url: URL) {
    start { [self] in
      let access = url.startAccessingSecurityScopedResource()
      defer { if access { url.stopAccessingSecurityScopedResource() } }
      try await upload(url)
    }
  }

  func sendPhoto(_ photo: PhotosPickerItem) {
    start { [self] in
      guard let file = try await photo.loadTransferable(type: SharedFile.self) else {
        throw TransferError.unsupported
      }
      defer { file.remove() }
      try await upload(file.url)
    }
  }
}

struct TransfersView: View {
  @StateObject private var model = Transfers()
  @State private var scan = false
  @State private var picking = false
  @State private var forgetting = false
  @State private var photo: PhotosPickerItem?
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
              if model.busy { ProgressView() }
              Text(model.status)
            }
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
              Task {
                guard DataScannerViewController.isSupported,
                  await AVCaptureDevice.requestAccess(for: .video),
                  DataScannerViewController.isAvailable
                else {
                  model.status = "Scanning requires camera access and a supported device."
                  return
                }
                scan = true
              }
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
            PhotosPicker(
              selection: $photo, matching: .any(of: [.images, .videos]),
              preferredItemEncoding: .current
            ) {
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
        case .failure: model.status = "Unable to open the selected file."
        }
      }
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
