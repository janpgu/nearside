import Foundation

enum TransferLayout {
  static func sideBySide(width: CGFloat, regular: Bool, accessibility: Bool) -> Bool {
    // Two 256-point cards plus the gap and outer padding.
    regular && !accessibility && width >= 560
  }
}
