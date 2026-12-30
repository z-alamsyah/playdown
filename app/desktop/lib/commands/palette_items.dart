// What the palette lists for some words.

import 'package:flutter/widgets.dart';
import 'package:playdown_mobile/app/di/di.dart';

import '../data/models.dart';
import '../dialogs/dialogs.dart';
import '../sessions/actions.dart' show placeText;
import '../settings/setup_dialogs.dart' show showSetupText;
import '../settings/setup_state.dart';
import '../state/commands.dart';
import '../state/files.dart';
import '../state/panes.dart';
import '../state/window.dart';
import '../state/work.dart';
import 'commands.dart';

/// One row. Exactly one of the four is what it shows.
@immutable
class PaletteItem {
  const PaletteItem(this.section, this.open, {this.beside, this.session, this.file, this.command, this.skill});

  final String section;
  final VoidCallback open;

  /// ⌘↵, when it can open to the side.
  final VoidCallback? beside;
  final Session? session;
  final String? file;

  /// Words and keys.
  final (String, String)? command;
  final SkillItem? skill;
}

typedef SkillItem = ({String kind, String name, String text, String scope});

const _skills = <SkillItem>[
  (kind: 'Skill', name: 'release-notes', text: 'Write release notes from the changelog', scope: 'project'),
  (kind: 'Agent', name: 'test-runner', text: 'Runs the tests and reports what failed', scope: 'project'),
  (kind: 'Command', name: '/deploy', text: 'Build and put on the test server', scope: 'project'),
  (kind: 'Skill', name: 'db-migrate', text: 'Write and check a migration', scope: 'user'),
  (kind: 'Agent', name: 'reviewer', text: 'Reads a change before it is done', scope: 'user'),
  (kind: 'Command', name: '/standup', text: 'What was done since yesterday', scope: 'user'),
  (kind: 'Skill', name: 'figma-check', text: 'Compare a screen with its design', scope: 'design-kit'),
];

/// All words of [query] are in [text], in any order.
bool _has(String text, String query) => query.toLowerCase().split(' ').every((w) => text.toLowerCase().contains(w));

/// A name that begins with the words first, then one that has them.
int _rank(String name, String q) {
  final at = name.toLowerCase().indexOf(q.toLowerCase());
  return at < 0 ? 1000 : at;
}

List<PaletteItem> paletteItems(BuildContext context, PaletteMode mode, String query) {
  final q = query.trim(), window = context.window, deps = context.deps;
  final some = mode == PaletteMode.all;
  void go(VoidCallback act) {
    window.closePopup();
    act();
  }

  final out = <PaletteItem>[];
  if (some) {
    for (final s in context.watch<SessionsCubit>().state) {
      if (!_has('${s.name} ${placeText(context, s.place)}', q)) continue;
      if (q.isEmpty && s.state != SessionState.ask && s.state != SessionState.work) continue;
      out.add(
        PaletteItem(
          'Sessions',
          session: s,
          () => go(() => window.openSession(s.ref)),
          beside: s.kind == SessionKind.terminal || s.place != window.state.place
              ? null
              : () => go(() => window.openBeside(ChatTab(s.ref))),
        ),
      );
    }
    if (q.isEmpty && out.length > 3) out.length = 3;
  }

  final place = window.state.place;
  if ((some || mode == PaletteMode.files) && place != null) {
    final files = [
      for (final f in {
        ...context.watch<FilesCubit>().of(place).saved.keys,
        ...context.watch<FilesCubit>().of(place).drafts.keys,
      })
        if (_has(f, q)) f,
    ]..sort((a, b) => _rank(a.split('/').last, q).compareTo(_rank(b.split('/').last, q)));
    for (final f in files.take(q.isEmpty && some ? 4 : 12)) {
      out.add(
        PaletteItem(
          'Files',
          file: f,
          () => go(() => window.openFile(f)),
          beside: () => go(() => window.openBeside(FileTab(f))),
        ),
      );
    }
  }

  if (mode == PaletteMode.commands || some) {
    final all = context.read<Commands>(), own = context.watch<ShortcutsCubit>(), at = CommandContext(deps, window.id);
    var n = 0;
    for (final c in all.all) {
      if (c.hidden || c.id.startsWith('go.') || !c.isEnabled(at) || !_has('${c.title} ${c.group}', q)) continue;
      if (some && ++n > (q.isEmpty ? 4 : 6)) break;
      out.add(
        PaletteItem(
          'Commands',
          command: ('${c.checked?.call(at) ?? false ? '✓ ' : ''}${c.title}', keysLabel(own.of(c))),
          () => go(() => all.run(c.id, at)),
        ),
      );
    }
    if (mode == PaletteMode.commands) {
      for (final p in context.watch<PlacesCubit>().state) {
        final words = 'Open recent: ${p.name}';
        if (p == place || !_has('$words ${p.path}', q)) continue;
        out.add(PaletteItem('Commands', command: (words, p.path), () => go(() => openPlace(window, p, deps))));
      }
    }
  }

  if (mode == PaletteMode.skills) {
    for (final s in _skills) {
      if (!_has('${s.kind} ${s.name} ${s.text}', q)) continue;
      out.add(
        PaletteItem(
          'Skills, agents and commands',
          skill: s,
          () => go(
            () => showSetupText(window, (
              kind: s.kind == 'Agent' ? SetupKind.subagent : SetupKind.skill,
              name: s.name,
              text: s.text,
              source: '',
              marks: 'ynnnnnn',
            )),
          ),
          beside: s.kind == 'Agent' ? null : () => go(() => _type(window, '/${s.name.replaceAll('/', '')} ')),
        ),
      );
    }
  }
  return out;
}

/// Puts [text] into the field that had the keyboard before the palette (the
/// chat's), else on the clipboard.
void _type(WindowCubit window, String text) => WidgetsBinding.instance.addPostFrameCallback((_) {
  final field = FocusManager.instance.primaryFocus?.context?.findAncestorStateOfType<EditableTextState>();
  if (field == null || field.widget.readOnly) return copyWords(window, text.trim());
  final now = field.textEditingValue,
      at = now.selection.isValid ? now.selection : TextSelection.collapsed(offset: now.text.length);
  field.userUpdateTextEditingValue(
    TextEditingValue(
      text: now.text.replaceRange(at.start, at.end, text),
      selection: TextSelection.collapsed(offset: at.start + text.length),
    ),
    SelectionChangedCause.keyboard,
  );
});
