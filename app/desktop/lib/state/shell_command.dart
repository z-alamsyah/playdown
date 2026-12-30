// 'playdown' in a terminal, which opens a folder in the app: `playdown .` This
// one is the sample; the real one is lib/engine/shell_command.dart.

import 'package:playdown_mobile/app/di/di.dart';

/// Where the command is; '' when it is not installed.
class ShellCommand extends AppCubit<String> {
  ShellCommand() : super('/opt/homebrew/bin/playdown');
  ShellCommand.of(super.first);

  /// These throw [Refused].
  Future<void> install() async => emit('/opt/homebrew/bin/playdown');
  Future<void> uninstall() async => emit('');
}
