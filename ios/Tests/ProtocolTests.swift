import Foundation

@main
struct Tests {
  // The desktop runs the same fixture in src-tauri/src/transfer/tests.rs.
  private struct Names: Decodable {
    let rejectedCharacters: [[String]]
    let accepted: [String]
    let rejected: [String]
  }

  private static func filenames() throws {
    let root = URL(fileURLWithPath: #filePath).deletingLastPathComponent()
      .deletingLastPathComponent().deletingLastPathComponent()
    let names = try JSONDecoder().decode(
      Names.self,
      from: Data(contentsOf: root.appendingPathComponent("src-tauri/src/transfer/names.json")))
    precondition(!names.accepted.isEmpty && !names.rejected.isEmpty)
    for name in names.accepted {
      try Item(kind: .file, size: 1, name: name).validate()
    }
    for name in names.rejected {
      precondition((try? Item(kind: .file, size: 1, name: name).validate()) == nil, name)
    }
    let ranges = names.rejectedCharacters.map {
      UInt32($0[0], radix: 16)!...UInt32($0[1], radix: 16)!
    }
    // Every plane that has assigned characters
    for value in [UInt32(0)...0x3FFFF, 0xE0000...0xEFFFF].joined() {
      guard let scalar = Unicode.Scalar(value) else { continue }
      let rejected = ranges.contains { $0.contains(value) }
      precondition(Item.isSafe("a\(scalar)b") == !rejected, String(value, radix: 16))
    }
  }

  private static func fileSnapshots() throws {
    let source = try SharedFile.location("notes.txt")
    defer { source.remove() }
    let original = Data("first".utf8)
    for options: Data.WritingOptions in [[], .atomic] {
      try original.write(to: source.url)
      let copy = try SharedFile.copy(source.url)
      defer { copy.remove() }
      let item = try copy.item
      precondition(item.name == "notes.txt" && item.size == original.count)
      try Data("edited during approval".utf8).write(to: source.url, options: options)
      let contents = try Data(contentsOf: copy.url)
      precondition(contents == original)
    }
    try Data().write(to: source.url)
    precondition((try? SharedFile.copy(source.url)) == nil)
  }

  static func main() throws {
    try fileSnapshots()
    func clipboard(_ kind: String, size: Int) throws -> Response {
      let json = #"{"status":"item","item":{"kind":"\#(kind)","size":\#(size)}}"#
      return try JSONDecoder().decode(Response.self, from: Data(json.utf8))
    }
    _ = try clipboard("text", size: 12).clipboardItem(.text)
    _ = try clipboard("png", size: 100).clipboardItem(.png)
    precondition((try? clipboard("file", size: 1).clipboardItem(.file)) == nil)
    precondition((try? clipboard("text", size: 1).clipboardItem(.png)) == nil)
    precondition((try? clipboard("png", size: 16_777_217).clipboardItem(.png)) == nil)
    precondition((try? clipboard("text", size: 0).clipboardItem(.text)) == nil)
    var progress = FileProgress(total: 256 * 1024 * 1024)
    var ticks = [Int]()
    for bytes in stride(from: progress.total, through: 0, by: -65536) {
      if let percent = progress.update(remaining: bytes) { ticks.append(percent) }
    }
    precondition(ticks == Array(1...100))
    var tiny = FileProgress(total: 13)
    precondition(tiny.update(remaining: 0) == 100)
    let key = Data(repeating: 255, count: 32).base64URL
    let qr = "nearside:1:192.168.1.40:48372:\(key):\(key)"
    let invitation = try Invitation(qr)
    precondition(invitation.pin == key)
    for value in ["127.0.0.1", "localhost", "10.0.0.256", "172.32.0.1", "8.8.8.8", "10.0.0.01"] {
      precondition(!Invitation.isPrivate(value))
    }
    for bad in [qr + ":", qr.replacingOccurrences(of: "48372", with: "22"), String(qr.dropLast())] {
      precondition((try? Invitation(bad)) == nil)
    }
    let item = Item(kind: .file, size: 4096, name: "Grüezi.mov")
    try item.validate()
    try filenames()
    for kind in [Item.Kind.text, .png, .file] {
      for size in [-1, 0, Int.max] {
        precondition((try? Item(kind: kind, size: size).validate()) == nil)
      }
    }
    let frame = try Request(action: "put", token: key, item: item).frame()
    let n = try Response.length(frame.prefix(4))
    precondition(n == frame.count - 4)
    let json = try JSONSerialization.jsonObject(with: frame.dropFirst(4)) as! [String: Any]
    precondition(json["action"] as? String == "put" && json["invite"] == nil)
    let reply = Data(#"{"status":"item","item":{"kind":"text","name":null,"size":12}}"#.utf8)
    let parsed = try JSONDecoder().decode(Response.self, from: reply)
    try parsed.require("item")
    try parsed.item!.validate()
    precondition((try? parsed.require("ready")) == nil)
    for bytes: [UInt8] in [[0, 0, 0], [0, 0, 0, 0], [0, 0, 16, 1]] {
      precondition((try? Response.length(Data(bytes))) == nil)
    }
    func preview(_ raw: String) throws -> Preview {
      try JSONDecoder().decode(Response.self, from: Data(raw.utf8)).preview()
    }
    guard case .idle = try preview(#"{"status":"idle"}"#) else { fatalError("Expected idle") }
    guard
      case .available(let pending) = try preview(
        #"{"status":"available","offer":18446744073709551615,"item":{"kind":"text","size":8}}"#)
    else { fatalError("Expected an item") }
    precondition(pending.id == UInt64.max && pending.item.size == 8)
    // An item this version cannot take must not end the observer.
    for item in [
      #"{"kind":"file","name":"../foo","size":1}"#,
      #"{"kind":"file","name":"photo\u200Egpj.exe","size":1}"#,
      #"{"kind":"text","size":8000000}"#,
      #"{"kind":"folder","name":"later","size":1}"#,
    ] {
      guard case .unsupported = try preview(#"{"status":"available","offer":1,"item":\#(item)}"#)
      else { fatalError("Expected an unsupported item") }
    }
    for (bad, stops) in [
      (#"{"status":"available","item":{"kind":"text","size":8}}"#, false),
      (#"{"status":"declined"}"#, false),
      (#"{"status":"denied"}"#, true),
    ] {
      do {
        _ = try preview(bad)
        fatalError("Invalid preview")
      } catch let error as TransferError {
        precondition(error.stopsObserving == stops)
      }
    }
    precondition(TransferError.identity.stopsObserving)
    precondition(!TransferError.network.stopsObserving)
    precondition(Limits.content(1) == 300 && Limits.content(256 * 1024 * 1024) == 4396)
    print("Companion protocol tests passed")
  }
}
