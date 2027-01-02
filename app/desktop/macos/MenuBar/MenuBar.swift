// The icon in the menu bar: what is left of Playdown when its windows are
// closed or the app was killed. A program of its own, as the app's memory is
// given back then. It holds nothing: it ends when the engine is stopped, and
// when "Keep running after quitting" is switched off. When the engine crashed it
// stays, says so, and can start it again; by itself it never does.
//
// Its menu says what is going on here: the sessions, and what Status.swift has.
// While the app is closed it also tells what the app would: that an agent needs
// an answer or is done, and writes down what Playdown uses.

import Cocoa
import UserNotifications

final class MenuBar: NSObject, NSApplicationDelegate, NSMenuDelegate, UNUserNotificationCenterDelegate {
  /// Nil: this engine has an icon. [settings]: the file of the app's.
  /// [options]: `--login`, the engine is only just being started; and `--was=`,
  /// from the one that this takes over from.
  init?(_ socket: String, settings: String?, options: [String]) {
    // The lock goes with the process, however it ends.
    let file = NSTemporaryDirectory() + "playdown-menubar" + socket.replacingOccurrences(of: "/", with: "-") + ".lock"
    lock = Darwin.open(file, O_CREAT | O_RDWR | O_EXLOCK | O_NONBLOCK | O_CLOEXEC, 0o600)
    guard lock >= 0 else { return nil }
    self.socket = socket
    self.settings = settings
    atLogin = options.contains("--login")
    patience = atLogin ? 120 : 10
    if let said = options.first(where: { $0.hasPrefix("--was=") })?.dropFirst(6) {
      was = (try? JSONDecoder().decode([String: String].self, from: Data(said.utf8))) ?? [:]
    }
  }

  private let lock: Int32
  private let socket: String
  private let settings: String?
  private let atLogin: Bool
  /// Seconds without an engine before it counts as crashed.
  private var patience: Int
  /// The status of each session, to see it change.
  private var was: [String: String] = [:]
  private let wire = Wire()
  private var usage: Usage?
  private var item: NSStatusItem?
  private var node: String?
  private var sessions = 0, working = 0, asking = 0
  private var missed = 0
  /// It was there, or had to come at login, and is not; and it is being started.
  private var crashed = false, starting = false
  /// Its menu was opened, and is open now.
  private var opened = false, isOpen = false
  private var next: DispatchWorkItem?
  private var asked: [Int: (_ result: Any?, _ error: String?) -> Void] = [:]
  private var asks = 0
  private lazy var status = Status(
    ask: { [weak self] in self?.ask($0, $1, $2) }, open: { [weak self] in self?.openApp("device:" + $0) },
    failed: { [weak self] in self?.say($0, $1) })

  func applicationDidFinishLaunching(_ notification: Notification) {
    wire.onMessage = { [weak self] in self?.hear($0) }
    wire.onClosed = { [weak self] in self?.again() }
    UNUserNotificationCenter.current().delegate = self
    connect()
    guard let settings = settings else { return }
    let version = Bundle(url: Self.app)?.infoDictionary?["CFBundleShortVersionString"] as? String
    usage = Usage(
      beside: settings, engine: { [weak self] in self?.wire.peer }, appIsOpen: { [weak self] in self?.appIsOpen ?? true },
      version: version ?? "", everyMinute: { [weak self] in self?.renew() })
  }

  // MARK: its memory

  /// macOS takes some 8 MB for the first menu that a program opens, and has them
  /// back only when that ends. So after it another one takes the place of this.
  /// While nobody is at the Mac, as the icon may move in the menu bar then.
  private func renew() {
    let away = CGEventSource.secondsSinceLastEventType(.combinedSessionState, eventType: CGEventType(rawValue: ~0)!)
    guard opened, !isOpen, away > 60, wire.peer != nil, asked.isEmpty, NSApp.modalWindow == nil else { return }
    handOver()
  }

  func handOver() {
    let how = NSWorkspace.OpenConfiguration()
    let was = (try? JSONEncoder().encode(self.was)).map { String(decoding: $0, as: UTF8.self) }
    how.arguments = [socket] + (settings.map { [$0] } ?? []) + ["--was=" + (was ?? "")]
    how.environment = ProcessInfo.processInfo.environment.filter { $0.key.hasPrefix("PLAYDOWN_") }
    how.activates = false
    how.addsToRecentItems = false
    how.createsNewApplicationInstance = true
    flock(lock, LOCK_UN)
    NSWorkspace.shared.openApplication(at: Bundle.main.bundleURL, configuration: how) { [lock] _, error in
      DispatchQueue.main.async {
        // It stays when the other did not start, unless the app started one.
        if error == nil || flock(lock, LOCK_EX | LOCK_NB) != 0 { NSApp.terminate(nil) }
      }
    }
  }

  // MARK: the engine

  private func connect() {
    next?.cancel()
    next = nil
    guard wire.peer == nil else { return }
    if !wire.connect(socket) { again() }
  }

  /// The connection broke without a goodbye. An engine that crashed is started
  /// again by the app, when that is open; else the icon says it.
  private func again() {
    asked = [:]
    missed += 1
    if missed > patience, !crashed {
      // It never was there, or Playdown was removed: nothing to show.
      guard item != nil || atLogin, FileManager.default.isExecutableFile(atPath: engine) else {
        return NSApp.terminate(nil)
      }
      crashed = true
      was = [:]
      (sessions, working, asking) = (0, 0, 0)
      item == nil ? show() : count()
    }
    let then = DispatchWorkItem { [weak self] in self?.connect() }
    next = then
    DispatchQueue.main.asyncAfter(deadline: .now() + (crashed ? 5 : 1), execute: then)
  }

  private var engine: String {
    let named = ProcessInfo.processInfo.environment["PLAYDOWN_ENGINE_BIN"] ?? ""
    return named.isEmpty ? Self.app.appendingPathComponent("Contents/MacOS/playdown-engine").path : named
  }

  /// As the app does it. It stays when it was to keep running, else it ends
  /// after a minute without the app.
  @objc private func startEngine() {
    starting = true
    let p = Process(), said = NSTemporaryDirectory() + "playdown-menubar-\(getpid()).txt"
    FileManager.default.createFile(atPath: said, contents: nil)
    p.executableURL = URL(fileURLWithPath: engine)
    p.arguments = ["start", "--hold"]
    p.environment = ProcessInfo.processInfo.environment.merging(
      ["PLAYDOWN_ENGINE_HOME": (socket as NSString).deletingLastPathComponent]
    ) { $1 }
    p.standardOutput = FileHandle.nullDevice
    p.standardError = FileHandle(forWritingAtPath: said)
    let done = { [weak self] (trouble: String?) in
      let words = (try? String(contentsOfFile: said, encoding: .utf8)) ?? ""
      try? FileManager.default.removeItem(atPath: said)
      guard let self = self else { return }
      self.starting = false
      self.connect()
      guard let trouble = trouble else { return }
      let last = words.split(separator: "\n").last.map(String.init)
      self.say("The engine did not start", last ?? trouble)
    }
    p.terminationHandler = { p in
      let code = p.terminationStatus
      DispatchQueue.main.async { done(code == 0 ? nil : "It ended with exit code \(code).") }
    }
    do { try p.run() } catch { done(error.localizedDescription) }
  }

  private func ask(
    _ cmd: String, _ args: [String: Any], _ then: @escaping (_ result: Any?, _ error: String?) -> Void
  ) {
    asks += 1
    asked[asks] = then
    wire.send(["op": "rpc", "rid": asks, "cmd": cmd, "args": args])
  }

  private func hear(_ e: [String: Any]) {
    // What other computers say comes with their `node`: they go on by themselves.
    if let of = e["node"] as? String, of != node { return }
    status.hear(e)
    switch e["ev"] as? String {
    case "hello":
      missed = 0
      patience = 10
      let engine = e["engine"] as? [String: Any]
      node = engine?["node"] as? String
      crashed = false
      item == nil ? show() : count()
      status.begin(engine?["caps"] as? [String] ?? [])
    case "sessions":
      let rows = (e["sessions"] as? [[String: Any]] ?? []).filter {
        $0["kind"] as? String == "claude-ui" || $0["agent"] as? Bool == true
      }
      tell(rows)
      sessions = rows.count
      working = rows.filter { $0["status"] as? String == "working" }.count
      asking = rows.filter { $0["status"] as? String == "blocked" }.count
      count()
    case "settings":
      if e["key"] as? String == "keep", e["value"] as? Bool == false { NSApp.terminate(nil) }
    case "engine":
      if e["stops"] as? Bool == true { NSApp.terminate(nil) }
    case "rpc_result":
      guard let rid = e["rid"] as? Int else { return }
      asked.removeValue(forKey: rid)?(e["result"], e["error"] as? String)
    default: break
    }
  }

  // MARK: notifications, while the app is closed

  /// This is in Playdown.app/Contents/Helpers.
  private static let app: URL = {
    var app = Bundle.main.bundleURL
    for _ in 0..<3 { app.deleteLastPathComponent() }
    return app
  }()

  private var appIsOpen: Bool {
    let app = Self.app.resolvingSymlinksInPath().path
    return NSWorkspace.shared.runningApplications.contains { $0.bundleURL?.resolvingSymlinksInPath().path == app }
  }

  /// Settings, "Notifications": on until switched off, as in the app.
  private func wants(_ key: String) -> Bool {
    guard let path = settings, let data = FileManager.default.contents(atPath: path),
      let all = try? JSONSerialization.jsonObject(with: data) as? [String: Any]
    else { return true }
    return all["set.notify." + key] as? Bool ?? true
  }

  private func tell(_ rows: [[String: Any]]) {
    let before = was
    was = [:]
    for row in rows {
      guard let id = row["id"] as? String, let now = row["status"] as? String else { continue }
      was[id] = now
      guard let then = before[id], then != now, now == "blocked" || now == "done" && then == "working",
        !appIsOpen, wants(now == "blocked" ? "ask" : "done")
      else { continue }
      let content = UNMutableNotificationContent()
      content.title = now == "blocked" ? "Agent needs input" : "Agent finished"
      let chat = row["kind"] as? String == "claude-ui"
      content.body =
        row["custom"] as? String ?? row["title"] as? String ?? (chat ? row["label"] as? String : nil) ?? "claude"
      content.sound = .default
      // The Mac asks the person only the first time.
      let center = UNUserNotificationCenter.current()
      center.requestAuthorization(options: [.alert, .sound]) { allowed, _ in
        guard allowed else { return }
        center.add(UNNotificationRequest(identifier: "session:mac/" + id, content: content, trigger: nil))
      }
    }
  }

  func userNotificationCenter(
    _ center: UNUserNotificationCenter, didReceive response: UNNotificationResponse,
    withCompletionHandler done: @escaping () -> Void
  ) {
    let id = response.notification.request.identifier
    DispatchQueue.main.async { self.openApp(id) }
    done()
  }

  // MARK: the icon

  private func show() {
    let it = NSStatusBar.system.statusItem(withLength: NSStatusItem.variableLength)
    it.button?.image = Self.icon
    it.button?.imagePosition = .imageLeading
    let menu = NSMenu()
    menu.delegate = self
    menu.autoenablesItems = false
    it.menu = menu
    item = it
    count()
  }

  /// The number beside the icon: how many wait for an answer. Or a warning.
  private func count() {
    if crashed {
      let sign = NSTextAttachment()
      sign.image = NSImage(systemSymbolName: "exclamationmark.triangle.fill", accessibilityDescription: nil)?
        .withSymbolConfiguration(
          .init(pointSize: 11, weight: .regular).applying(.init(paletteColors: [.black, .systemYellow])))
      let title = NSMutableAttributedString(string: " ")
      title.append(NSAttributedString(attachment: sign))
      item?.button?.attributedTitle = title
      item?.button?.setAccessibilityLabel("Playdown, the engine is not running")
      return
    }
    item?.button?.title = asking > 0 ? " \(asking)" : ""
    item?.button?.setAccessibilityLabel(asking > 0 ? "Playdown, \(asking) need you" : "Playdown")
  }

  /// The P with the play sign of the app's icon, in the colour of the menu bar.
  private static let icon: NSImage = {
    let image = NSImage(size: NSSize(width: 18, height: 18), flipped: false) { _ in
      let p = NSBezierPath()
      p.move(to: NSPoint(x: 4, y: 2))
      p.line(to: NSPoint(x: 4, y: 15.5))
      p.line(to: NSPoint(x: 9.75, y: 15.5))
      p.appendArc(withCenter: NSPoint(x: 9.75, y: 10.75), radius: 4.75, startAngle: 90, endAngle: -90, clockwise: true)
      p.line(to: NSPoint(x: 7.5, y: 6))
      p.lineWidth = 2
      p.lineCapStyle = .round
      p.lineJoinStyle = .round
      NSColor.black.setStroke()
      p.stroke()
      let play = NSBezierPath()
      play.move(to: NSPoint(x: 7.6, y: 8.3))
      play.line(to: NSPoint(x: 7.6, y: 13.2))
      play.line(to: NSPoint(x: 11.9, y: 10.75))
      play.close()
      NSColor.black.setFill()
      play.fill()
      return true
    }
    image.isTemplate = true
    return image
  }()

  func menuWillOpen(_ menu: NSMenu) { (opened, isOpen) = (true, true) }
  func menuDidClose(_ menu: NSMenu) { isOpen = false }

  func menuNeedsUpdate(_ menu: NSMenu) {
    menu.removeAllItems()
    if crashed {
      menu.addItem(
        withTitle: starting ? "Starting the engine…" : "The engine stopped unexpectedly", action: nil, keyEquivalent: ""
      ).isEnabled = false
      menu.addItem(.separator())
      let start = menu.addItem(withTitle: "Start engine", action: #selector(startEngine), keyEquivalent: "")
      start.target = self
      start.isEnabled = !starting
      menu.addItem(withTitle: "Open Playdown", action: #selector(open), keyEquivalent: "").target = self
      menu.addItem(withTitle: "Hide this icon", action: #selector(NSApplication.terminate), keyEquivalent: "").target =
        NSApp
      return
    }
    var words = ["\(sessions) \(sessions == 1 ? "session" : "sessions")"]
    if working > 0 { words.append("\(working) working") }
    if asking > 0 { words.append("\(asking) \(asking == 1 ? "needs" : "need") you") }
    menu.addItem(withTitle: words.joined(separator: " · "), action: nil, keyEquivalent: "").isEnabled = false
    menu.addItem(.separator())
    menu.addItem(withTitle: "Open Playdown", action: #selector(open), keyEquivalent: "").target = self
    menu.addItem(.separator())
    status.items().forEach(menu.addItem)
    menu.addItem(withTitle: "Stop engine", action: #selector(stopEngine), keyEquivalent: "").target = self
  }

  @objc private func open() { openApp() }

  /// [what]: 'session:…' or 'device:…', which it then shows.
  private func openApp(_ what: String? = nil) {
    let how = NSWorkspace.OpenConfiguration(), wasOpen = appIsOpen
    how.environment = ProcessInfo.processInfo.environment.filter { $0.key.hasPrefix("PLAYDOWN_") }
    how.environment["PLAYDOWN_OPEN"] = what
    NSWorkspace.shared.openApplication(at: Self.app, configuration: how) { _, error in
      DispatchQueue.main.async {
        if let error = error {
          self.say("Playdown did not open", error.localizedDescription)
          return
        }
        // One that runs already never sees that environment (Runner/AppDelegate.swift).
        guard wasOpen, let what = what else { return }
        DistributedNotificationCenter.default().postNotificationName(
          .init("app.playdown.open " + Self.app.resolvingSymlinksInPath().path), object: what, userInfo: nil,
          deliverImmediately: true)
      }
    }
  }

  @objc private func stopEngine() { stop(force: false) }

  private func stop(force: Bool) {
    ask("engine_stop", ["force": force]) { [weak self] result, error in
      guard let self = self else { return }
      if let error = error {
        self.say("The engine did not stop", error)
        return
      }
      // Without `busy` it says that it stops, and this ends with it.
      guard let busy = (result as? [String: Any])?["busy"] as? [Any] else { return }
      let one = busy.count == 1
      if self.say(
        "Stop the engine?", "\(busy.count) \(one ? "session is" : "sessions are") still working and will stop.",
        yes: "Stop anyway")
      {
        self.stop(force: true)
      }
    }
  }

  /// True: the person chose [yes].
  @discardableResult
  private func say(_ title: String, _ text: String, yes: String? = nil) -> Bool {
    let alert = NSAlert()
    alert.messageText = title
    alert.informativeText = text
    if let yes = yes {
      alert.addButton(withTitle: "Cancel")
      alert.addButton(withTitle: yes).hasDestructiveAction = true
    }
    NSApp.activate(ignoringOtherApps: true)
    return alert.runModal() == .alertSecondButtonReturn
  }
}
