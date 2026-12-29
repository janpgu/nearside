import Foundation
import Network

// The Rust test provides an ephemeral loopback endpoint and a fresh test identity.
@main
struct Interop {
  @MainActor static func main() async throws {
    let port = NWEndpoint.Port(rawValue: UInt16(CommandLine.arguments[1])!)!
    let pin = CommandLine.arguments[2]
    let peer = Peer(host: "127.0.0.1", pin: pin, token: Data(repeating: 9, count: 32).base64URL)
    let other = Peer(host: peer.host, pin: "wrong", token: peer.token)
    let rejected = Channel(peer: other, port: port)
    do {
      try await rejected.send(Request(action: "get", token: peer.token).frame())
      _ = try await rejected.reply("item")
      fatalError("An incorrect pin was accepted")
    } catch TransferError.identity { rejected.close() }

    let observer = Channel(peer: peer, port: port)
    defer { observer.close() }
    try await observer.send(Request(action: "watch", token: peer.token).frame())
    // The first offer has a name this app refuses. The same connection must recover from it.
    guard case .unsupported = try await observer.nextOffer() else { throw TransferError.invalid }
    let legacy = Channel(peer: peer, port: port)
    try await legacy.send(Request(action: "get", token: peer.token).frame())
    _ = try await legacy.reply("item")
    legacy.close()
    var next = try await observer.nextOffer()
    while case .idle = next { next = try await observer.nextOffer() }
    guard case .available(let preview) = next, preview.item.kind == .text else {
      throw TransferError.invalid
    }
    let socket = Channel(peer: peer, port: port)
    defer { socket.close() }
    try await socket.send(Request(action: "get", token: peer.token, offer: preview.id).frame())
    let reply = try await socket.reply("item")
    guard let item = reply.item, item.kind == .text else { throw TransferError.invalid }
    try item.validate()
    let bytes = try await socket.receive(item.size)
    precondition(bytes == Data("Grüezi 👋".utf8))
    try await socket.send(Request(action: "done").frame())

    let clipboard = Channel(peer: peer, port: port)
    defer { clipboard.close() }
    let text = Data("Hello from Swift ✨".utf8)
    let request = Request(
      action: "put", token: peer.token, item: Item(kind: .text, size: text.count))
    try await clipboard.send(request.frame())
    _ = try await clipboard.reply("ready")
    try await clipboard.upload(text)
    _ = try await clipboard.reply("ok")

    let source = URL(fileURLWithPath: CommandLine.arguments[3])
    let file = try SharedFile.copy(source)
    defer { file.remove() }
    let movie = Channel(peer: peer, port: port)
    defer { movie.close() }
    let media = try file.item
    try await movie.send(Request(action: "put", token: peer.token, item: media).frame())
    try Data("changed".utf8).write(to: source, options: .atomic)
    _ = try await movie.reply("ready")
    var percent = 0
    try await movie.upload(file.url, size: media.size) { next in
      precondition(next > percent)
      percent = next
    }
    precondition(percent == 100)
    _ = try await movie.reply("ok")

    let sharedPort = NWEndpoint.Port(rawValue: UInt16(CommandLine.arguments[4])!)!
    let push = Channel(peer: peer, port: sharedPort)
    defer { push.close() }
    try await push.push(token: peer.token, kind: .text, bytes: text)
    let pull = Channel(peer: peer, port: sharedPort)
    defer { pull.close() }
    let copied = try await pull.pull(token: peer.token, kind: .text)
    precondition(copied == text)

    // An authenticated PC that goes silent while content is due is cut off.
    let silent = Channel(peer: peer, port: port, idle: 1)
    try await silent.send(Request(action: "watch", token: peer.token).frame())
    _ = try await silent.nextOffer()
    do {
      _ = try await silent.receive(1024)
      fatalError("A silent PC was not cut off")
    } catch TransferError.network { silent.close() }
  }
}
