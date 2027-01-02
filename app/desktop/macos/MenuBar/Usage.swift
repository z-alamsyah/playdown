import Cocoa

/// While the app is closed this writes what the app would (lib/engine/own_use.dart):
/// a line a minute in the same files, with "background" at the end. The part of
/// the app is this program then. Nothing of it is ever sent anywhere.
final class Usage {
  /// [settings]: of the app; the files are in `usage` beside it. [everyMinute]:
  /// after the line of that minute.
  init(
    beside settings: String, engine: @escaping () -> pid_t?, appIsOpen: @escaping () -> Bool, version: String,
    everyMinute: @escaping () -> Void
  ) {
    folder = URL(fileURLWithPath: settings).deletingLastPathComponent().appendingPathComponent("usage")
    self.engine = engine
    self.appIsOpen = appIsOpen
    self.version = version
    look()
    let timer = Timer(timeInterval: 60, repeats: true) { [weak self] _ in
      self?.look()
      everyMinute()
    }
    timer.tolerance = 3
    RunLoop.main.add(timer, forMode: .common)
  }

  private struct Used {
    let cpu: Double, memory: Double, started: UInt64
  }

  private static let head =
    "time,app_cpu_percent,app_cpu_peak,app_mb,app_mb_peak,"
    + "engine_cpu_percent,engine_cpu_peak,engine_mb,engine_mb_peak,swap_mb,version,mode\n"

  private let folder: URL
  private let engine: () -> pid_t?
  private let appIsOpen: () -> Bool
  private let version: String
  private var at = Date(), own: Used?, its: Used?

  private func look() {
    let now = Date(), seconds = now.timeIntervalSince(at), before = (own, its), from = at
    at = now
    own = Self.use(of: getpid())
    its = engine().flatMap(Self.use)
    // Longer: the Mac was asleep.
    guard seconds > 30, seconds < 90, !appIsOpen() else { return }
    write(from, Self.fields(before.0, own, seconds) + Self.fields(before.1, its, seconds))
  }

  /// Average CPU in percent of one core, and MB. No peaks: it looks once a minute.
  private static func fields(_ was: Used?, _ now: Used?, _ seconds: Double) -> [String] {
    guard let was = was, let now = now, was.started == now.started else { return ["", "", "", ""] }
    let cpu = String(format: "%.1f", max(0, now.cpu - was.cpu) / seconds * 100)
    return [cpu, "", String(format: "%.1f", now.memory / 1_048_576), ""]
  }

  private func write(_ from: Date, _ fields: [String]) {
    let day = DateFormatter()
    day.locale = Locale(identifier: "en_US_POSIX")
    day.dateFormat = "yyyy-MM-dd"
    let time = ISO8601DateFormatter()
    time.formatOptions = [.withInternetDateTime, .withFractionalSeconds]
    let minute = Date(timeIntervalSince1970: (from.timeIntervalSince1970 / 60).rounded(.down) * 60)
    let swap = Self.swap().map { String(Int(($0 / 1_048_576).rounded())) } ?? ""
    let line = ([time.string(from: minute)] + fields + [swap, version, "background"]).joined(separator: ",") + "\n"
    try? FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
    let file = open(folder.appendingPathComponent(day.string(from: minute) + ".csv").path, O_WRONLY | O_APPEND | O_CREAT, 0o644)
    guard file >= 0 else { return }  // No room or no permission: this minute is missing.
    defer { close(file) }
    let bytes = Array(((lseek(file, 0, SEEK_END) == 0 ? Self.head : "") + line).utf8)
    _ = Darwin.write(file, bytes, bytes.count)
  }

  /// As in lib/engine/mac.dart: seconds of a core since it began, and bytes.
  private static func use(of pid: pid_t) -> Used? {
    var info = rusage_info_v0()
    let done = withUnsafeMutablePointer(to: &info) {
      $0.withMemoryRebound(to: rusage_info_t?.self, capacity: 1) { proc_pid_rusage(pid, RUSAGE_INFO_V0, $0) }
    }
    guard done == 0 else { return nil }
    var clock = mach_timebase_info_data_t()
    mach_timebase_info(&clock)
    let ticks = Double(info.ri_user_time + info.ri_system_time)
    return Used(
      cpu: ticks * Double(clock.numer) / Double(clock.denom) / 1e9, memory: Double(info.ri_phys_footprint),
      started: info.ri_proc_start_abstime)
  }

  private static func swap() -> Double? {
    var said = xsw_usage(), size = MemoryLayout<xsw_usage>.size
    return sysctlbyname("vm.swapusage", &said, &size, nil, 0) == 0 ? Double(said.xsu_used) : nil
  }
}
