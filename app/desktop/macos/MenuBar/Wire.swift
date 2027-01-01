import Foundation

/// The engine's own socket: text messages over a WebSocket on `engine.sock`
/// (contract/CONTRACT.md, K7). By hand, as URLSession and Network cannot open
/// one at a path on a unix socket. Everything is on the main queue.
final class Wire {
  var onMessage: (([String: Any]) -> Void)?
  var onClosed: (() -> Void)?

  private var fd: Int32 = -1
  private var source: DispatchSourceRead?
  private var bytes = [UInt8](), message = [UInt8]()
  private var open = false

  /// False: nobody answers there.
  func connect(_ path: String) -> Bool {
    var address = sockaddr_un()
    address.sun_family = sa_family_t(AF_UNIX)
    let name = Array(path.utf8), room = MemoryLayout.size(ofValue: address.sun_path)
    guard name.count < room else { return false }
    withUnsafeMutableBytes(of: &address.sun_path) { $0.copyBytes(from: name) }
    let s = socket(AF_UNIX, SOCK_STREAM, 0)
    guard s >= 0 else { return false }
    var on: Int32 = 1
    setsockopt(s, SOL_SOCKET, SO_NOSIGPIPE, &on, socklen_t(MemoryLayout<Int32>.size))
    let size = socklen_t(MemoryLayout<sockaddr_un>.size)
    let done = withUnsafePointer(to: &address) {
      $0.withMemoryRebound(to: sockaddr.self, capacity: 1) { Darwin.connect(s, $0, size) }
    }
    guard done == 0 else {
      Darwin.close(s)
      return false
    }
    fd = s
    bytes = []
    message = []
    open = false
    let reads = DispatchSource.makeReadSource(fileDescriptor: s, queue: .main)
    reads.setEventHandler { [weak self] in self?.read() }
    reads.setCancelHandler { Darwin.close(s) }
    source = reads
    reads.resume()
    write(
      Array(
        ("GET /ws?engine=1 HTTP/1.1\r\nHost: localhost\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n"
          + "Sec-WebSocket-Key: cGxheWRvd24tbWVudWJhcg==\r\nSec-WebSocket-Version: 13\r\n\r\n").utf8))
    return true
  }

  /// The process at the other end.
  var peer: pid_t? {
    var pid: pid_t = 0, size = socklen_t(MemoryLayout<pid_t>.size)
    guard source != nil, getsockopt(fd, SOL_LOCAL, LOCAL_PEERPID, &pid, &size) == 0 else { return nil }
    return pid
  }

  func send(_ json: [String: Any]) {
    guard open, let data = try? JSONSerialization.data(withJSONObject: json) else { return }
    frame(1, [UInt8](data))
  }

  private func frame(_ kind: UInt8, _ body: [UInt8]) {
    var out: [UInt8] = [0x80 | kind]
    if body.count < 126 {
      out.append(0x80 | UInt8(body.count))
    } else {
      out += [0x80 | 126, UInt8(body.count >> 8 & 255), UInt8(body.count & 255)]
    }
    // A client has to mask; with zeros the text stays as it is.
    write(out + [0, 0, 0, 0] + body)
  }

  private func write(_ all: [UInt8]) {
    var rest = all[...]
    while !rest.isEmpty {
      let n = rest.withUnsafeBytes { Darwin.write(fd, $0.baseAddress, $0.count) }
      if n < 0 && errno == EINTR { continue }
      if n <= 0 { return }  // The read that follows says that it is closed.
      rest = rest.dropFirst(n)
    }
  }

  private func read() {
    var part = [UInt8](repeating: 0, count: 65536)
    let n = Darwin.read(fd, &part, part.count)
    if n < 0 && (errno == EINTR || errno == EAGAIN) { return }
    guard n > 0 else { return close() }
    bytes += part[..<n]
    if !open {
      guard let end = bytes.firstRange(of: Array("\r\n\r\n".utf8)) else { return }
      guard String(decoding: bytes[..<end.lowerBound], as: UTF8.self).hasPrefix("HTTP/1.1 101") else { return close() }
      bytes.removeFirst(end.upperBound)
      open = true
    }
    while source != nil, next() {}
  }

  /// Takes one frame, when it is there as a whole.
  private func next() -> Bool {
    guard bytes.count >= 2 else { return false }
    let last = bytes[0] & 0x80 != 0, kind = bytes[0] & 15
    var size = Int(bytes[1] & 127), head = 2
    if size >= 126 {
      let more = size == 126 ? 2 : 8
      guard bytes.count >= 2 + more else { return false }
      guard more == 2 || bytes[2] == 0 && bytes[3] == 0 else {
        close()
        return false
      }
      size = bytes[2..<2 + more].reduce(0) { $0 << 8 | Int($1) }
      head += more
    }
    guard bytes.count >= head + size else { return false }
    let body = Array(bytes[head..<head + size])
    bytes.removeFirst(head + size)
    switch kind {
    case 0, 1:
      message += body
      guard last else { return true }
      let whole = Data(message)
      message = []
      if let json = try? JSONSerialization.jsonObject(with: whole) as? [String: Any] { onMessage?(json) }
    case 8: close()
    case 9: if body.count < 126 { frame(10, body) }
    default: break
    }
    return true
  }

  private func close() {
    guard let was = source else { return }
    source = nil
    open = false
    was.cancel()
    onClosed?()
  }
}
