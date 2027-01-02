// Starts the icon (MenuBar.swift).
//
//   playdown-menubar <path of engine.sock> [<settings of the app>] [--login] [--was=<sessions>]

import Cocoa

let args = CommandLine.arguments.dropFirst().filter { !$0.hasPrefix("--") }
guard let path = args.first else { exit(2) }
guard let bar = MenuBar(path, settings: args.dropFirst().first, options: CommandLine.arguments) else { exit(0) }
NSApplication.shared.setActivationPolicy(.accessory)
NSApplication.shared.delegate = bar
NSApplication.shared.run()
