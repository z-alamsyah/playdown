// Memory that macOS has put on the disk. The engine does not tell it, so it is
// asked of macOS here, for this Mac only: `sysctl vm.swapusage`.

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

/// Bytes in use; null where it cannot be told.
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
