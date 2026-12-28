import ImageIO
import SwiftUI
import UniformTypeIdentifiers

struct SharedFile: Identifiable, Transferable {
  let url: URL
  var id: URL { url }
  static let root = FileManager.default.temporaryDirectory.appendingPathComponent(
    "Nearside", isDirectory: true)

  static func location(_ name: String) throws -> SharedFile {
    try Item(kind: .file, size: 1, name: name).validate()
    let folder = root.appendingPathComponent(UUID().uuidString, isDirectory: true)
    try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
    return SharedFile(url: folder.appendingPathComponent(name))
  }

  func remove() { try? FileManager.default.removeItem(at: url.deletingLastPathComponent()) }

  static func metadata(_ url: URL) throws -> Item {
    let info = try url.resourceValues(forKeys: [
      .fileSizeKey, .isRegularFileKey, .isSymbolicLinkKey,
    ])
    guard info.isRegularFile == true, info.isSymbolicLink != true, let size = info.fileSize else {
      throw TransferError.invalid
    }
    let item = Item(kind: .file, size: size, name: url.lastPathComponent)
    try item.validate()
    return item
  }

  private static func copy(_ url: URL) throws -> SharedFile {
    _ = try metadata(url)
    let file = try location(url.lastPathComponent)
    do {
      try FileManager.default.copyItem(at: url, to: file.url)
      return file
    } catch {
      file.remove()
      throw error
    }
  }

  static var transferRepresentation: some TransferRepresentation {
    FileRepresentation(importedContentType: .movie) { try copy($0.file) }
    FileRepresentation(importedContentType: .image) { try copy($0.file) }
  }
}

struct ExportSheet: UIViewControllerRepresentable {
  let file: SharedFile
  func makeUIViewController(context: Context) -> UIActivityViewController {
    UIActivityViewController(activityItems: [file.url], applicationActivities: nil)
  }
  func updateUIViewController(_ controller: UIActivityViewController, context: Context) {}
}

enum Clipboard {
  static func checkImage(_ data: Data, requirePNG: Bool) throws {
    guard let source = CGImageSourceCreateWithData(data as CFData, nil),
      !requirePNG || CGImageSourceGetType(source) as String? == UTType.png.identifier,
      let info = CGImageSourceCopyPropertiesAtIndex(source, 0, nil) as? [CFString: Any],
      let width = info[kCGImagePropertyPixelWidth] as? Int,
      let height = info[kCGImagePropertyPixelHeight] as? Int,
      (1...8192).contains(width), (1...8192).contains(height), width * height <= 16_777_216
    else { throw TransferError.unsupported }
  }

  static func readPaste(_ provider: NSItemProvider) async throws -> (Item.Kind, Data) {
    if let type = provider.registeredTypeIdentifiers.first(where: {
      UTType($0)?.conforms(to: .image) == true
    }) {
      let bytes: Data = try await withCheckedThrowingContinuation { continuation in
        provider.loadDataRepresentation(forTypeIdentifier: type) { data, _ in
          if let data {
            continuation.resume(returning: data)
          } else {
            continuation.resume(throwing: TransferError.unsupported)
          }
        }
      }
      try checkImage(bytes, requirePNG: false)
      guard let png = UIImage(data: bytes)?.pngData() else { throw TransferError.unsupported }
      return (.png, png)
    }
    let text: String = try await withCheckedThrowingContinuation { continuation in
      provider.loadObject(ofClass: NSString.self) { value, _ in
        if let string = value as? String {
          continuation.resume(returning: string)
        } else {
          continuation.resume(throwing: TransferError.unsupported)
        }
      }
    }
    guard !text.utf8.contains(0) else { throw TransferError.invalid }
    return (.text, Data(text.utf8))
  }

  @MainActor static func write(_ item: Item, data: Data) throws {
    let value: [String: Any]
    switch item.kind {
    case .text:
      guard let string = String(data: data, encoding: .utf8), !data.contains(0) else {
        throw TransferError.invalid
      }
      value = [UTType.utf8PlainText.identifier: string]
    case .png:
      try checkImage(data, requirePNG: true)
      value = [UTType.png.identifier: data]
    case .file: throw TransferError.invalid
    }
    UIPasteboard.general.setItems([value], options: [.localOnly: true])
  }
}
