// What the engine does not tell, asked of macOS itself, for this Mac only: how
// much memory is on the disk, and what one process uses.

import 'dart:ffi';
import 'dart:io' show Platform;

final class _Usage extends Struct {
  @Uint64()
  external int total;
  @Uint64()
  external int available;
  @Uint64()
  external int used;
  @Uint32()
  external int pageSize;
  @Uint32()
  external int encrypted;
}

final _c = DynamicLibrary.process();
final _malloc = _c.lookupFunction<Pointer<Void> Function(Size), Pointer<Void> Function(int)>('malloc');
final _free = _c.lookupFunction<Void Function(Pointer<Void>), void Function(Pointer<Void>)>('free');
final _ask = _c
    .lookupFunction<
      Int Function(Pointer<Uint8>, Pointer<Void>, Pointer<Size>, Pointer<Void>, Size),
      int Function(Pointer<Uint8>, Pointer<Void>, Pointer<Size>, Pointer<Void>, int)
    >('sysctlbyname');

/// `sysctl vm.swapusage`: bytes in use; null where it cannot be told.
int? swapUsed() {
  if (!Platform.isMacOS) return null;
  const name = 'vm.swapusage';
  final words = _malloc(name.length + 1).cast<Uint8>(), said = _malloc(sizeOf<_Usage>()).cast<_Usage>();
  final size = _malloc(sizeOf<Size>()).cast<Size>();
  try {
    words.asTypedList(name.length + 1).setAll(0, [...name.codeUnits, 0]);
    size.value = sizeOf<_Usage>();
    return _ask(words, said.cast(), size, nullptr, 0) == 0 ? said.ref.used : null;
  } finally {
    _free(words.cast());
    _free(said.cast());
    _free(size.cast());
  }
}

/// `rusage_info_v0`
final class _Rusage extends Struct {
  @Array(16)
  external Array<Uint8> uuid;
  @Uint64()
  external int user;
  @Uint64()
  external int system;
  @Uint64()
  external int packageWakeups;
  @Uint64()
  external int wakeups;
  @Uint64()
  external int pageIns;
  @Uint64()
  external int wired;
  @Uint64()
  external int resident;
  @Uint64()
  external int footprint;
  @Uint64()
  external int started;
  @Uint64()
  external int ended;
}

final class _Timebase extends Struct {
  @Uint32()
  external int numer;
  @Uint32()
  external int denom;
}

final _rusage = _c.lookupFunction<Int Function(Int, Int, Pointer<_Rusage>), int Function(int, int, Pointer<_Rusage>)>(
  'proc_pid_rusage',
);

/// Nanoseconds in a tick of the clock that `proc_pid_rusage` counts with.
final double _tick = () {
  final t = _malloc(sizeOf<_Timebase>()).cast<_Timebase>();
  try {
    _c.lookupFunction<Int Function(Pointer<_Timebase>), int Function(Pointer<_Timebase>)>('mach_timebase_info')(t);
    return t.ref.numer / t.ref.denom;
  } finally {
    _free(t.cast());
  }
}();

/// Seconds of a processor core that [pid] has used since it began, and its
/// memory in bytes, as Activity Monitor counts it. Null: gone, or not ours.
({double cpu, int memory, int started})? useOfProcess(int pid) {
  if (!Platform.isMacOS) return null;
  final said = _malloc(sizeOf<_Rusage>()).cast<_Rusage>();
  try {
    if (_rusage(pid, 0, said) != 0) return null;
    final r = said.ref;
    return (cpu: (r.user + r.system) * _tick / 1e9, memory: r.footprint, started: r.started);
  } finally {
    _free(said.cast());
  }
}
