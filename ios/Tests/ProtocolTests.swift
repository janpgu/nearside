import Foundation

@main
struct Tests {
  static func main() throws {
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
    for name in ["..", ".hidden", "../hello", "D:\\test", "file\u{202e}gnp", "abc "] {
      precondition((try? Item(kind: .file, size: 1, name: name).validate()) == nil)
    }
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
    func preview(_ raw: String) throws -> PendingItem? {
      try JSONDecoder().decode(Response.self, from: Data(raw.utf8)).pendingItem()
    }
    let idle = try preview(#"{"status":"idle"}"#)
    precondition(idle == nil)
    let available = try preview(
      #"{"status":"available","offer":18446744073709551615,"item":{"kind":"text","size":8}}"#)
    precondition(available?.id == UInt64.max && available?.item.size == 8)
    for bad in [
      #"{"status":"available","item":{"kind":"text","size":8}}"#,
      #"{"status":"available","offer":1,"item":{"kind":"file","name":"../foo","size":1}}"#,
      #"{"status":"denied"}"#,
    ] {
      do {
        _ = try preview(bad)
        fatalError("Invalid preview")
      } catch is TransferError {}
    }
    print("Companion protocol tests passed")
  }
}
