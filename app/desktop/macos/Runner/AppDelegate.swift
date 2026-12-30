import Cocoa
import FlutterMacOS

/// One Flutter engine; Dart makes the windows (lib/shell/windows.dart).
@main
class AppDelegate: FlutterAppDelegate {
  private var engine: FlutterEngine?
  private var channel: FlutterMethodChannel?
  private var styles: [WindowStyle] = []
  private let services = Services()

  override func applicationSupportsSecureRestorableState(_ app: NSApplication) -> Bool { true }

  // Closing the last window quits, but Dart asks first and then quits itself (requestClose).
  override func applicationShouldTerminateAfterLastWindowClosed(_ sender: NSApplication) -> Bool { false }

  override func applicationWillFinishLaunching(_ notification: Notification) {
    // macOS adds these to the Edit menu again each time the menus are rebuilt.
    UserDefaults.standard.register(defaults: [
      "NSDisabledDictationMenuItem": true, "NSDisabledCharacterPaletteMenuItem": true,
    ])
  }

  override func applicationDidFinishLaunching(_ notification: Notification) {
    let e = FlutterEngine(name: "project", project: nil)
    engine = e
    RegisterGeneratedPlugins(registry: e)
    let ch = FlutterMethodChannel(name: "playdown/window", binaryMessenger: e.binaryMessenger)
    ch.setMethodCallHandler { [weak self] call, result in self?.handle(call, result) }
    channel = ch
    services.onNotified = { [weak self] id in self?.channel?.invokeMethod("notified", arguments: ["id": id]) }
    services.start()
    e.run(withEntrypoint: nil)
  }

  private func handle(_ call: FlutterMethodCall, _ result: @escaping FlutterResult) {
    let args = call.arguments as? [String: Any] ?? [:]
    switch call.method {
    case "reveal": return result(services.reveal(args["path"] as? String ?? ""))
    case "openFile": return result(services.open(args["path"] as? String ?? ""))
    case "pasted": return result(services.pasted())
    case "notify":
      services.notify(
        id: args["id"] as? String ?? "", title: args["title"] as? String ?? "", body: args["body"] as? String ?? "",
        front: args["front"] as? Bool ?? false)
      return result(nil)
    case "forgetFrame":
      NSWindow.removeFrame(usingName: args["name"] as? String ?? "")
      return result(nil)
    default: break
    }
    if call.method == "openUrl" {
      // Only web addresses: the text comes from chats and terminals.
      guard let text = args["url"] as? String, let url = URL(string: text),
        ["http", "https", "mailto"].contains(url.scheme?.lowercased() ?? "")
      else { return result(false) }
      return result(NSWorkspace.shared.open(url))
    }
    // The address may be of a window that has just closed: look it up, never follow it.
    guard let address = args["window"] as? Int,
      let window = NSApp.windows.first(where: { Int(bitPattern: Unmanaged.passUnretained($0).toOpaque()) == address })
    else { return result(nil) }
    switch call.method {
    case "style":
      styles.removeAll { $0.window == nil }
      styles.append(WindowStyle(window, bar: args["bar"] as? CGFloat ?? 40, left: args["lights"] as? CGFloat ?? 13))
      DropView.over(window).onDrop = { [weak self] paths, at in
        self?.channel?.invokeMethod("dropped", arguments: ["window": address, "paths": paths, "x": at.x, "y": at.y])
      }
      // macOS keeps the size and the place of a window under this name.
      if let name = args["name"] as? String {
        window.setFrameUsingName(name)
        window.setFrameAutosaveName(name)
      }
      result(nil)
    case "drag":
      if let event = NSApp.currentEvent { window.performDrag(with: event) }
      result(nil)
    case "zoom":
      window.performZoom(nil)
      result(nil)
    default: result(FlutterMethodNotImplemented)
    }
  }
}
