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

// Seconds to wait in each phase. The desktop uses the same limits for content.
enum Limits {
  // Moving one chunk of content, or a reply that needs nobody's approval
  static let idle: TimeInterval = 30
  // The PC allows 90 seconds for consent. Confirming delivery can include buffered data.
  static let answer: TimeInterval = 120

  static func content(_ size: Int) -> TimeInterval { 300 + TimeInterval(size / 65536) }
}

enum TransferError: LocalizedError {
  case invitation, invalid, tooLarge, denied, declined, empty, network, storage, unsupported
  case address, localNetwork, identity, file, changed, unconfirmed, sharing, clipboard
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
    case .changed: return "The file changed while preparing it. Select it again."
    case .unconfirmed: return "Delivery wasn’t confirmed. Check your PC before sending again."
    case .sharing:
      return "Unlock Windows and enable Shared clipboard in Nearside → Transfers."
    case .clipboard: return "Copy the matching text or image on Windows and try again."
    case .network:
      return
        "Can’t reach Windows. Start Transfers on the same network and check the PC address."
    case .storage: return "Couldn’t access the saved pairing. Unlock your device and try again."
    case .unsupported: return "Choose plain text or an image, or send a file instead."
    }
  }

  // Checking for items again cannot fix these. The person has to act first.
  var stopsObserving: Bool {
    switch self {
    case .identity, .denied, .localNetwork: return true
    default: return false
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
    guard let name, Self.isSafe(name) else { throw TransferError.invalid }
  }

  // Characters a filename may not contain. FORBIDDEN in the desktop's transfer/mod.rs must list
  // the same ranges. Both are checked against src-tauri/src/transfer/names.json.
  private static let forbidden: [ClosedRange<UInt32>] = [
    // Controls and characters Windows reserves for paths, streams and patterns
    0x0...0x1F, 0x22...0x22, 0x2A...0x2A, 0x2F...0x2F, 0x3A...0x3A, 0x3C...0x3C, 0x3E...0x3F,
    0x5C...0x5C, 0x7C...0x7C, 0x7F...0x9F,
    // Invisible, blank or direction-changing characters that can disguise a name.
    // ZWNJ, ZWJ and variation selectors stay allowed for emoji and written languages.
    0xAD...0xAD, 0x34F...0x34F, 0x61C...0x61C, 0x115F...0x1160, 0x17B4...0x17B5, 0x180E...0x180E,
    0x200B...0x200B, 0x200E...0x200F, 0x2028...0x202E, 0x2060...0x206F, 0x3164...0x3164,
    0xFEFF...0xFEFF, 0xFFA0...0xFFA0, 0xFFF9...0xFFFB, 0x1BCA0...0x1BCA3, 0x1D173...0x1D17A,
    0xE0000...0xE007F,
  ]

  // Compare scalars, as the desktop does. Swift characters would hide a dot behind an accent.
  static func isSafe(_ name: String) -> Bool {
    // A joiner has nothing to join at either end, where it could hide a dot or an extension.
    let edge: Set<UInt32> = [0x2E, 0x20, 0x200C, 0x200D]
    let scalars = name.unicodeScalars
    guard let first = scalars.first, let last = scalars.last, name.utf8.count <= 180,
      !edge.contains(first.value), !edge.contains(last.value)
    else { return false }
    return !scalars.contains { scalar in forbidden.contains { $0.contains(scalar.value) } }
  }
}

struct PendingItem {
  let id: UInt64
  let item: Item
}

enum Preview {
  case idle
  case available(PendingItem)
  // The PC offers something this version cannot receive. A later offer may be fine.
  case unsupported(TransferError)
}

struct Request: Encodable {
  let action: String
  var token: String?
  var invite: String?
  var offer: UInt64?
  var item: Item?
  var kind: Item.Kind?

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

  private enum CodingKeys: String, CodingKey { case status, code, offer, item }

  init(from decoder: Decoder) throws {
    let fields = try decoder.container(keyedBy: CodingKeys.self)
    status = try fields.decode(String.self, forKey: .status)
    code = try fields.decodeIfPresent(String.self, forKey: .code)
    offer = try fields.decodeIfPresent(UInt64.self, forKey: .offer)
    // A newer PC may describe an item this version cannot read.
    item = try? fields.decodeIfPresent(Item.self, forKey: .item)
  }

  func preview() throws -> Preview {
    if status == "idle" { return .idle }
    try require("available")
    guard let offer else { throw TransferError.invalid }
    guard let item else { return .unsupported(.invalid) }
    do {
      try item.validate()
    } catch let error as TransferError {
      return .unsupported(error)
    }
    return .available(PendingItem(id: offer, item: item))
  }

  func clipboardItem(_ kind: Item.Kind) throws -> Item {
    guard kind != .file, let item, item.kind == kind else { throw TransferError.clipboard }
    try item.validate()
    return item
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
