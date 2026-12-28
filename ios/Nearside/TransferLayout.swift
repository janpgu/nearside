#if canImport(CoreGraphics)
  import CoreGraphics
#else
  import Foundation
#endif

enum TransferLayout: Equatable {
  case stack
  case panes(receive: CGRect, send: CGRect)

  static func resolve(size: CGSize, fold: CGRect?, accessibility: Bool) -> Self {
    let bounds = CGRect(origin: .zero, size: size)
    if let fold, fold.intersects(bounds) {
      // The visible window and the fold need not have the same midpoint.
      if fold.height > fold.width {
        let trailing = size.width - fold.maxX
        if min(fold.minX, trailing) >= 160 {
          return .panes(
            receive: bounds.divided(atDistance: fold.minX, from: .minXEdge).slice,
            send: bounds.divided(atDistance: trailing, from: .maxXEdge).slice)
        }
      } else {
        let bottom = size.height - fold.maxY
        if min(fold.minY, bottom) >= 100 {
          return .panes(
            receive: bounds.divided(atDistance: fold.minY, from: .minYEdge).slice,
            send: bounds.divided(atDistance: bottom, from: .maxYEdge).slice)
        }
      }
    }
    guard !accessibility, size.width >= 560 else { return .stack }
    let halves = bounds.divided(atDistance: size.width / 2, from: .minXEdge)
    return .panes(receive: halves.slice, send: halves.remainder)
  }
}
