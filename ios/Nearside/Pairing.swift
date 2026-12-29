import Foundation
import Security

enum Pairing {
  private static let query: [String: Any] = [
    kSecClass as String: kSecClassGenericPassword,
    kSecAttrService as String: "app.nearside.companion",
    kSecAttrAccount as String: "desktop-v1",
  ]

  static func load() throws -> Peer? {
    var request = query
    request[kSecReturnData as String] = true
    var item: CFTypeRef?
    let status = SecItemCopyMatching(request as CFDictionary, &item)
    if status == errSecItemNotFound { return nil }
    guard status == errSecSuccess, let bytes = item as? Data else { throw TransferError.storage }
    return try JSONDecoder().decode(Peer.self, from: bytes)
  }

  static func save(_ peer: Peer) throws {
    var entry = query
    entry[kSecAttrAccessible as String] = kSecAttrAccessibleWhenUnlockedThisDeviceOnly
    entry[kSecValueData as String] = try JSONEncoder().encode(peer)
    guard SecItemAdd(entry as CFDictionary, nil) == errSecSuccess else {
      throw TransferError.storage
    }
  }

  static func updateAddress(_ host: String) throws -> Peer {
    guard Invitation.isPrivate(host), let pc = try load() else { throw TransferError.address }
    let peer = Peer(host: host, pin: pc.pin, token: pc.token)
    let change = [kSecValueData as String: try JSONEncoder().encode(peer)]
    guard SecItemUpdate(query as CFDictionary, change as CFDictionary) == errSecSuccess else {
      throw TransferError.storage
    }
    return peer
  }

  static func forget() throws {
    let status = SecItemDelete(query as CFDictionary)
    guard status == errSecSuccess || status == errSecItemNotFound else {
      throw TransferError.storage
    }
  }

  static func newPeer(_ invitation: Invitation) throws -> Peer {
    var bytes = [UInt8](repeating: 0, count: 32)
    guard SecRandomCopyBytes(kSecRandomDefault, bytes.count, &bytes) == errSecSuccess
    else { throw TransferError.storage }
    return Peer(host: invitation.host, pin: invitation.pin, token: Data(bytes).base64URL)
  }
}
