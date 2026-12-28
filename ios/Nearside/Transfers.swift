import PhotosUI
import SwiftUI

@MainActor
final class Transfers: ObservableObject {
  enum Recovery {
    case scan, receive, file, photo, paste, settings
  }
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
    do {
      peer = try Pairing.load()
      address = peer?.host ?? ""
    } catch { status = TransferError.storage.localizedDescription }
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
          status = failure.localizedDescription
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
      _ = try await socket.reply("ok")
      try Task.checkCancellation()
      try Pairing.save(pc)
      peer = pc
      address = pc.host
      status = "Paired with your PC."
    }
  }

  private func paired() throws -> Peer {
    guard let peer, Invitation.isPrivate(address) else { throw TransferError.address }
    return Peer(host: address, pin: peer.pin, token: peer.token)
  }

  func receive() {
    start(.receive) { [self] in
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
        let bytes = try await socket.read(item.size)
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
    status = "Accept the transfer on your PC."
    try await socket.send(Request(action: "put", token: pc.token, item: item).frame())
    _ = try await socket.reply("ready")
    status = "Sending…"
    try await write(socket)
    status = "Confirming delivery…"
    do {
      _ = try await socket.reply("ok")
    } catch {
      throw TransferError.unconfirmed
    }
    status =
      item.kind == .file ? "Saved to Downloads → Nearside." : "Copied to the Windows clipboard."
  }

  func paste(_ provider: NSItemProvider) {
    start(.paste) { [self] in
      let (kind, bytes) = try await Clipboard.readPaste(provider)
      try await send(Item(kind: kind, size: bytes.count)) { try await $0.send(bytes) }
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
