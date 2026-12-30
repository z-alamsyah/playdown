import AVFoundation
import FlutterMacOS

/// The microphone, only while somebody talks to it: 16 kHz, mono, 16 bits, kept
/// in memory and nowhere else (lib/shell/microphone.dart).
class Recorder: NSObject {
  private static let rate = 16_000.0
  private static let longest = 120.0

  private let channel: FlutterMethodChannel
  private var engine: AVAudioEngine?
  private let lock = NSLock()
  private var samples: [Int16] = []
  private var peak: Float = 0
  private var told = Date.distantPast

  init(_ messenger: FlutterBinaryMessenger) {
    channel = FlutterMethodChannel(name: "playdown/microphone", binaryMessenger: messenger)
    super.init()
    channel.setMethodCallHandler { [weak self] call, result in
      switch call.method {
      case "start": self?.start(result)
      case "stop": result(self?.stop())
      case "cancel":
        self?.close()
        result(nil)
      default: result(FlutterMethodNotImplemented)
      }
    }
  }

  /// "" when it records, else why not: "asked" (macOS has just asked, and may
  /// from now on), "denied", "missing", "failed".
  private func start(_ result: @escaping FlutterResult) {
    switch AVCaptureDevice.authorizationStatus(for: .audio) {
    case .authorized: result(open())
    case .notDetermined:
      AVCaptureDevice.requestAccess(for: .audio) { yes in
        DispatchQueue.main.async { result(yes ? "asked" : "denied") }
      }
    default: result("denied")
    }
  }

  private func open() -> String {
    close()
    guard AVCaptureDevice.default(for: .audio) != nil else { return "missing" }
    let engine = AVAudioEngine(), input = engine.inputNode, from = input.outputFormat(forBus: 0)
    guard from.sampleRate > 0, from.channelCount > 0,
      let to = AVAudioFormat(commonFormat: .pcmFormatInt16, sampleRate: Self.rate, channels: 1, interleaved: true),
      let converter = AVAudioConverter(from: from, to: to)
    else { return "missing" }
    input.installTap(onBus: 0, bufferSize: 2048, format: from) { [weak self] buffer, _ in
      let room = AVAudioFrameCount(Double(buffer.frameLength) * Self.rate / from.sampleRate) + 64
      guard let out = AVAudioPCMBuffer(pcmFormat: to, frameCapacity: room) else { return }
      var given = false
      converter.convert(to: out, error: nil) { _, status in
        status.pointee = given ? .noDataNow : .haveData
        given = true
        return buffer
      }
      self?.take(out)
    }
    do {
      try engine.start()
    } catch {
      input.removeTap(onBus: 0)
      return "failed"
    }
    self.engine = engine
    return ""
  }

  /// On the thread of the sound.
  private func take(_ buffer: AVAudioPCMBuffer) {
    guard let data = buffer.int16ChannelData?[0], buffer.frameLength > 0 else { return }
    let part = UnsafeBufferPointer(start: data, count: Int(buffer.frameLength))
    var level: Float = 0
    // The loudest 30 ms: a long pause does not hide a short word.
    for at in stride(from: 0, to: part.count, by: 480) {
      let piece = part[at..<min(at + 480, part.count)]
      let sum = piece.reduce(Float(0)) { $0 + (Float($1) / 32768) * (Float($1) / 32768) }
      level = max(level, (sum / Float(piece.count)).squareRoot())
    }
    lock.lock()
    if Double(samples.count) < Self.rate * Self.longest { samples.append(contentsOf: part) }
    peak = max(peak, level)
    lock.unlock()
    // Twelve times a second is enough for a meter.
    guard Date().timeIntervalSince(told) > 0.08 else { return }
    told = Date()
    DispatchQueue.main.async { [weak self] in
      if self?.engine != nil { self?.channel.invokeMethod("level", arguments: Double(level)) }
    }
  }

  private func stop() -> [String: Any]? {
    guard engine != nil else { return nil }
    engine?.inputNode.removeTap(onBus: 0)
    engine?.stop()
    lock.lock()
    let got = samples, loudest = peak
    lock.unlock()
    close()
    return [
      "wav": FlutterStandardTypedData(bytes: Self.wav(got)), "seconds": Double(got.count) / Self.rate,
      "peak": Double(loudest),
    ]
  }

  /// The microphone is let go of, and what it heard is forgotten.
  private func close() {
    engine?.inputNode.removeTap(onBus: 0)
    engine?.stop()
    engine = nil
    lock.lock()
    samples = []
    peak = 0
    lock.unlock()
  }

  private static func wav(_ samples: [Int16]) -> Data {
    var data = Data()
    func put<T: FixedWidthInteger>(_ v: T) { withUnsafeBytes(of: v.littleEndian) { data.append(contentsOf: $0) } }
    let size = UInt32(samples.count * 2)
    data.append(contentsOf: Array("RIFF".utf8))
    put(36 + size)
    data.append(contentsOf: Array("WAVEfmt ".utf8))
    put(UInt32(16))
    put(UInt16(1))
    put(UInt16(1))
    put(UInt32(rate))
    put(UInt32(rate) * 2)
    put(UInt16(2))
    put(UInt16(16))
    data.append(contentsOf: Array("data".utf8))
    put(size)
    samples.withUnsafeBytes { data.append(contentsOf: $0) }
    return data
  }
}
