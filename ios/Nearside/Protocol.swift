import Foundation

struct FileProgress {
  let total: Int
  private(set) var percent = 0

  mutating func update(remaining: Int) -> Int? {
    let next = (total - remaining) * 100 / total
    guard next > percent else { return nil }
    percent = next
    return next
  }
}

enum TransferError: LocalizedError {
  case invitation, invalid, tooLarge, denied, declined, empty, network, storage, unsupported
  case address, localNetwork, identity, file, unconfirmed
  var errorDescription: String? {
    switch self {
    case .invitation: return "Scan a new pairing code from Transfers on your PC."
    case .invalid: return "This item or filename isn’t supported. Try a different one."
    case .tooLarge: return "Use up to 1 MiB of text, 16 MiB of PNG or 256 MiB per file."
    case .denied:
      return "Pairing was rejected. Forget the pairing on both devices and scan a new code."
    case .declined: return "The PC declined the request or the request expired."
    case .empty: return "Nothing is waiting. Send the item again from Windows."
    case .address: return "Enter the private IPv4 address shown in Transfers on your PC."
    case .localNetwork: return "Allow Local Network in Settings, then try again."
    case .identity:
      return "This PC’s identity doesn’t match. Check its address before pairing again."
    case .file: return "Check that the file is available locally and there’s enough free space."
    case .unconfirmed: return "Delivery wasn’t confirmed. Check your PC before sending again."
    case .network:
      return
        "Can’t reach Windows. Start Transfers on the same network and check the PC address."
    case .storage: return "Couldn’t access the saved pairing. Unlock your device and try again."
    case .unsupported: return "Choose plain text or an image, or send a file instead."
    }
  }
}

extension Data {
  var base64URL: String {
    base64EncodedString().replacingOccurrences(of: "+", with: "-")
      .replacingOccurrences(of: "/", with: "_").replacingOccurrences(of: "=", with: "")
  }
}

struct Invitation {
  let host: String
  let pin: String
  let invite: String

  init(_ raw: String) throws {
    let fields = raw.components(separatedBy: ":")
    guard fields.count == 6, fields[0] == "nearside", fields[1] == "1", fields[3] == "48372",
      Self.isPrivate(fields[2]), Self.validKey(fields[4]), Self.validKey(fields[5])
    else { throw TransferError.invitation }
    host = fields[2]
    pin = fields[4]
    invite = fields[5]
  }

  private static func validKey(_ value: String) -> Bool {
    let encoded = value.replacingOccurrences(of: "-", with: "+").replacingOccurrences(
      of: "_", with: "/")
    guard value.utf8.count == 43, let data = Data(base64Encoded: encoded + "=") else {
      return false
    }
    return data.count == 32 && data.base64URL == value
  }

  static func isPrivate(_ host: String) -> Bool {
    let fields = host.components(separatedBy: ".")
    let bytes = fields.compactMap { UInt8($0) }
    guard fields.count == 4, bytes.count == 4, bytes.map({ String($0) }) == fields else {
      return false
    }
    return bytes[0] == 10 || (bytes[0] == 172 && (16...31).contains(bytes[1]))
      || (bytes[0] == 192 && bytes[1] == 168)
  }
}

struct Peer: Codable, Equatable {
  let host: String
  let pin: String
  let token: String
}

struct Item: Codable {
  enum Kind: String, Codable { case text, png, file }
  let kind: Kind
  let size: Int
  var name: String?

  func validate() throws {
    let mib = kind == .file ? 256 : kind == .png ? 16 : 1
    guard size > 0 else { throw TransferError.invalid }
    guard size <= mib * 1024 * 1024 else { throw TransferError.tooLarge }
    guard kind == .file else {
      if name != nil { throw TransferError.invalid }
      return
    }
    let unsafe = CharacterSet.controlCharacters.union(CharacterSet(charactersIn: "/\\:*?\"<>|"))
    guard let name, !name.isEmpty, name.utf8.count <= 180,
      !name.hasPrefix("."), !name.hasSuffix("."), !name.hasPrefix(" "), !name.hasSuffix(" "),
      name.rangeOfCharacter(from: unsafe) == nil
    else { throw TransferError.invalid }
  }
}

struct PendingItem {
  let id: UInt64
  let item: Item
}

struct Request: Encodable {
  let action: String
  var token: String?
  var invite: String?
  var offer: UInt64?
  var item: Item?

  func frame() throws -> Data {
    let payload = try JSONEncoder().encode(self)
    guard payload.count <= 4096 else { throw TransferError.invalid }
    var length = UInt32(payload.count).bigEndian
    return withUnsafeBytes(of: &length) { Data($0) } + payload
  }
}

struct Response: Decodable {
  let status: String
  let code: String?
  let offer: UInt64?
  let item: Item?

  func pendingItem() throws -> PendingItem? {
    if status == "idle" { return nil }
    try require("available")
    guard let offer, let item else { throw TransferError.invalid }
    try item.validate()
    return PendingItem(id: offer, item: item)
  }

  static func length(_ data: Data) throws -> Int {
    guard data.count == 4 else { throw TransferError.invalid }
    let n = data.reduce(0) { ($0 << 8) | Int($1) }
    guard (1...4096).contains(n) else { throw TransferError.invalid }
    return n
  }

  func require(_ expected: String) throws {
    if status == expected { return }
    switch status {
    case "denied": throw TransferError.denied
    case "declined": throw TransferError.declined
    case "empty": throw TransferError.empty
    default: throw TransferError.invalid
    }
  }
}
