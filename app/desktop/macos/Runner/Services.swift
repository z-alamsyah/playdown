import Cocoa
import FlutterMacOS
import UniformTypeIdentifiers
import UserNotifications

/// What the app asks of the Mac: Finder, the clipboard, notifications.
class Services: NSObject, UNUserNotificationCenterDelegate {
  /// A notification was clicked; its id.
  var onNotified: ((String) -> Void)?

  func start() { UNUserNotificationCenter.current().delegate = self }

  // MARK: files

  private func url(_ path: String) -> URL? {
    let full = (path as NSString).expandingTildeInPath
    return FileManager.default.fileExists(atPath: full) ? URL(fileURLWithPath: full) : nil
  }

  /// False: there is no such file on this disk.
  func reveal(_ path: String) -> Bool {
    guard let url = url(path) else { return false }
    NSWorkspace.shared.activateFileViewerSelecting([url])
    return true
  }

  /// In the app the Mac uses for it. What would run as a program is only shown
  /// in Finder.
  func open(_ path: String) -> Bool {
    guard let url = url(path) else { return false }
    let type = (try? url.resourceValues(forKeys: [.contentTypeKey]))?.contentType
    let isProgram = [UTType.executable, .application, .script, .applicationBundle, .bundle, .package]
      .contains { type?.conforms(to: $0) ?? true }
    let runs = ["command", "tool", "terminal", "workflow", "app", "pkg", "mpkg", "scpt", "jar", "webloc", "inetloc", "fileloc"]
    if isProgram || runs.contains(url.pathExtension.lowercased()) || FileManager.default.isExecutableFile(atPath: url.path) {
      return reveal(path)
    }
    return NSWorkspace.shared.open(url)
  }

  // MARK: the clipboard

  /// Pictures and files on the clipboard; nil when it is text.
  func pasted(_ board: NSPasteboard = .general) -> [String: Any]? {
    let files =
      board.readObjects(forClasses: [NSURL.self], options: [.urlReadingFileURLsOnly: true]) as? [URL] ?? []
    if !files.isEmpty { return Self.sorted(files) }
    // Copied from a page or a document it is text, also when a picture of it lies there.
    let text = board.string(forType: .string)?.trimmingCharacters(in: .whitespacesAndNewlines) ?? ""
    let onlyAddress = !text.contains(where: { $0.isWhitespace }) && URL(string: text)?.scheme?.hasPrefix("http") ?? false
    guard text.isEmpty || onlyAddress, board.canReadObject(forClasses: [NSImage.self], options: nil),
      let image = NSImage(pasteboard: board), let picture = Self.picture(image, "picture.png")
    else { return nil }
    return ["pictures": [picture], "paths": [String]()]
  }

  /// Pictures with their content, the others as paths.
  private static func sorted(_ files: [URL]) -> [String: Any] {
    var pictures: [[String: Any]] = [], paths: [String] = []
    for file in files {
      if UTType(filenameExtension: file.pathExtension)?.conforms(to: .image) ?? false,
        let image = NSImage(contentsOf: file), let picture = picture(image, file.lastPathComponent)
      {
        pictures.append(picture)
      } else {
        paths.append(file.path)
      }
    }
    return ["pictures": pictures, "paths": paths]
  }

  /// The Mac's own window to pick files; nil when it was cancelled.
  func pickFiles(limit: Int, _ done: @escaping ([String: Any]?) -> Void) {
    let panel = NSOpenPanel()
    panel.canChooseFiles = true
    panel.canChooseDirectories = false
    panel.allowsMultipleSelection = limit > 1
    panel.prompt = "Add"
    show(panel) { done($0 ? Self.sorted(Array(panel.urls.prefix(limit))) : nil) }
  }

  func pickFolder(_ done: @escaping (String?) -> Void) {
    let panel = NSOpenPanel()
    panel.canChooseFiles = false
    panel.canChooseDirectories = true
    panel.canCreateDirectories = true
    show(panel) { done($0 ? panel.url?.path : nil) }
  }

  /// Over the window in front. One at a time: a second one is cancelled at once.
  private func show(_ panel: NSOpenPanel, _ done: @escaping (Bool) -> Void) {
    guard !picking else { return done(false) }
    picking = true
    let picked = { [weak self] (answer: NSApplication.ModalResponse) in
      self?.picking = false
      done(answer == .OK)
    }
    if let window = NSApp.keyWindow {
      panel.beginSheetModal(for: window, completionHandler: picked)
    } else {
      panel.begin(completionHandler: picked)
    }
  }
  private var picking = false

  /// At most 1600 pixels a side, as the phone sends them.
  private static func picture(_ image: NSImage, _ name: String) -> [String: Any]? {
    guard let cg = image.cgImage(forProposedRect: nil, context: nil, hints: nil) else { return nil }
    let scale = min(1, 1600 / CGFloat(max(cg.width, cg.height)))
    let w = max(1, Int(CGFloat(cg.width) * scale)), h = max(1, Int(CGFloat(cg.height) * scale))
    guard
      let to = CGContext(
        data: nil, width: w, height: h, bitsPerComponent: 8, bytesPerRow: 0, space: CGColorSpace(name: CGColorSpace.sRGB)!,
        bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)
    else { return nil }
    to.interpolationQuality = .high
    to.draw(cg, in: CGRect(x: 0, y: 0, width: w, height: h))
    guard let small = to.makeImage() else { return nil }
    let rep = NSBitmapImageRep(cgImage: small), stem = (name as NSString).deletingPathExtension
    if let png = rep.representation(using: .png, properties: [:]), png.count < 3_000_000 {
      return ["name": stem + ".png", "bytes": FlutterStandardTypedData(bytes: png)]
    }
    guard let jpg = rep.representation(using: .jpeg, properties: [.compressionFactor: 0.85]) else { return nil }
    return ["name": stem + ".jpg", "bytes": FlutterStandardTypedData(bytes: jpg)]
  }

  // MARK: notifications

  /// [front]: what it is about is in front in the app, so it says nothing
  /// while the app is.
  func notify(id: String, title: String, body: String, front: Bool) {
    if front && NSApp.isActive { return }
    let center = UNUserNotificationCenter.current()
    // The Mac asks the person only the first time.
    center.requestAuthorization(options: [.alert, .sound]) { allowed, _ in
      guard allowed else { return }
      let content = UNMutableNotificationContent()
      content.title = title
      content.body = body
      content.sound = .default
      // One for each session: the newest takes the place of the one before.
      center.add(UNNotificationRequest(identifier: id, content: content, trigger: nil))
    }
  }

  func userNotificationCenter(
    _ center: UNUserNotificationCenter, willPresent notification: UNNotification,
    withCompletionHandler done: @escaping (UNNotificationPresentationOptions) -> Void
  ) { done([.banner, .sound]) }

  func userNotificationCenter(
    _ center: UNUserNotificationCenter, didReceive response: UNNotificationResponse,
    withCompletionHandler done: @escaping () -> Void
  ) {
    let id = response.notification.request.identifier
    DispatchQueue.main.async { self.onNotified?(id) }
    done()
  }
}
