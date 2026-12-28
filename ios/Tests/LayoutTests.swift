import Foundation

@main
struct LayoutTests {
  static func main() {
    // Representative available space, independent of hardware identifiers or hinge angles.
    let transitions: [(String, CGFloat, Bool, Bool, Bool)] = [
      ("outer portrait", 350, false, false, false),
      ("outer landscape", 620, false, false, false),
      ("inner landscape", 820, true, false, true),
      ("inner portrait", 590, true, false, true),
      ("partially open, constrained width", 500, true, false, false),
      ("partially open, wide", 700, true, false, true),
      ("accessibility text", 820, true, true, false),
      ("split window", 400, false, false, false),
      ("folded again", 350, false, false, false),
    ]
    for (name, width, regular, accessible, expected) in transitions {
      precondition(
        TransferLayout.sideBySide(width: width, regular: regular, accessibility: accessible)
          == expected, name)
    }
    print("Transfer layout tests passed")
  }
}
