// The icon in the menu bar as menu_bar_test.dart has it: `menu` on its input
// answers what is in the menu now, a line of JSON for each item, and `click
// <name>` picks one, also in a submenu. `open` has the menu on the screen for a
// moment, and `hand over` starts another one in its place, which reads nothing.
// An empty line ends the answer. Also for engine/tests/memory.py.

import Cocoa

let args = CommandLine.arguments
guard let bar = MenuBar(args[1], settings: args[2], options: args) else { exit(3) }

func menu() -> NSMenu {
  let menu = NSMenu()
  bar.menuNeedsUpdate(menu)
  return menu
}

func said(_ item: NSMenuItem) -> [String: Any] {
  if item.isSeparatorItem { return ["line": true] }
  var all: [String: Any] = ["name": item.title, "on": item.state == .on, "can": item.isEnabled]
  if let menu = item.submenu { all["menu"] = menu.items.map(said) }
  return all
}

func find(_ name: String, _ menu: NSMenu) -> NSMenuItem? {
  for item in menu.items {
    if item.title == name && item.action != nil { return item }
    if let inner = item.submenu, let found = find(name, inner) { return found }
  }
  return nil
}

/// With the time it was there: 0 when it did not open.
func open() -> Double {
  guard let button = NSApp.windows.lazy.compactMap({ button(in: $0.contentView) }).first else { return 0 }
  var at: Date?
  let shown = NotificationCenter.default.addObserver(
    forName: NSMenu.didBeginTrackingNotification, object: nil, queue: nil
  ) { note in
    at = Date()
    let close = Timer(timeInterval: 0.3, repeats: false) { _ in
      (note.object as? NSMenu)?.cancelTrackingWithoutAnimation()
    }
    RunLoop.main.add(close, forMode: .common)
  }
  button.performClick(nil)
  NotificationCenter.default.removeObserver(shown)
  return at.map { Date().timeIntervalSince($0) } ?? 0
}

func button(in view: NSView?) -> NSStatusBarButton? {
  view as? NSStatusBarButton ?? view?.subviews.lazy.compactMap { button(in: $0) }.first
}

func answer(_ line: String) {
  if line == "menu" {
    for item in menu().items {
      let data = try! JSONSerialization.data(withJSONObject: said(item), options: .sortedKeys)
      print(String(decoding: data, as: UTF8.self))
    }
  } else if line == "open" {
    print("{\"seconds\": \(open())}")
  } else if line == "hand over" {
    bar.handOver()
  } else if line.hasPrefix("click "), let item = find(String(line.dropFirst(6)), menu()), item.isEnabled {
    NSApp.sendAction(item.action!, to: item.target, from: item)
  } else {
    print("{\"no\": \"\(line)\"}")
  }
  print("")
  fflush(stdout)
}

if args.count == 3 {
  DispatchQueue.global().async {
    while let line = readLine() { DispatchQueue.main.async { answer(line) } }
    DispatchQueue.main.async { NSApp.terminate(nil) }
  }
}
NSApplication.shared.setActivationPolicy(.accessory)
NSApplication.shared.delegate = bar
NSApplication.shared.run()
