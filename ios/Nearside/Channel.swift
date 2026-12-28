import CryptoKit
import Foundation
import Network
import Security

final class Channel {
  private let connection: NWConnection
  private let timeout: DispatchWorkItem

  init(peer: Peer, port: NWEndpoint.Port = 48372) {
    let queue = DispatchQueue(label: "app.nearside.transfer")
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
        complete(Data(SHA256.hash(data: der)).base64URL == peer.pin)
      }, queue)
    let socket = NWConnection(
      host: NWEndpoint.Host(peer.host), port: port,
      using: NWParameters(tls: tls, tcp: NWProtocolTCP.Options()))
    connection = socket
    timeout = DispatchWorkItem { socket.cancel() }
    queue.asyncAfter(deadline: .now() + 300, execute: timeout)
    socket.stateUpdateHandler = { [weak socket] state in
      if case .waiting = state { socket?.cancel() }
    }
    socket.start(queue: queue)
  }

  func close() {
    timeout.cancel()
    connection.cancel()
  }

  func send(_ bytes: Data) async throws {
    try Task.checkCancellation()
    try await withCheckedThrowingContinuation { (continuation: CheckedContinuation<Void, Error>) in
      connection.send(
        content: bytes,
        completion: .contentProcessed { error in
          if error != nil {
            continuation.resume(throwing: TransferError.network)
          } else {
            continuation.resume()
          }
        })
    }
  }

  func read(_ size: Int) async throws -> Data {
    var result = Data()
    while result.count < size {
      try Task.checkCancellation()
      let count = min(65536, size - result.count)
      let chunk: Data = try await withCheckedThrowingContinuation { continuation in
        connection.receive(minimumIncompleteLength: 1, maximumLength: count) { data, _, _, error in
          guard error == nil, let data, !data.isEmpty else {
            continuation.resume(throwing: TransferError.network)
            return
          }
          continuation.resume(returning: data)
        }
      }
      result.append(chunk)
    }
    return result
  }

  func reply(_ expected: String) async throws -> Response {
    let count = try await Response.length(read(4))
    let response = try await JSONDecoder().decode(Response.self, from: read(count))
    try response.require(expected)
    return response
  }

  func upload(_ file: URL, size: Int) async throws {
    let handle = try FileHandle(forReadingFrom: file)
    defer { try? handle.close() }
    var remaining = size
    while remaining > 0 {
      guard let chunk = try handle.read(upToCount: min(remaining, 65536)), !chunk.isEmpty
      else { throw TransferError.invalid }
      try await send(chunk)
      remaining -= chunk.count
    }
  }

  func download(_ file: URL, size: Int) async throws {
    try Data().write(to: file, options: .withoutOverwriting)
    let handle = try FileHandle(forWritingTo: file)
    defer { try? handle.close() }
    var remaining = size
    while remaining > 0 {
      let chunk = try await read(min(remaining, 65536))
      try handle.write(contentsOf: chunk)
      remaining -= chunk.count
    }
    try handle.close()
  }
}
