// The icon in the menu bar as menu_bar_test.dart has it: `menu` on its input
// answers what is in the menu now, a line of JSON for each item, and `click
// <name>` picks one, also in a submenu. An empty line ends the answer.

import Cocoa

let args = CommandLine.arguments
let bar = MenuBar(args[1], settings: args[2], atLogin: false)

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

func answer(_ line: String) {
  if line == "menu" {
    for item in menu().items {
      let data = try! JSONSerialization.data(withJSONObject: said(item), options: .sortedKeys)
      print(String(decoding: data, as: UTF8.self))
    }
  } else if line.hasPrefix("click "), let item = find(String(line.dropFirst(6)), menu()), item.isEnabled {
    NSApp.sendAction(item.action!, to: item.target, from: item)
  } else {
    print("{\"no\": \"\(line)\"}")
  }
  print("")
  fflush(stdout)
}

DispatchQueue.global().async {
  while let line = readLine() { DispatchQueue.main.async { answer(line) } }
  DispatchQueue.main.async { NSApp.terminate(nil) }
}
NSApplication.shared.setActivationPolicy(.accessory)
NSApplication.shared.delegate = bar
NSApplication.shared.run()
