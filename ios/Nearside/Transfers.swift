import PhotosUI
import SwiftUI

@MainActor
final class Transfers: ObservableObject {
  enum Recovery {
    case scan, receive, file, photo, paste, settings
  }
  enum Inbox {
    case checking, waiting, connected
    case incoming(PendingItem)
    case unsupported(TransferError)
    case blocked(TransferError)
  }

  @Published private(set) var inbox: Inbox = .checking
  @Published var recovery: Recovery?
  @Published private(set) var progress: Int?
  @Published var peer: Peer?
  @Published var address = ""
  @Published var status = ""
  @Published var code: String?
  @Published var export: SharedFile?
  @Published private(set) var busy = false
  private var channel: Channel?
  private var operation: Task<Void, Never>?

  init() {
    #if DEBUG && targetEnvironment(simulator)
      // No usable address, credentials or keychain access in UI fixtures.
      if let scene = ProcessInfo.processInfo.environment["NEARSIDE_UI_TEST"] {
        peer = Peer(host: "", pin: "", token: "")
        switch scene {
        case "incoming": inbox = .incoming(PendingItem(id: 1, item: Item(kind: .text, size: 12)))
        case "unsupported": inbox = .unsupported(.invalid)
        default: inbox = .waiting
        }
        return
      }
    #endif
    do {
      peer = try Pairing.load()
      address = peer?.host ?? ""
    } catch { status = TransferError.storage.localizedDescription }
  }

  var target: Peer? { try? paired() }

  // This task belongs to the foreground scene, independent of layout or orientation.
  // Only a user action can start a content transfer.
  func observe(_ pc: Peer) async {
    inbox = .checking
    var backoff = 1
    while !Task.isCancelled {
      let socket = Channel(peer: pc)
      defer { socket.close() }
      do {
        try await withTaskCancellationHandler {
          try await socket.send(Request(action: "watch", token: pc.token).frame())
          while !Task.isCancelled {
            let preview = try await socket.nextOffer()
            try Task.checkCancellation()
            switch preview {
            case .idle: inbox = .connected
            case .available(let item): inbox = .incoming(item)
            case .unsupported(let error): inbox = .unsupported(error)
            }
            backoff = 1
          }
        } onCancel: {
          socket.close()
        }
      } catch {
        if Task.isCancelled { return }
        socket.close()
        if let failure = error as? TransferError, failure.stopsObserving {
          inbox = .blocked(failure)
          return
        }
        // Older desktops only support the explicit Receive action.
        inbox = .waiting
        try? await Task.sleep(for: .seconds(backoff))
        backoff = min(8, backoff * 2)
      }
    }
  }

  func forget() {
    recovery = nil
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

  private func start(_ retry: Recovery, _ work: @escaping () async throws -> Void) {
    guard !busy else { return }
    recovery = nil
    busy = true
    status = "Preparing…"
    operation = Task {
      defer {
        channel?.close()
        channel = nil
        code = nil
        progress = nil
        busy = false
        operation = nil
      }
      do {
        try Task.checkCancellation()
        try await work()
      } catch {
        let failure = error as? TransferError ?? (error is DecodingError ? .invalid : .file)
        if failure == .unconfirmed {
          status = failure.localizedDescription
        } else if Task.isCancelled {
          status = "Cancelled."
          recovery = retry
        } else {
          if retry == .scan && failure == .network {
            status = "Can’t connect. Check the PC address in Transfers, then scan a fresh code."
          } else {
            status = failure.localizedDescription
          }
          switch failure {
          case .localNetwork: recovery = .settings
          case .identity, .denied: break
          default: recovery = retry
          }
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
    start(.scan) { [self] in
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
      _ = try await socket.reply("ok", within: Limits.answer)
      try Task.checkCancellation()
      try Pairing.save(pc)
      peer = pc
      address = pc.host
      status = ""
    }
  }

  private func paired() throws -> Peer {
    guard let peer, Invitation.isPrivate(address) else { throw TransferError.address }
    return Peer(host: address, pin: peer.pin, token: peer.token)
  }

  func receive(_ preview: PendingItem? = nil) {
    start(.receive) { [self] in
      let pc = try paired()
      let socket = try connect(pc)
      status = "Checking for an item…"
      try await socket.send(Request(action: "get", token: pc.token, offer: preview?.id).frame())
      guard let item = try await socket.reply("item").item else { throw TransferError.invalid }
      try item.validate()
      status = "Receiving…"
      if let name = item.name {
        let file = try SharedFile.location(name)
        do {
          progress = 0
          try await socket.download(file.url, size: item.size) { self.progress = $0 }
          try Task.checkCancellation()
          export = file
          status = "Received. Choose where to save your file."
        } catch {
          file.remove()
          throw error
        }
      } else {
        let bytes = try await socket.receive(item.size)
        try Task.checkCancellation()
        try Clipboard.write(item, data: bytes)
        status = "Copied to your clipboard."
      }
      do {
        try await socket.send(Request(action: "done").frame())
      } catch {
        status += " The PC didn’t receive confirmation."
      }
    }
  }

  private func send(_ item: Item, write: (Channel) async throws -> Void) async throws {
    try item.validate()
    let pc = try paired()
    let socket = try connect(pc)
    status = "Connecting to Windows…"
    try await socket.send(Request(action: "put", token: pc.token, item: item).frame())
    status = "Approve on Windows to finish sending."
    _ = try await socket.reply("ready", within: Limits.answer)
    status = "Sending…"
    try await write(socket)
    status = "Confirming delivery…"
    do {
      _ = try await socket.reply("ok", within: Limits.answer)
    } catch {
      throw TransferError.unconfirmed
    }
    status =
      item.kind == .file ? "Saved to Downloads → Nearside." : "Copied to the Windows clipboard."
  }

  func paste(_ provider: NSItemProvider) {
    start(.paste) { [self] in
      let (kind, bytes) = try await Clipboard.readPaste(provider)
      try await send(Item(kind: kind, size: bytes.count)) { try await $0.upload(bytes) }
    }
  }

  private func upload(_ url: URL) async throws {
    let item = try SharedFile.metadata(url)
    try await send(item) { socket in
      progress = 0
      try await socket.upload(url, size: item.size) { self.progress = $0 }
    }
  }

  func sendFile(_ url: URL) {
    start(.file) { [self] in
      let access = url.startAccessingSecurityScopedResource()
      defer { if access { url.stopAccessingSecurityScopedResource() } }
      try await upload(url)
    }
  }

  func sendPhoto(_ photo: PhotosPickerItem) {
    start(.photo) { [self] in
      guard let file = try await photo.loadTransferable(type: SharedFile.self) else {
        throw TransferError.unsupported
      }
      defer { file.remove() }
      try await upload(file.url)
    }
  }
}
