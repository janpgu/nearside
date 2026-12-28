import Foundation
import Network

// The Rust test provides an ephemeral loopback endpoint and a fresh test identity.
@main
struct Interop {
  static func main() async throws {
    let port = NWEndpoint.Port(rawValue: UInt16(CommandLine.arguments[1])!)!
    let pin = CommandLine.arguments[2]
    let peer = Peer(host: "127.0.0.1", pin: pin, token: Data(repeating: 9, count: 32).base64URL)
    let other = Peer(host: peer.host, pin: "wrong", token: peer.token)
    let rejected = Channel(peer: other, port: port)
    do {
      try await rejected.send(Request(action: "get", token: peer.token).frame())
      _ = try await rejected.reply("item")
      fatalError("An incorrect pin was accepted")
    } catch TransferError.network { rejected.close() }

    let socket = Channel(peer: peer, port: port)
    defer { socket.close() }
    try await socket.send(Request(action: "get", token: peer.token).frame())
    let reply = try await socket.reply("item")
    guard let item = reply.item, item.kind == .text else { throw TransferError.invalid }
    try item.validate()
    let bytes = try await socket.read(item.size)
    precondition(bytes == Data("Grüezi 👋".utf8))
    try await socket.send(Request(action: "done").frame())
  }
}
