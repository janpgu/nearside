import CryptoKit
import Foundation
import Network
import Security
import os

final class Channel {
  private let failure = OSAllocatedUnfairLock(initialState: TransferError.network)
  private let connection: NWConnection
  private let idle: TimeInterval

  init(peer: Peer, port: NWEndpoint.Port = 48372, idle: TimeInterval = Limits.idle) {
    self.idle = idle
    let queue = DispatchQueue(label: "app.nearside.transfer")
    let failure = self.failure
    let tls = NWProtocolTLS.Options()
    sec_protocol_options_set_min_tls_protocol_version(tls.securityProtocolOptions, .TLSv13)
    sec_protocol_options_set_verify_block(
      tls.securityProtocolOptions,
      { _, trust, complete in
        let reference = sec_trust_copy_ref(trust).takeRetainedValue()
        guard let chain = SecTrustCopyCertificateChain(reference) as? [SecCertificate],
          let certificate = chain.first
        else {
          complete(false)
          return
        }
        let der = SecCertificateCopyData(certificate) as Data
        let matches = Data(SHA256.hash(data: der)).base64URL == peer.pin
        if !matches { failure.withLock { $0 = .identity } }
        complete(matches)
      }, queue)
    let socket = NWConnection(
      host: NWEndpoint.Host(peer.host), port: port,
      using: NWParameters(tls: tls, tcp: NWProtocolTCP.Options()))
    connection = socket
    // Report an unreachable PC before the first request times out.
    let connecting = DispatchWorkItem { [weak socket] in socket?.cancel() }
    queue.asyncAfter(deadline: .now() + 20, execute: connecting)
    socket.stateUpdateHandler = { [weak socket] state in
      switch state {
      case .waiting, .failed:
        if socket?.currentPath?.unsatisfiedReason == .localNetworkDenied {
          failure.withLock { $0 = .localNetwork }
        }
        // Network may keep a failed TLS attempt in waiting for automatic retry.
        // Our requests are single-use and only the user can start another one.
        connecting.cancel()
        socket?.cancel()
      case .ready, .cancelled: connecting.cancel()
      default: break
      }
    }
    socket.start(queue: queue)
  }

  func close() {
    connection.cancel()
  }

  // Closing the connection also fails a send or receive that is waiting on it.
  private func deadline(_ seconds: TimeInterval) -> DispatchWorkItem {
    let item = DispatchWorkItem { [weak connection] in connection?.cancel() }
    DispatchQueue.global().asyncAfter(deadline: .now() + seconds, execute: item)
    return item
  }

  func send(_ bytes: Data) async throws {
    try Task.checkCancellation()
    let stalled = deadline(idle)
    defer { stalled.cancel() }
    try await withCheckedThrowingContinuation { (continuation: CheckedContinuation<Void, Error>) in
      connection.send(
        content: bytes,
        completion: .contentProcessed { [failure] error in
          if error != nil {
            continuation.resume(throwing: failure.withLock { $0 })
          } else {
            continuation.resume()
          }
        })
    }
  }

  private func read(_ size: Int, idle: TimeInterval) async throws -> Data {
    var result = Data()
    while result.count < size {
      try Task.checkCancellation()
      let count = min(65536, size - result.count)
      let stalled = deadline(idle)
      defer { stalled.cancel() }
      let chunk: Data = try await withCheckedThrowingContinuation { continuation in
        connection.receive(minimumIncompleteLength: 1, maximumLength: count) {
          [failure] data, _, _, error in
          guard error == nil, let data, !data.isEmpty else {
            continuation.resume(throwing: failure.withLock { $0 })
            return
          }
          continuation.resume(returning: data)
        }
      }
      result.append(chunk)
    }
    return result
  }

  private func response(within seconds: TimeInterval) async throws -> Response {
    let late = deadline(seconds)
    defer { late.cancel() }
    let count = try await Response.length(read(4, idle: seconds))
    return try await JSONDecoder().decode(Response.self, from: read(count, idle: seconds))
  }

  func pull(token: String, kind: Item.Kind) async throws -> Data {
    try await send(Request(action: "pull", token: token, kind: kind).frame())
    do {
      let item = try await reply("item", within: idle).clipboardItem(kind)
      return try await receive(item.size)
    } catch TransferError.empty {
      throw TransferError.clipboard
    }
  }

  func push(token: String, kind: Item.Kind, bytes: Data) async throws {
    let item = Item(kind: kind, size: bytes.count)
    try item.validate()
    try await send(Request(action: "push", token: token, item: item).frame())
    _ = try await reply("ready", within: idle)
    try await upload(bytes)
    do {
      _ = try await reply("ok", within: idle)
    } catch {
      throw TransferError.unconfirmed
    }
  }

  func nextOffer() async throws -> Preview {
    // The PC sends a heartbeat every ten seconds, even with no pending item.
    try await response(within: 16).preview()
  }

  func reply(_ expected: String, within seconds: TimeInterval = Limits.idle) async throws
    -> Response
  {
    let response = try await response(within: seconds)
    try response.require(expected)
    return response
  }

  func receive(_ size: Int) async throws -> Data {
    let late = deadline(Limits.content(size))
    defer { late.cancel() }
    return try await read(size, idle: idle)
  }

  func upload(_ bytes: Data) async throws {
    let late = deadline(Limits.content(bytes.count))
    defer { late.cancel() }
    var rest = bytes[...]
    while !rest.isEmpty {
      try await send(Data(rest.prefix(65536)))
      rest = rest.dropFirst(65536)
    }
  }

  func upload(_ file: URL, size: Int, progress: @MainActor (Int) -> Void) async throws {
    let late = deadline(Limits.content(size))
    defer { late.cancel() }
    let handle = try FileHandle(forReadingFrom: file)
    defer { try? handle.close() }
    var meter = FileProgress(total: size)
    var remaining = size
    while remaining > 0 {
      guard let chunk = try handle.read(upToCount: min(remaining, 65536)), !chunk.isEmpty
      else { throw TransferError.invalid }
      try await send(chunk)
      remaining -= chunk.count
      if let value = meter.update(remaining: remaining) { await progress(value) }
    }
  }

  func download(_ file: URL, size: Int, progress: @MainActor (Int) -> Void) async throws {
    let late = deadline(Limits.content(size))
    defer { late.cancel() }
    try Data().write(to: file, options: .withoutOverwriting)
    let handle = try FileHandle(forWritingTo: file)
    defer { try? handle.close() }
    var meter = FileProgress(total: size)
    var remaining = size
    while remaining > 0 {
      let chunk = try await read(min(remaining, 65536), idle: idle)
      try handle.write(contentsOf: chunk)
      remaining -= chunk.count
      if let value = meter.update(remaining: remaining) { await progress(value) }
    }
    try handle.close()
  }
}
