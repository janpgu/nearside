#if canImport(CoreGraphics)
  import CoreGraphics
#else
  import Foundation
#endif

@main
struct LayoutTests {
  static func main() {
    func layout(_ w: CGFloat, _ h: CGFloat, _ fold: CGRect? = nil, large: Bool = false)
      -> TransferLayout
    {
      TransferLayout.resolve(size: CGSize(width: w, height: h), fold: fold, accessibility: large)
    }
    precondition(layout(350, 630) == .stack)
    precondition(layout(400, 460) == .stack)
    precondition(layout(820, 560, large: true) == .stack)
    for (width, height) in [(620, 280), (820, 570), (590, 790)] {
      guard case .panes(let left, let right) = layout(CGFloat(width), CGFloat(height)) else {
        fatalError("Expected two panes")
      }
      precondition(left.width == right.width && left.maxX == right.minX)
    }
    let book = CGRect(x: 350, y: -50, width: 38, height: 640)
    let table = CGRect(x: 0, y: 242, width: 800, height: 28)
    for large in [false, true] {
      guard case .panes(let left, let right) = layout(785, 540, book, large: large),
        case .panes(let top, let bottom) = layout(780, 530, table, large: large)
      else { fatalError("Missing fold") }
      precondition(left.maxX == book.minX && right.minX == book.maxX && right.maxX == 785)
      precondition(top.maxY == table.minY && bottom.minY == table.maxY && bottom.maxY == 530)
      precondition(top.intersection(table).isEmpty && right.intersection(book).isEmpty)
    }
    precondition(layout(380, 600, book) == .stack)
    precondition(layout(350, 630, table.offsetBy(dx: 800, dy: 0)) == .stack)
    print("Transfer layout tests passed")
  }
}
