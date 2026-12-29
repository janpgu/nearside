import ImageIO
import SwiftUI
import UniformTypeIdentifiers

extension SharedFile: Transferable {
  static func prepare(_ url: URL) async throws -> SharedFile {
    let access = url.startAccessingSecurityScopedResource()
    defer { if access { url.stopAccessingSecurityScopedResource() } }

    var error: NSError?
    var result: Result<SharedFile, Error>?
    NSFileCoordinator().coordinate(readingItemAt: url, error: &error) { source in
      result = Result { try copy(source) }
    }
    if let error { throw error }
    guard let result else { throw TransferError.file }
    return try result.get()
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

  static func png(_ bytes: Data) throws -> Data {
    try checkImage(bytes, requirePNG: false)
    guard let png = UIImage(data: bytes)?.pngData() else { throw TransferError.unsupported }
    return png
  }

  static func text(_ data: Data) throws -> String {
    guard let string = String(data: data, encoding: .utf8), !data.contains(0) else {
      throw TransferError.invalid
    }
    return string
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
      return (.png, try png(bytes))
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
      value = [UTType.utf8PlainText.identifier: try text(data)]
    case .png:
      try checkImage(data, requirePNG: true)
      value = [UTType.png.identifier: data]
    case .file: throw TransferError.invalid
    }
    UIPasteboard.general.setItems([value], options: [.localOnly: true])
  }
}
