// The shortcuts of a window, straight from the registry and the user's own
// keys (ShortcutsCubit).

import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';
import 'package:playdown_mobile/app/di/di.dart';

import '../state/commands.dart';
import '../state/window.dart';
import 'run_at.dart';

/// Around everything in a window. Keys come here after the focused widget has
/// not used them.
class CommandKeys extends StatelessWidget {
  const CommandKeys({super.key, required this.child});

  final Widget child;

  @override
  Widget build(BuildContext context) {
    final own = context.watch<ShortcutsCubit>(), deps = context.deps, window = context.windowId;
    return CallbackShortcuts(
      bindings: {
        for (final c in context.read<Commands>().all)
          ?own.of(c): () {
            if (mayRun(CommandContext(deps, window), c.id)) context.run(c.id);
          },
      },
      child: child,
    );
  }
}

/// For what would use nearly every key itself, such as a terminal: runs the
/// command of these keys first. False: they have none that may run now.
bool runCommandOf(BuildContext context, KeyEvent e) {
  final own = context.read<ShortcutsCubit>(), all = context.read<Commands>();
  final at = CommandContext(context.deps, context.windowId);
  for (final c in all.all) {
    if (!(own.of(c)?.accepts(e, HardwareKeyboard.instance) ?? false)) continue;
    if (mayRun(at, c.id) && all.run(c.id, at)) return true;
  }
  return false;
}
