import UIKit
import XCTest

final class TransferUITests: XCTestCase {
  @MainActor
  func testFreshLaunchOffersPairing() {
    let app = XCUIApplication()
    app.launch()
    XCTAssertTrue(app.buttons["Scan pairing code"].waitForExistence(timeout: 15))
    XCTAssertFalse(app.buttons["Files"].exists)
  }

  @MainActor
  func testReceiveAndPCSettings() {
    continueAfterFailure = false
    let app = XCUIApplication()
    app.launchEnvironment["NEARSIDE_UI_TEST"] = "waiting"
    app.launch()
    let receive = app.buttons["Receive manually"]
    XCTAssertTrue(receive.waitForExistence(timeout: 15))
    receive.tap()
    XCTAssertTrue(
      app.staticTexts["Enter the private IPv4 address shown in Transfers on your PC."]
        .waitForExistence(
          timeout: 5))
    app.buttons["Paired PC settings"].tap()
    let address = app.textFields["PC address"]
    XCTAssertTrue(address.waitForExistence(timeout: 5))
    XCTAssertFalse(app.buttons["Done"].isEnabled)
    app.buttons["Cancel"].tap()
    XCTAssertTrue(receive.waitForExistence(timeout: 5))
    XCTAssertTrue(app.buttons["Files"].isEnabled)
  }

  @MainActor
  func testUnsupportedOfferIsExplained() {
    let app = XCUIApplication()
    app.launchEnvironment["NEARSIDE_UI_TEST"] = "unsupported"
    app.launch()
    XCTAssertTrue(app.staticTexts["Can’t receive this item"].waitForExistence(timeout: 15))
    XCTAssertFalse(app.buttons["Files"].isEnabled)
    XCTAssertTrue(app.buttons["Paired PC settings"].isEnabled)
  }

  @MainActor
  func testPendingClipboardSurvivesRotation() {
    continueAfterFailure = false
    let app = XCUIApplication()
    app.launchEnvironment["NEARSIDE_UI_TEST"] = "incoming"
    app.launch()
    let copy = app.buttons["Copy to clipboard"]
    let files = app.buttons["Files"]
    XCTAssertTrue(copy.waitForExistence(timeout: 15))
    defer { XCUIDevice.shared.orientation = .portrait }
    for orientation in [UIDeviceOrientation.portrait, .landscapeLeft] {
      XCUIDevice.shared.orientation = orientation
      XCTAssertTrue(files.waitForExistence(timeout: 5))
      XCTAssertTrue(copy.isEnabled)
      XCTAssertTrue(copy.isHittable)
      XCTAssertFalse(files.isEnabled)
      XCTAssertFalse(copy.frame.intersects(files.frame))
      XCTAssertTrue(app.frame.contains(copy.frame))
      let shot = XCTAttachment(screenshot: app.screenshot())
      shot.name = "Clipboard offer · " + String(orientation.rawValue)
      shot.lifetime = .keepAlways
      add(shot)
    }
  }
}
