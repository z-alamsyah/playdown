import Cocoa

/// Lets the content go under the title bar and puts the three lights in the
/// middle of our own, higher bar. macOS moves them back when the window is
/// resized or leaves full screen, so it is done again then.
class WindowStyle: NSObject {
  private(set) weak var window: NSWindow?
  private let bar, left: CGFloat

  init(_ window: NSWindow, bar: CGFloat, left: CGFloat) {
    self.window = window
    self.bar = bar
    self.left = left
    super.init()
    window.styleMask.insert(.fullSizeContentView)
    window.titlebarAppearsTransparent = true
    window.titleVisibility = .hidden
    window.isMovable = true
    let names: [Notification.Name] = [
      NSWindow.didResizeNotification, NSWindow.didExitFullScreenNotification,
      NSWindow.didBecomeKeyNotification, NSWindow.didResignKeyNotification,
    ]
    for name in names {
      NotificationCenter.default.addObserver(self, selector: #selector(place), name: name, object: window)
    }
    place()
  }

  deinit { NotificationCenter.default.removeObserver(self) }

  @objc private func place() {
    guard let window = window, !window.styleMask.contains(.fullScreen),
      let close = window.standardWindowButton(.closeButton), let holder = close.superview?.superview
    else { return }
    holder.frame = NSRect(x: 0, y: window.frame.height - bar, width: window.frame.width, height: bar)
    var x = left
    for kind in [NSWindow.ButtonType.closeButton, .miniaturizeButton, .zoomButton] {
      guard let button = window.standardWindowButton(kind) else { continue }
      button.setFrameOrigin(NSPoint(x: x, y: (bar - button.frame.height) / 2))
      x += 20
    }
  }
}

/// Lies over a window, lets the mouse through, and takes files from Finder.
class DropView: NSView {
  var onDrop: (([String], NSPoint) -> Void)?

  override var isFlipped: Bool { true }
  override func hitTest(_ point: NSPoint) -> NSView? { nil }
  override func draggingEntered(_ sender: NSDraggingInfo) -> NSDragOperation { .copy }

  override func performDragOperation(_ sender: NSDraggingInfo) -> Bool {
    let urls =
      sender.draggingPasteboard.readObjects(forClasses: [NSURL.self], options: [.urlReadingFileURLsOnly: true]) as? [URL] ?? []
    onDrop?(urls.map { $0.path }, convert(sender.draggingLocation, from: nil))
    return !urls.isEmpty
  }

  static func over(_ window: NSWindow) -> DropView {
    let content = window.contentView!
    if let there = content.subviews.compactMap({ $0 as? DropView }).first { return there }
    let view = DropView(frame: content.bounds)
    view.autoresizingMask = [.width, .height]
    view.registerForDraggedTypes([.fileURL])
    content.addSubview(view)
    return view
  }
}
