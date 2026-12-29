import Foundation

struct SharedFile: Identifiable {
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

  private static func inspect(_ url: URL) throws -> (item: Item, info: URLResourceValues) {
    var source = url
    source.removeAllCachedResourceValues()
    let info = try source.resourceValues(forKeys: [
      .fileSizeKey, .isRegularFileKey, .isSymbolicLinkKey, .generationIdentifierKey,
    ])
    guard info.isRegularFile == true, info.isSymbolicLink != true, let size = info.fileSize else {
      throw TransferError.invalid
    }
    let item = Item(kind: .file, size: size, name: url.lastPathComponent)
    try item.validate()
    return (item, info)
  }

  var item: Item { get throws { try Self.inspect(url).item } }

  static func copy(_ url: URL) throws -> SharedFile {
    let before = try inspect(url)
    let file = try location(url.lastPathComponent)
    do {
      try FileManager.default.copyItem(at: url, to: file.url)
      let after = try inspect(url)
      guard try file.item.size == before.item.size, after.item.size == before.item.size
      else { throw TransferError.changed }
      // Some providers don't expose a generation identifier.
      if let generation = before.info.generationIdentifier,
        !generation.isEqual(after.info.generationIdentifier)
      {
        throw TransferError.changed
      }
      return file
    } catch {
      file.remove()
      throw error
    }
  }
}
