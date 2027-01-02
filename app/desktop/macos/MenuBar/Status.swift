import Cocoa

/// What the menu says besides the sessions: the group this computer is in, the
/// devices that are paired with it, and whether it is kept awake. The engine
/// tells each of them again when it changes (contract/CONTRACT.md, K6.4, K6.6).
final class Status: NSObject {
  typealias Json = [String: Any]
  typealias Ask = (_ cmd: String, _ args: Json, _ then: @escaping (_ result: Any?, _ error: String?) -> Void) -> Void

  /// [open]: shows a device in the app.
  init(
    ask: @escaping Ask, open: @escaping (_ device: String) -> Void,
    failed: @escaping (_ title: String, _ why: String) -> Void
  ) {
    self.ask = ask
    self.open = open
    self.failed = failed
  }

  private let ask: Ask
  private let open: (_ device: String) -> Void
  private let failed: (_ title: String, _ why: String) -> Void
  /// Empty: the engine has not said it, or cannot do it.
  private var awake = Json(), group = Json(), network = Json()
  private var devices: [Json]?

  /// There is a connection, maybe to another engine than before. [caps]: what
  /// that one can do.
  func begin(_ caps: [String]) {
    (awake, group, network, devices) = ([:], [:], [:], nil)
    if caps.contains("awake") {
      ask("keep_awake_get", [:]) { [weak self] now, _ in self?.awake = now as? Json ?? [:] }
    }
    if caps.contains("group") {
      ask("group_state", [:]) { [weak self] now, _ in self?.group = now as? Json ?? [:] }
    }
    if caps.contains("remote") {
      ask("remote_state", [:]) { [weak self] now, _ in
        for line in (now as? Json)?["lines"] as? [Json] ?? [] { self?.hear(line: line) }
      }
    }
  }

  func hear(_ e: Json) {
    switch e["ev"] as? String {
    case "awake": awake = e["state"] as? Json ?? awake
    case "group": group = e["state"] as? Json ?? group
    case "remote": if let line = e["line"] as? Json { hear(line: line) }
    default: break
    }
  }

  /// Of the others, codes among them, nothing is kept.
  private func hear(line: Json) {
    switch line["event"] as? String {
    case "network": network = line
    case "devices": devices = line["devices"] as? [Json]
    default: break
    }
  }

  // MARK: the menu

  private struct Row {
    let id: String, name: String, status: String, colour: NSColor?

    /// [d]: a computer or a device.
    init(_ d: Json, _ status: String, _ colour: NSColor? = nil, name: String? = nil) {
      id = (d["node"] ?? d["id"]) as? String ?? ""
      self.name = name ?? d["name"] as? String ?? ""
      self.status = status
      self.colour = colour
    }
  }

  /// Each part with a line under it.
  func items() -> [NSMenuItem] {
    let member = group["role"] as? String == "member"
    let (group, computers) = self.computers()
    // A Member takes no devices of its own: they come through its Master.
    let paired = member ? [] : (devices ?? []).sorted(by: Self.first).map(Self.row)
    let edge = Self.edge(computers + paired)
    var parts = [[NSMenuItem]]()
    if !computers.isEmpty { parts.append((group.map { [Self.head($0)] } ?? []) + computers.map { item($0, edge) }) }
    if !member, devices != nil {
      let all = trouble() + paired.map { item($0, edge) }
      parts.append([Self.head("Paired devices")] + (all.isEmpty ? [Self.note("None yet")] : all))
    }
    if !awake.isEmpty { parts.append([keepAwake()]) }
    return parts.flatMap { $0 + [.separator()] }
  }

  /// The other computers. None as long as this one is on its own.
  private func computers() -> (head: String?, [Row]) {
    let others = (group["computers"] as? [Json] ?? []).filter { $0["self"] as? Bool != true }
    switch group["role"] as? String {
    case "master":
      let rows = others.map { c -> Row in
        switch c["status"] as? String {
        case "online": return Row(c, "Online", .systemGreen)
        case "update": return Row(c, "Update needed", .systemOrange)
        default: return Row(c, Self.offline(c["last_seen"]))
        }
      }
      return ("Master of \(rows.count) \(rows.count == 1 ? "computer" : "computers")", rows)
    case "member":
      return (
        nil,
        others.map {
          let on = $0["status"] as? String == "online", name = "Member of \($0["name"] as? String ?? "")"
          return Row($0, on ? "Online" : "Offline", on ? .systemGreen : nil, name: name)
        }
      )
    default: return (nil, [])
    }
  }

  /// Why none of the devices can be here.
  private func trouble() -> [NSMenuItem] {
    switch network["state"] as? String {
    case "off": return [Self.note("Remote access is off")]
    case "error": return [Self.note(network["error"] as? String ?? "Remote access does not work")]
    default: return []
    }
  }

  /// Those that are here, then the one that was here last.
  private static func first(_ a: Json, _ b: Json) -> Bool {
    let (x, y) = (a["online"] as? Bool == true, b["online"] as? Bool == true)
    return x == y ? (a["seen"] as? Double ?? 0) > (b["seen"] as? Double ?? 0) : x
  }

  private static func row(_ d: Json) -> Row {
    d["online"] as? Bool == true ? Row(d, "Online", .systemGreen) : Row(d, offline(d["seen"]))
  }

  /// 'Offline · 2 h ago', with the words of the app (lib/engine/lists.dart).
  static func offline(_ seen: Any?, now: Date = Date()) -> String {
    guard let at = seen as? Double, at > 0 else { return "Offline" }
    let then = Date(timeIntervalSince1970: at), minutes = Int(now.timeIntervalSince(then) / 60)
    let ago: String
    if minutes < 1 {
      ago = "just now"
    } else if minutes < 60 {
      ago = "\(minutes) m ago"
    } else if minutes < 12 * 60 {
      ago = "\(minutes / 60) h ago"
    } else {
      let days = Calendar.current.dateComponents(
        [.day], from: Calendar.current.startOfDay(for: then), to: Calendar.current.startOfDay(for: now)
      ).day ?? 0
      let words = DateFormatter()
      words.locale = Locale(identifier: "en_US_POSIX")
      words.dateFormat = days < 7 ? "EEE" : "d MMM"
      ago = days <= 0 ? "today" : (days == 1 ? "yesterday" : words.string(from: then))
    }
    return "Offline · \(ago)"
  }

  // MARK: keep awake

  /// As in the app (lib/state/settings.dart, `AwakePick`).
  private static let choices: [(name: String, mode: Any)] = [
    ("While agents are working", "agents"), ("For 1 hour", 60), ("For 2 hours", 120), ("For 4 hours", 240),
    ("Until I turn it off", "until-off"), ("Off", "off"),
  ]

  private func keepAwake() -> NSMenuItem {
    let menu = NSMenu()
    menu.autoenablesItems = false
    let picked = Self.picked(awake["mode"])
    for (i, choice) in Self.choices.enumerated() {
      var name = choice.name
      if i == picked, let until = awake["until"] as? Double {
        name += " · until "
          + DateFormatter.localizedString(from: Date(timeIntervalSince1970: until), dateStyle: .none, timeStyle: .short)
      }
      let item = menu.addItem(withTitle: name, action: #selector(pick), keyEquivalent: "")
      item.target = self
      item.representedObject = ["mode": choice.mode]
      item.state = i == picked ? .on : .off
    }
    menu.addItem(.separator())
    let screen = awake["display"] as? Bool == true
    let item = menu.addItem(withTitle: "Keep the screen on too", action: #selector(pick), keyEquivalent: "")
    item.target = self
    item.representedObject = ["display": !screen]
    item.state = screen ? .on : .off
    menu.addItem(Self.note("Closing the lid still sleeps"))
    let all = NSMenuItem(title: "Keep this Mac awake", action: nil, keyEquivalent: "")
    all.submenu = menu
    all.state = Self.choices[picked].name == "Off" ? .off : .on
    return all
  }

  /// Of any other number of minutes the nearest one.
  private static func picked(_ mode: Any?) -> Int {
    if let name = mode as? String { return choices.firstIndex { $0.mode as? String == name } ?? choices.count - 1 }
    guard let minutes = mode as? Int else { return choices.count - 1 }
    let timed = choices.indices.filter { choices[$0].mode is Int }
    return timed.min { abs(choices[$0].mode as! Int - minutes) < abs(choices[$1].mode as! Int - minutes) }!
  }

  @objc private func pick(_ item: NSMenuItem) {
    guard let what = item.representedObject as? Json else { return }
    ask("keep_awake_set", what) { [weak self] now, error in
      if let error = error { self?.failed("Keep awake did not change", error) }
      if let now = now as? Json { self?.awake = now }
    }
  }

  // MARK: lines that only say something

  private static let font = NSFont.menuFont(ofSize: 0)

  private static func head(_ text: String) -> NSMenuItem {
    if #available(macOS 14, *) { return .sectionHeader(title: text) }
    return note(text)
  }

  private static func note(_ text: String) -> NSMenuItem {
    let item = NSMenuItem(title: short(text, 60), action: nil, keyEquivalent: "")
    item.isEnabled = false
    item.toolTip = text
    return item
  }

  private static func short(_ text: String, _ most: Int) -> String {
    text.count > most ? text.prefix(most - 1).trimmingCharacters(in: .whitespaces) + "…" : text
  }

  /// Where the status of each row ends.
  private static func edge(_ rows: [Row]) -> CGFloat {
    func width(_ text: String) -> CGFloat { (text as NSString).size(withAttributes: [.font: font]).width }
    return ceil((rows.map { width(short($0.name, 32)) }.max() ?? 0) + 28 + (rows.map { width($0.status) }.max() ?? 0))
  }

  /// A click shows it in the app. macOS also greys out what one cannot click.
  private func item(_ row: Row, _ edge: CGFloat) -> NSMenuItem {
    let item = NSMenuItem(title: "", action: #selector(show), keyEquivalent: ""), font = Self.font
    item.target = self
    item.representedObject = row.id
    item.image = Self.dot(row.colour)
    let line = NSMutableParagraphStyle()
    line.tabStops = [NSTextTab(textAlignment: .right, location: edge)]
    let text = NSMutableAttributedString(
      string: Self.short(row.name, 32) + "\t", attributes: [.font: font, .foregroundColor: NSColor.labelColor, .paragraphStyle: line])
    text.append(
      NSAttributedString(
        string: row.status,
        attributes: [.font: font, .foregroundColor: NSColor.secondaryLabelColor, .paragraphStyle: line]))
    item.attributedTitle = text
    return item
  }

  @objc private func show(_ item: NSMenuItem) {
    if let id = item.representedObject as? String { open(id) }
  }

  /// Full in [colour], or only its ring.
  private static func dot(_ colour: NSColor?) -> NSImage {
    NSImage(size: NSSize(width: 9, height: 9), flipped: false) { all in
      let circle = NSBezierPath(ovalIn: all.insetBy(dx: 1, dy: 1))
      circle.lineWidth = 1.2
      if let colour = colour {
        colour.setFill()
        circle.fill()
      } else {
        NSColor.tertiaryLabelColor.setStroke()
        circle.stroke()
      }
      return true
    }
  }
}
