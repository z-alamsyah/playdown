// Starts the icon (MenuBar.swift).
//
//   playdown-menubar <path of engine.sock> [<settings of the app>] [--login]

import Cocoa

let args = CommandLine.arguments.dropFirst().filter { $0 != "--login" }
let atLogin = CommandLine.arguments.contains("--login")
guard let path = args.first else { exit(2) }
// One icon for each engine: the lock goes with the process, however it ends.
let lock = NSTemporaryDirectory() + "playdown-menubar" + path.replacingOccurrences(of: "/", with: "-") + ".lock"
guard Darwin.open(lock, O_CREAT | O_RDWR | O_EXLOCK | O_NONBLOCK | O_CLOEXEC, 0o600) >= 0 else { exit(0) }
let bar = MenuBar(path, settings: args.dropFirst().first, atLogin: atLogin)
NSApplication.shared.setActivationPolicy(.accessory)
NSApplication.shared.delegate = bar
NSApplication.shared.run()
