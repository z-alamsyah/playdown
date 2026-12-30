// The middle of a window with nothing open yet, and of a folder without tabs.

import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';
import 'package:playdown_mobile/app/di/di.dart';

import '../commands/commands.dart' show openPastSessions;
import '../data/caps.dart';
import '../kit/kit.dart';
import '../sessions/actions.dart';
import '../settings/tools.dart' show ToolSettings;
import '../state/commands.dart';
import '../state/accounts.dart';
import '../state/settings.dart';
import '../state/window.dart';
import '../state/work.dart';
import 'folder_dialog.dart';
import 'place_switcher.dart';

/// In the centre of a window with no folder open.
class StartScreen extends StatelessWidget {
  const StartScreen({super.key});

  @override
  Widget build(BuildContext context) {
    final devices = context.watch<DevicesCubit>(), window = context.window;
    final other = devices.state.where((d) => d.isOpen && d.isUp && !d.isThis).firstOrNull;
    final many = devices.state.where((d) => d.isOpen).length > 1;
    final recent = context.watch<PlacesCubit>().state.where((p) => devices.find(p.node) != null).take(4);
    final claude = context.watch<AccountsCubit>().state.claude != null, imports = context.read<Caps>().imports;
    return _Middle(
      children: [
        Semantics(
          header: true,
          child: Text('Open a folder', style: ui(16, w: FontWeight.w600, line: 22)),
        ),
        const SizedBox(height: 12),
        Wrap(
          spacing: 8,
          runSpacing: 8,
          children: [
            Btn(
              'Open folder…',
              icon: Ic.folderopen,
              keys: '⌘O',
              kind: BtnKind.primary,
              onTap: () => openFolderDialog(window, context.deps),
            ),
            if (other != null)
              Btn(
                'Folder on ${other.name}…',
                icon: deviceIcon(other.kind),
                onTap: () => openFolderDialog(window, context.deps, node: other.id),
              ),
          ],
        ),
        if (recent.isNotEmpty || claude || imports) const _Rule(),
        if (recent.isNotEmpty) ...[
          const _Head('Recent'),
          for (final p in recent) PlaceCard(p, computer: many ? devices.nameOf(p.node) : null),
        ],
        if (claude) ...[const _Head('This Mac'), const _ClaudeLine()],
        if (imports) const _Line(Ic.check, 'Settings copied from the old Playdown', 'Theme, shortcuts, 2 devices'),
        const _Rule(top: 18, bottom: 9),
        const _Keys([
          ('Open folder', 'place.open'),
          ('Find file', 'go.file'),
          ('Search', 'edit.findInFiles'),
          ('Commands', 'go.command'),
          ('Settings', 'app.settings'),
          ('New window', 'window.new'),
        ]),
      ],
    );
  }
}

/// In the centre of a window with a folder but no tabs.
class NoTabs extends StatelessWidget {
  const NoTabs({super.key});

  @override
  Widget build(BuildContext context) {
    final place = context.win((w) => w.place), window = context.window;
    final running = context.watch<SessionsCubit>().state.at(place);
    return _Middle(
      children: [
        Text('No tabs open in ${place?.name ?? ''}', style: ui(16, w: FontWeight.w600, line: 22)),
        const SizedBox(height: 12),
        Wrap(
          spacing: 8,
          runSpacing: 8,
          children: [
            Btn('New agent', icon: Ic.plus, keys: '⌘N', kind: BtnKind.primary, onTap: () => context.run('agent.new')),
            if (context.can(Cap.chat)) Btn('Past sessions', icon: Ic.history, onTap: () => openPastSessions(window)),
            if (context.can(Cap.files, place?.node))
              Btn('Find file', icon: Ic.search, keys: '⌘P', onTap: () => context.run('go.file'))
            else
              Btn('New terminal', icon: Ic.term, keys: '⌘T', onTap: () => context.run('terminal.new')),
          ],
        ),
        if (running.isNotEmpty) ...[
          const _Rule(),
          _Head('Running in ${place!.name}'),
          for (final s in running)
            SessionCard(
              s,
              onTap: () => window.openSession(s.ref),
              onMenu: (at) => showMenuAt(context, at, sessionMenu(context, s)),
            ),
        ],
      ],
    );
  }
}

class _Middle extends StatelessWidget {
  const _Middle({required this.children});

  final List<Widget> children;

  @override
  Widget build(BuildContext context) => ColoredBox(
    color: PdColors.bg,
    child: Center(
      child: SingleChildScrollView(
        padding: const EdgeInsets.all(24),
        child: ConstrainedBox(
          constraints: const BoxConstraints(maxWidth: 560),
          child: Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: children,
          ),
        ),
      ),
    ),
  );
}

class _Head extends StatelessWidget {
  const _Head(this.text);

  final String text;

  @override
  Widget build(BuildContext context) => SectionLabel(text, padding: const EdgeInsets.fromLTRB(1, 14, 0, 8));
}

class _Line extends StatelessWidget {
  const _Line(this.icon, this.text, this.note);

  final String icon, text, note;

  @override
  Widget build(BuildContext context) => Container(
    height: 36,
    margin: const EdgeInsets.only(bottom: 6),
    padding: const EdgeInsets.symmetric(horizontal: 10),
    decoration: BoxDecoration(
      border: Border.all(color: Ink.line),
      borderRadius: BorderRadius.circular(7),
    ),
    child: Row(
      spacing: 8,
      children: [
        PdIcon(icon, size: 15, color: PdColors.ok),
        Expanded(
          flex: 3,
          child: Text(text, style: Tx.body, maxLines: 1, overflow: TextOverflow.ellipsis),
        ),
        Expanded(
          flex: 2,
          child: Text(
            note,
            style: ui(12, color: Ink.muted),
            textAlign: TextAlign.right,
            maxLines: 1,
            overflow: TextOverflow.ellipsis,
          ),
        ),
      ],
    ),
  );
}

/// Claude Code is there, or what to do when it is not.
class _ClaudeLine extends StatelessWidget {
  const _ClaudeLine();

  @override
  Widget build(BuildContext context) {
    final accounts = context.watch<AccountsCubit>(), now = accounts.state, state = now.claude;
    if (state == ClaudeState.ready) {
      return _Line(
        Ic.check,
        'Claude Code ${now.version}'.trim(),
        ['Signed in', now.plan].where((t) => t.isNotEmpty).join(' · '),
      );
    }
    final missing = state == ClaudeState.missing, window = context.window;
    void check() => window.did(accounts.check(), 'Checked just now');
    final command = missing ? 'claude --version' : 'claude /login';
    return Container(
      margin: const EdgeInsets.only(bottom: 6),
      padding: const EdgeInsets.all(16),
      decoration: BoxDecoration(
        color: PdColors.elev,
        border: Border.all(color: Ink.line),
        borderRadius: BorderRadius.circular(8),
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Row(
            spacing: 9,
            children: [
              PdIcon(missing ? Ic.warn : Ic.key, size: 16, color: PdColors.text),
              Text(missing ? 'Claude Code was not found' : 'Claude Code is not signed in', style: Tx.title),
            ],
          ),
          const SizedBox(height: 9),
          Text(
            missing ? 'Check that this works in a terminal:' : 'It is installed. Sign in once in a terminal.',
            style: Tx.rowMuted,
          ),
          const SizedBox(height: 8),
          Container(
            width: double.infinity,
            padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 6),
            decoration: BoxDecoration(color: Ink.terminalBg, borderRadius: BorderRadius.circular(5)),
            child: Text(command, style: mono(12, color: Ink.terminalText)),
          ),
          const SizedBox(height: 10),
          Wrap(
            spacing: 6,
            runSpacing: 6,
            children: [
              if (missing) ...[
                Btn('Check again', small: true, kind: BtnKind.primary, onTap: check),
                Btn(
                  'Set command path…',
                  small: true,
                  onTap: () async {
                    final settings = context.read<SettingsCubit>();
                    final path = await askText(window, title: 'Command path', text: '~/.local/bin/claude', yes: 'Set');
                    if (path == null) return;
                    settings.set(ToolSettings.command, path);
                    check();
                  },
                ),
                Btn(
                  'Copy install command',
                  small: true,
                  onTap: () {
                    Clipboard.setData(const ClipboardData(text: 'curl -fsSL https://claude.ai/install.sh | bash'));
                    window.toast('Command copied');
                  },
                ),
              ] else ...[
                Btn('Log in', small: true, kind: BtnKind.primary, onTap: () => signIn(context)),
                Btn('Check again', small: true, onTap: check),
              ],
            ],
          ),
        ],
      ),
    );
  }
}

class _Rule extends StatelessWidget {
  const _Rule({this.top = 7, this.bottom = 12});

  final double top, bottom;

  @override
  Widget build(BuildContext context) => Container(
    height: 1,
    margin: EdgeInsets.only(top: top, bottom: bottom),
    color: Ink.line,
  );
}

/// The shortcuts worth knowing first, in three columns; a click runs them.
class _Keys extends StatelessWidget {
  const _Keys(this.rows);

  /// Words and command id.
  final List<(String, String)> rows;

  @override
  Widget build(BuildContext context) {
    final all = context.read<Commands>(), own = context.watch<ShortcutsCubit>();
    final at = CommandContext(context.deps, context.windowId);
    context.watch<Caps>();
    return Wrap(
      spacing: 17,
      runSpacing: 0,
      children: [
        for (final (words, id) in rows)
          if (all.find(id) case final c? when all.offers(id, at))
            SizedBox(
              width: 175,
              child: Tap(
                onTap: () => context.run(id),
                radius: 5,
                builder: (_, s) => SizedBox(
                  height: 24,
                  child: Row(
                    children: [
                      Expanded(child: Text(words, style: s.hovered ? Tx.row : Tx.rowMuted)),
                      if (keysLabel(own.of(c)) case final k when k.isNotEmpty) Kbd(k),
                    ],
                  ),
                ),
              ),
            ),
      ],
    );
  }
}
