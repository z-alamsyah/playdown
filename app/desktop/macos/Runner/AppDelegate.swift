import Cocoa
import FlutterMacOS

/// Windows of 4 bytes a pixel. Flutter takes 8 on Apple silicon, for colours
/// this app has none of, and keeps up to three pictures of each window. There is
/// no setting for it (3.50.4): this answers in the place of the engine's own.
private class PlainColours: FlutterDartProject {
  @objc func enableWideGamut() -> Bool { false }

  /// Where a line and a word end, for all text. Flutter looks for it beside the
  /// code of this class, which is the app and not Flutter: without this every
  /// new line is a space, and lines break in the middle of words.
  @objc(ICUDataPath) func icuDataPath() -> String? {
    Bundle(for: FlutterDartProject.self).path(forResource: "icudtl.dat", ofType: nil)
  }
}

/// One Flutter engine; Dart makes the windows (lib/shell/windows.dart).
@main
class AppDelegate: FlutterAppDelegate {
  /// `Playdown --version`, as the Playdown before 2.0 answers it: its updater and
  /// the release ask the new one. Before there is an app, so nothing is shown.
  static func main() {
    if CommandLine.arguments.count == 2, ["--version", "-V", "-v"].contains(CommandLine.arguments[1]) {
      print("playdown \(Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String ?? "?")")
      exit(0)
    }
    exit(NSApplicationMain(CommandLine.argc, CommandLine.unsafeArgv))
  }

  private var engine: FlutterEngine?
  private var channel: FlutterMethodChannel?
  private var styles: [WindowStyle] = []
  private let services = Services()
  private var recorder: Recorder?

  override func applicationSupportsSecureRestorableState(_ app: NSApplication) -> Bool { true }

  // Closing the last window quits, but Dart asks first and then quits itself (requestClose).
  override func applicationShouldTerminateAfterLastWindowClosed(_ sender: NSApplication) -> Bool { false }

  override func applicationWillFinishLaunching(_ notification: Notification) {
    unsetenv("MallocSpaceEfficient")
    // macOS adds these to the Edit menu again each time the menus are rebuilt.
    UserDefaults.standard.register(defaults: [
      "NSDisabledDictationMenuItem": true, "NSDisabledCharacterPaletteMenuItem": true,
    ])
  }

  override func applicationDidFinishLaunching(_ notification: Notification) {
    let e = FlutterEngine(name: "project", project: PlainColours())
    engine = e
    RegisterGeneratedPlugins(registry: e)
    let ch = FlutterMethodChannel(name: "playdown/window", binaryMessenger: e.binaryMessenger)
    ch.setMethodCallHandler { [weak self] call, result in self?.handle(call, result) }
    channel = ch
    services.onNotified = { [weak self] id in self?.channel?.invokeMethod("notified", arguments: ["id": id]) }
    // From the icon in the menu bar (macos/MenuBar), while this is open.
    DistributedNotificationCenter.default().addObserver(
      self, selector: #selector(asked), name: .init("app.playdown.open " + Bundle.main.bundleURL.resolvingSymlinksInPath().path),
      object: nil, suspensionBehavior: .deliverImmediately)
    services.start()
    recorder = Recorder(e.binaryMessenger)
    e.run(withEntrypoint: nil)
  }

  @objc private func asked(_ notification: Notification) {
    if let id = notification.object as? String { channel?.invokeMethod("notified", arguments: ["id": id]) }
  }

  /// Folders to open: `playdown .`, or dropped on the icon. They can come before
  /// Dart listens, which then asks for them.
  private var toOpen: [String]? = []

  override func application(_ application: NSApplication, open urls: [URL]) {
    let paths = urls.filter { $0.isFileURL }.map { $0.path }
    if toOpen == nil {
      channel?.invokeMethod("open", arguments: ["paths": paths])
    } else {
      toOpen! += paths
    }
  }

  // A click on the Dock icon brings back a window that is not on the screen.
  override func applicationShouldHandleReopen(_ sender: NSApplication, hasVisibleWindows: Bool) -> Bool {
    if !hasVisibleWindows { styles.compactMap { $0.window }.forEach { $0.makeKeyAndOrderFront(nil) } }
    return true
  }

  /// A window without a place of its own: in the middle of the screen in use,
  /// and never larger than that. Flutter's own place can be above the screen.
  private func center(_ window: NSWindow) {
    guard let screen = (NSScreen.main ?? NSScreen.screens.first)?.visibleFrame else { return }
    let size = NSSize(width: min(window.frame.width, screen.width), height: min(window.frame.height, screen.height))
    var at = NSPoint(x: screen.midX - size.width / 2, y: screen.midY - size.height / 2)
    // Not exactly over another one.
    while at.y - 24 >= screen.minY, at.x + 24 + size.width <= screen.maxX,
      styles.contains(where: { $0.window !== window && $0.window?.frame.origin == at })
    { at = NSPoint(x: at.x + 24, y: at.y - 24) }
    window.setFrame(NSRect(origin: at, size: size), display: false)
  }

  /// Flutter shows a window after its first frame, and that can fail to come.
  private func show(_ window: NSWindow) {
    DispatchQueue.main.asyncAfter(deadline: .now() + 1) { [weak window] in
      guard let window = window, !window.isVisible, !window.isMiniaturized else { return }
      window.makeKeyAndOrderFront(nil)
    }
  }

  /// The icon in the menu bar (macos/MenuBar). Started by macOS and not by this
  /// app, so it stays when this one is killed; a second one ends by itself.
  private func menuBar(_ args: [String], done: @escaping () -> Void) {
    let app = Bundle.main.bundleURL.appendingPathComponent("Contents/Helpers/PlaydownMenuBar.app")
    let how = NSWorkspace.OpenConfiguration()
    how.arguments = args
    how.environment = ProcessInfo.processInfo.environment.filter {
      $0.key.hasPrefix("PLAYDOWN_") && $0.key != "PLAYDOWN_OPEN"
    }
    how.activates = false
    how.addsToRecentItems = false
    how.createsNewApplicationInstance = true
    NSWorkspace.shared.openApplication(at: app, configuration: how) { _, error in
      if let error = error { NSLog("menu bar: %@", error.localizedDescription) }
      DispatchQueue.main.async(execute: done)
    }
  }

  private func handle(_ call: FlutterMethodCall, _ result: @escaping FlutterResult) {
    let args = call.arguments as? [String: Any] ?? [:]
    switch call.method {
    case "toOpen":
      let paths = toOpen ?? []
      toOpen = nil
      return result(paths)
    case "reveal": return result(services.reveal(args["path"] as? String ?? ""))
    case "openFile": return result(services.open(args["path"] as? String ?? ""))
    case "pasted": return result(services.pasted())
    case "pickFiles": return services.pickFiles(limit: args["limit"] as? Int ?? 1) { result($0) }
    case "pickFolder": return services.pickFolder { result($0) }
    case "menuBar": return menuBar(args["args"] as? [String] ?? []) { result(nil) }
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
          || text == "x-apple.systempreferences:com.apple.preference.security?Privacy_FilesAndFolders"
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
        if !window.setFrameUsingName(name) { center(window) }
        window.setFrameAutosaveName(name)
      } else {
        center(window)
      }
      show(window)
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
