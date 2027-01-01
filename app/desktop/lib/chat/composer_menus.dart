// The phone opens a sheet from the bottom for the mode, the model and what to
// add. On a Mac each is a small box at its button. The phone's code stays as it
// is: the window's Navigator puts these in the place of its sheets.

import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';
import 'package:material_ui/material_ui.dart' show Material, MaterialType, ModalBottomSheetRoute;
import 'package:playdown_mobile/app/di/di.dart';
import 'package:playdown_mobile/data/cubits.dart' show ChatRef, ChatViewCubit;
import 'package:playdown_mobile/features/composer/composer_cubits.dart';
import 'package:playdown_mobile/features/composer/composer_texts.dart';
import 'package:playdown_mobile/features/composer/file_sheet.dart' show ProjectFileSheet;
import 'package:playdown_mobile/features/composer/live_meta.dart';
import 'package:playdown_mobile/features/composer/mode_sheet.dart' show LiveModeSheet;
import 'package:playdown_mobile/features/composer/model_sheet.dart' show LiveModelSheet;
import 'package:playdown_mobile/screens/phone_b/composer_sheets.dart' show AddChoice, AddSheet;
import 'package:playdown_mobile/ui/chat/composer.dart' show ComposerIconButton, ComposerPill;
import 'package:playdown_mobile/ui/chat/chat_status.dart' show BackgroundPill, BackgroundSheet;
import 'package:playdown_mobile/ui/chat/live_format.dart' show ChatBackground;
import 'package:playdown_mobile/ui/chat/pictures.dart' show PictureViewer;
import 'package:playdown_mobile/ui/chat/turns.dart' show shortDuration;

import '../data/models.dart';
import '../kit/kit.dart';
import '../state/files.dart';
import '../state/window.dart';
import 'chat_probe.dart' show elementsBelow;
import 'phone_chat.dart' show PhoneChatState;
import 'picture_view.dart';

/// The Navigator of a window.
class DeskNavigator extends Navigator {
  const DeskNavigator({super.key, super.onGenerateRoute});

  @override
  NavigatorState createState() => _DeskNavigatorState();
}

class _DeskNavigatorState extends NavigatorState {
  Offset _pressed = Offset.zero;

  /// The button a box belongs to. One that follows from another (the project's
  /// files after "Add") stays where that was.
  Element? _button;

  /// The last box, and whether the last press was while it was open.
  _BoxRoute<Object?>? _box;
  bool _inBox = false;

  void _press(PointerDownEvent e) {
    _pressed = e.position;
    _inBox = _box?.isActive ?? false;
  }

  @override
  Widget build(BuildContext context) => Listener(onPointerDown: _press, child: super.build(context));

  @override
  Future<T?> push<T extends Object?>(Route<T> route) {
    if (route is PageRouteBuilder<T> && !route.opaque) {
      final page = route.pageBuilder(context, kAlwaysCompleteAnimation, kAlwaysDismissedAnimation);
      if (page is PictureViewer) return super.push(PictureRoute<T>(page));
    }
    if (route is! ModalBottomSheetRoute<T>) return super.push(route);
    final buttons = elementsBelow(
      context,
      (w) => w is ComposerIconButton || w is ComposerPill || w is BackgroundPill,
      // What can be clicked of it: it is as wide as the chat itself.
    ).map((e) => e.widget is BackgroundPill ? elementsBelow(e, (w) => w is GestureDetector).first : e);
    final pressed = buttons.where((e) {
      final box = e.renderObject! as RenderBox;
      return box.attached && (Offset.zero & box.size).contains(box.globalToLocal(_pressed));
    }).firstOrNull;
    final button = _button = pressed ?? (_inBox && (_button?.mounted ?? false) ? _button : null);
    final box = button?.renderObject as RenderBox?, all = context.findRenderObject()! as RenderBox;
    final at = box == null
        ? all.globalToLocal(_pressed) & Size.zero
        : MatrixUtils.transformRect(box.getTransformTo(all), Offset.zero & box.size);
    final it = _BoxRoute<T>(route.builder, at, button?.findAncestorStateOfType<PhoneChatState>());
    _box = it;
    return super.push(it);
  }
}

class _BoxRoute<T> extends PopupRoute<T> {
  _BoxRoute(this.sheet, this.at, this.chat);

  final WidgetBuilder sheet;
  final Rect at;
  final PhoneChatState? chat;

  @override
  Color? get barrierColor => null;
  @override
  bool get barrierDismissible => true;
  @override
  String? get barrierLabel => 'Close menu';
  @override
  Duration get transitionDuration => Duration.zero;

  @override
  Widget buildPage(BuildContext context, Animation<double> _, Animation<double> _) {
    final made = sheet(context), phone = made is ConstrainedBox ? made.child! : made;
    final (width, child) = switch (phone) {
      LiveModeSheet(:final chat) => (300.0, _ModeBox(chat, at)),
      LiveModelSheet(:final chat) => (300.0, _ModelBox(chat)),
      AddSheet(:final onPick) => (230.0, _AddBox(onPick, chat)),
      ProjectFileSheet(:final computer, :final root) => (360.0, _FilesBox(Place(computer, root ?? ''))),
      // It follows what runs, so it is made again with every change.
      Builder(:final builder) => (320.0, Builder(builder: (context) => _ofBuilder(builder(context)))),
      _ => (400.0, phone),
    };
    return Appear(
      around: at.center,
      child: CustomSingleChildLayout(
        delegate: _Over(at),
        child: Container(
          width: width,
          padding: const EdgeInsets.all(5),
          decoration: BoxDecoration(
            color: PdColors.high,
            border: Border.all(color: PdColors.outline),
            borderRadius: BorderRadius.circular(8),
            boxShadow: popShadows,
          ),
          child: Material(
            type: MaterialType.transparency,
            child: DefaultTextStyle(
              style: Tx.body,
              child: FocusScope(autofocus: true, child: child),
            ),
          ),
        ),
      ),
    );
  }
}

Widget _ofBuilder(Widget phone) => switch (phone) {
  BackgroundSheet(:final background, :final onPick) => _BackgroundBox(background, onPick),
  _ => phone,
};

/// Above the button; below it when there is more room.
class _Over extends SingleChildLayoutDelegate {
  const _Over(this.at);

  final Rect at;

  bool _up(Size all) => at.top >= all.height - at.bottom;

  @override
  BoxConstraints getConstraintsForChild(BoxConstraints c) {
    final all = c.biggest, room = (_up(all) ? at.top : all.height - at.bottom) - 14;
    return BoxConstraints.loose(Size(all.width - 16, room.clamp(80, 460)));
  }

  @override
  Offset getPositionForChild(Size all, Size it) => Offset(
    at.left.clamp(8, all.width - it.width - 8 < 8 ? 8 : all.width - it.width - 8),
    _up(all) ? at.top - 6 - it.height : at.bottom + 6,
  );

  @override
  bool shouldRelayout(_Over old) => old.at != at;
}

/// One choice: a mark, the words, and what it means under them.
class _Choice extends StatelessWidget {
  const _Choice(
    this.words, {
    super.key,
    required this.onTap,
    this.hint = '',
    this.picked,
    this.danger = false,
    this.icon,
    this.sign,
    this.first = false,
  });

  final String words, hint;
  final VoidCallback? onTap;

  /// Null: nothing to be picked here, it does something.
  final bool? picked;
  final bool danger;
  final String? icon;

  /// As on the button that opened the box; what is picked is told at the end.
  final IconData? sign;

  /// Has the keyboard when the box opens.
  final bool first;

  @override
  Widget build(BuildContext context) => Tap(
    onTap: onTap,
    selected: picked,
    autofocus: first,
    radius: 5,
    builder: (context, s) => Container(
      padding: const EdgeInsets.fromLTRB(8, 5, 8, 5),
      decoration: BoxDecoration(color: s.hovered ? Ink.hover : null, borderRadius: BorderRadius.circular(5)),
      child: Row(
        crossAxisAlignment: CrossAxisAlignment.start,
        spacing: 8,
        children: [
          SizedBox(
            width: 14,
            height: 18,
            child: Center(
              child: switch ((picked, icon)) {
                _ when sign != null => Icon(sign, size: 15, color: danger ? Ink.bad : Ink.muted),
                (true, _) => PdIcon(Ic.check, size: 12, color: context.accent.main),
                (_, final icon?) => PdIcon(icon, size: 14, color: Ink.muted),
                _ => null,
              },
            ),
          ),
          Expanded(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Text(words, style: danger ? Tx.row.copyWith(color: Ink.bad) : Tx.row),
                if (hint.isNotEmpty) Text(hint, style: Tx.tiny),
              ],
            ),
          ),
          if (sign != null && picked == true)
            SizedBox(
              height: 18,
              child: Center(child: PdIcon(Ic.check, size: 12, color: context.accent.main)),
            ),
        ],
      ),
    ),
  );
}

Widget _line() => Container(height: 1, margin: const EdgeInsets.symmetric(vertical: 5), color: Ink.line);

class _ModeBox extends StatelessWidget {
  const _ModeBox(this.chat, this.at);

  final ChatRef chat;

  /// Its button.
  final Rect at;

  Future<void> _pick(BuildContext context, ModeChoice m, bool now) async {
    final picks = context.read<ComposerPicksCubit>(chat), window = context.window;
    Navigator.of(context).pop();
    if (now) return;
    if (m.danger &&
        !await askFirst(
          window,
          title: ComposerTexts.bypassTitle,
          text: ComposerTexts.bypassMessage,
          yes: ComposerTexts.bypassConfirm,
          danger: true,
          at: at,
        )) {
      return;
    }
    picks.pick({'op': 'ui_mode', 'mode': m.id}, 'mode', m.id);
  }

  @override
  Widget build(BuildContext context) {
    final meta = watchPickedMeta(context, chat, context.watch<ChatViewCubit>(chat).state.meta);
    final fixed = watchChatReadOnly(context, chat);
    return SingleChildScrollView(
      child: Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          for (final m in modeChoices(meta))
            _Choice(
              m.label,
              hint: m.hint,
              danger: m.danger,
              sign: modeIcon(m.id),
              picked: m.id == meta?['mode'],
              first: m.id == meta?['mode'],
              onTap: fixed ? null : () => _pick(context, m, m.id == meta?['mode']),
            ),
        ],
      ),
    );
  }
}

/// What runs in the background of the chat; a click goes to where it began.
class _BackgroundBox extends StatelessWidget {
  const _BackgroundBox(this.of, this.onPick);

  final ChatBackground of;
  final ValueChanged<String>? onPick;

  Widget _row(String id, String name, String what, {String time = '', bool command = false, double inset = 8}) => Tap(
    onTap: onPick == null ? null : () => onPick!(id),
    radius: 5,
    builder: (_, s) => Container(
      padding: EdgeInsets.fromLTRB(inset, 5, 8, 5),
      decoration: BoxDecoration(color: s.hovered ? Ink.hover : null, borderRadius: BorderRadius.circular(5)),
      child: Row(
        crossAxisAlignment: CrossAxisAlignment.start,
        spacing: 8,
        children: [
          SizedBox(
            height: 18,
            child: Center(
              child: Container(
                width: 6,
                height: 6,
                decoration: BoxDecoration(color: command ? PdColors.ok : PdColors.primary, shape: BoxShape.circle),
              ),
            ),
          ),
          Expanded(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Text(name, style: Tx.row, maxLines: 2, overflow: TextOverflow.ellipsis),
                if (what.isNotEmpty) Text(what, style: Tx.tiny, maxLines: 1, overflow: TextOverflow.ellipsis),
              ],
            ),
          ),
          if (time.isNotEmpty) Text(time, style: Tx.small),
        ],
      ),
    ),
  );

  @override
  Widget build(BuildContext context) => SingleChildScrollView(
    child: Column(
      mainAxisSize: MainAxisSize.min,
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Padding(
          padding: const EdgeInsets.fromLTRB(8, 4, 8, 5),
          child: Text(BackgroundSheet.title, style: Tx.small),
        ),
        for (final w in of.workflows) ...[
          _row(w.id, w.name, '${w.agents.length} active'),
          for (final (label, step) in w.agents) _row(w.id, label, step, inset: 22),
        ],
        for (final a in of.agents) _row(a.id, a.name, a.detail, time: shortDuration(a.elapsed ?? 0)),
        for (final c in of.commands) _row(c.id, c.name, '', time: shortDuration(c.elapsed ?? 0), command: true),
      ],
    ),
  );
}

class _ModelBox extends StatefulWidget {
  const _ModelBox(this.chat);

  final ChatRef chat;

  @override
  State<_ModelBox> createState() => _ModelBoxState();
}

class _ModelBoxState extends State<_ModelBox> {
  /// Open by itself when the model in use is one of them.
  bool? _opened;

  @override
  Widget build(BuildContext context) {
    final chat = widget.chat, picks = context.read<ComposerPicksCubit>(chat);
    final meta = watchPickedMeta(context, chat, context.watch<ChatViewCubit>(chat).state.meta);
    final fixed = watchChatReadOnly(context, chat), busy = isBusy(meta), effort = effortOf(meta), ultra = ultraOn(meta);
    final models = modelChoices(meta), levels = effortLevels(meta), canEffort = !fixed && !busy;
    final old = models.where((m) => m.earlier);
    final showOld = _opened ?? old.any((m) => isCurrentModel(meta, m.value));
    Widget model(ModelChoice m) {
      final now = isCurrentModel(meta, m.value);
      return _Choice(
        m.title,
        key: ValueKey(m.value),
        hint: m.sub,
        picked: now,
        first: now,
        onTap: fixed
            ? null
            : () {
                if (!now) picks.pick({'op': 'ui_model', 'model': m.value}, 'model', m.value);
                Navigator.of(context).pop();
              },
      );
    }

    return SingleChildScrollView(
      child: Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          for (final m in models)
            if (!m.earlier) model(m),
          if (old.isNotEmpty)
            _Choice(
              'Earlier versions',
              icon: showOld ? Ic.down : Ic.right,
              onTap: () => setState(() => _opened = !showOld),
            ),
          if (showOld)
            for (final m in old) model(m),
          if (levels.isNotEmpty) ...[
            _line(),
            Padding(
              padding: const EdgeInsets.fromLTRB(8, 2, 8, 6),
              child: Text(busy ? 'Effort (${ComposerTexts.effortBusy})' : 'Effort', style: Tx.small),
            ),
            Padding(
              padding: const EdgeInsets.fromLTRB(8, 0, 8, 6),
              child: Wrap(
                spacing: 5,
                runSpacing: 5,
                children: [
                  for (final (id, words) in [(null, 'Auto'), for (final l in levels) (l.id, l.label)])
                    _Pill(
                      words,
                      on: id == effort,
                      onTap: canEffort && id != effort
                          ? () => picks.pick({'op': 'ui_effort', 'level': id ?? 'auto'}, 'effort', id)
                          : null,
                    ),
                ],
              ),
            ),
          ],
          if (ultraOffered(meta))
            Padding(
              padding: const EdgeInsets.fromLTRB(8, 2, 8, 6),
              child: Row(
                children: [
                  Expanded(child: Text(ComposerTexts.ultracode, style: Tx.row)),
                  Switcher(
                    name: ComposerTexts.ultracode,
                    on: ultra,
                    onChanged: canEffort
                        ? (on) => picks.pick({'op': 'ui_effort', 'level': 'ultracode', 'on': on}, 'ultra', on)
                        : null,
                  ),
                ],
              ),
            ),
        ],
      ),
    );
  }
}

class _Pill extends StatelessWidget {
  const _Pill(this.words, {required this.on, required this.onTap});

  final String words;
  final bool on;
  final VoidCallback? onTap;

  @override
  Widget build(BuildContext context) => Tap(
    onTap: onTap,
    selected: on,
    builder: (context, s) => Container(
      padding: const EdgeInsets.symmetric(horizontal: 9, vertical: 3),
      decoration: BoxDecoration(
        color: on ? context.accent.box : (s.hovered ? Ink.hover : null),
        border: Border.all(color: on ? context.accent.main : PdColors.border),
        borderRadius: BorderRadius.circular(6),
      ),
      child: Text(words, style: on || onTap != null ? Tx.row : Tx.rowMuted),
    ),
  );
}

class _AddBox extends StatelessWidget {
  const _AddBox(this.onPick, this.chat);

  final ValueChanged<AddChoice>? onPick;
  final PhoneChatState? chat;

  @override
  Widget build(BuildContext context) => Column(
    mainAxisSize: MainAxisSize.min,
    crossAxisAlignment: CrossAxisAlignment.stretch,
    children: [
      _Choice(
        'Photos or files…',
        icon: Ic.doc,
        first: true,
        onTap: () {
          Navigator.of(context).pop();
          chat?.pickFiles();
        },
      ),
      _Choice(
        'File in this project…',
        icon: Ic.folder,
        onTap: () {
          Navigator.of(context).pop();
          onPick?.call(AddChoice.projectFile);
        },
      ),
    ],
  );
}

/// Type a part of the name; Enter takes the first, the arrows go on.
class _FilesBox extends StatefulWidget {
  const _FilesBox(this.place);

  final Place place;

  @override
  State<_FilesBox> createState() => _FilesBoxState();
}

class _FilesBoxState extends State<_FilesBox> {
  final _query = TextEditingController();
  int _at = 0;

  @override
  void dispose() {
    _query.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final all = context.select((FilesCubit f) => f.of(widget.place)), q = _query.text.trim().toLowerCase();
    final found = [
      for (final p in all.paths)
        if (p.toLowerCase().contains(q)) p,
    ]..sort((a, b) => a.toLowerCase().compareTo(b.toLowerCase()));
    void take(String path) => Navigator.of(context).pop(path);
    void step(int by) => setState(() => _at = found.isEmpty ? 0 : (_at + by) % found.length);
    return CallbackShortcuts(
      bindings: {
        const SingleActivator(LogicalKeyboardKey.arrowDown): () => step(1),
        const SingleActivator(LogicalKeyboardKey.arrowUp): () => step(-1),
      },
      child: Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Field(
            controller: _query,
            hint: 'Find a file',
            name: 'Find a file',
            height: Sz.searchField,
            autofocus: true,
            onChanged: (_) => setState(() => _at = 0),
            onSubmitted: (_) => found.isEmpty ? null : take(found[_at]),
          ),
          const SizedBox(height: 5),
          if (found.isEmpty)
            Padding(
              padding: const EdgeInsets.all(8),
              child: Text('No files found.', style: Tx.rowMuted),
            )
          else
            Flexible(
              child: ListView.builder(
                shrinkWrap: true,
                itemCount: found.length,
                itemExtent: 34,
                itemBuilder: (context, i) {
                  final path = found[i], cut = path.lastIndexOf('/');
                  return Tap(
                    onTap: () => take(path),
                    label: path,
                    focusable: false,
                    radius: 5,
                    builder: (context, s) => Container(
                      padding: const EdgeInsets.symmetric(horizontal: 8),
                      decoration: BoxDecoration(
                        color: s.hovered || i == _at ? Ink.hover : null,
                        borderRadius: BorderRadius.circular(5),
                      ),
                      child: Row(
                        spacing: 8,
                        children: [
                          FileIcon(path),
                          Text(path.substring(cut + 1), style: ui(14)),
                          Expanded(
                            child: Text(
                              cut < 0 ? '' : path.substring(0, cut),
                              style: Tx.small,
                              maxLines: 1,
                              overflow: TextOverflow.ellipsis,
                            ),
                          ),
                        ],
                      ),
                    ),
                  );
                },
              ),
            ),
        ],
      ),
    );
  }
}
