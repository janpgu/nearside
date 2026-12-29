import AppIntents
import UIKit
import UniformTypeIdentifiers

// Shortcuts supplies the input and copies the result. The app never polls the pasteboard.
private enum SharedClipboard {
  static func connect() throws -> (Channel, Peer) {
    try Task.checkCancellation()
    guard let pc = try Pairing.load() else { throw TransferError.invitation }
    guard Invitation.isPrivate(pc.host) else { throw TransferError.address }
    return (Channel(peer: pc, port: 48373, idle: 8), pc)
  }

  static func get(_ kind: Item.Kind) async throws -> Data {
    let (channel, pc) = try connect()
    defer { channel.close() }
    do {
      return try await channel.pull(token: pc.token, kind: kind)
    } catch TransferError.network {
      throw TransferError.sharing
    }
  }

  static func send(_ bytes: Data, as kind: Item.Kind) async throws {
    let (channel, pc) = try connect()
    defer { channel.close() }
    do {
      try await channel.push(token: pc.token, kind: kind, bytes: bytes)
    } catch TransferError.network {
      throw TransferError.sharing
    }
  }
}

struct GetWindowsText: AppIntent {
  static var title: LocalizedStringResource = "Get Windows Text"
  static var description = IntentDescription(
    "Get the paired PC’s clipboard text. Add Copy to Clipboard after this action.")
  static var authenticationPolicy: IntentAuthenticationPolicy { .requiresLocalDeviceAuthentication }

  func perform() async throws -> some IntentResult & ReturnsValue<String> {
    let data = try await SharedClipboard.get(.text)
    return .result(value: try Clipboard.text(data))
  }
}

struct SendWindowsText: AppIntent {
  static var title: LocalizedStringResource = "Send Text to Windows"
  static var description = IntentDescription("Replace the paired PC’s clipboard with text.")
  static var authenticationPolicy: IntentAuthenticationPolicy { .requiresLocalDeviceAuthentication }

  @Parameter(title: "Text") var text: String
  static var parameterSummary: some ParameterSummary { Summary("Send \(\.$text) to Windows") }

  func perform() async throws -> some IntentResult {
    guard !text.utf8.contains(0) else { throw TransferError.invalid }
    try await SharedClipboard.send(Data(text.utf8), as: .text)
    return .result()
  }
}

struct GetWindowsImage: AppIntent {
  static var title: LocalizedStringResource = "Get Windows Image"
  static var description = IntentDescription(
    "Get the paired PC’s clipboard image. Add Copy to Clipboard after this action.")
  static var authenticationPolicy: IntentAuthenticationPolicy { .requiresLocalDeviceAuthentication }

  func perform() async throws -> some IntentResult & ReturnsValue<IntentFile> {
    let data = try await SharedClipboard.get(.png)
    try Clipboard.checkImage(data, requirePNG: true)
    return .result(value: IntentFile(data: data, filename: "Clipboard.png", type: .png))
  }
}

struct SendWindowsImage: AppIntent {
  static var title: LocalizedStringResource = "Send Image to Windows"
  static var description = IntentDescription("Replace the paired PC’s clipboard with an image.")
  static var authenticationPolicy: IntentAuthenticationPolicy { .requiresLocalDeviceAuthentication }

  @Parameter(title: "Image", supportedTypeIdentifiers: ["public.image"]) var image: IntentFile
  static var parameterSummary: some ParameterSummary { Summary("Send \(\.$image) to Windows") }

  func perform() async throws -> some IntentResult {
    try await SharedClipboard.send(Clipboard.png(image.data), as: .png)
    return .result()
  }
}
