// Whether a command may run where the keyboard is now.

import '../state/commands.dart';
import '../state/windows.dart';

/// Commands that make sense without a folder and without a work window.
bool _general(String id) =>
    const ['app.', 'help.', 'theme.', 'zoom.'].any(id.startsWith) ||
    const {'window.new', 'window.close', 'window.minimize', 'window.zoom', 'window.front', 'agent.setup'}.contains(id);

bool mayRun(CommandContext c, String id) {
  final kind = c.windows.state.all.where((w) => w.id == c.windowId).firstOrNull?.kind;
  // ⌘W closes Settings.
  if (kind == WindowKind.settings) return _general(id) || id == 'tab.close';
  final popup = c.state.popup;
  // Under a question nothing else goes on.
  if (popup == null || !popup.dim) return true;
  return _general(id) || popup.id.startsWith('palette') && id.startsWith('go.');
}
