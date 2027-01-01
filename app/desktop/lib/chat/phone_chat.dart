// The phone app's chat as it is, for any width of a pane, and what a Mac adds
// around it: Enter sends, Esc and ⌃C stop, the arrows bring back earlier
// messages, ⇧Tab changes the mode, links open in a pane, a right click, copy
// with line breaks, find, and pictures and files pasted or dropped in the
// message.

import 'dart:async';

import 'package:flutter/gestures.dart' show kSecondaryButton;
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';
import 'package:material_ui/material_ui.dart' show SelectionArea;
import 'package:playdown_mobile/app/di/di.dart';
import 'package:playdown_mobile/data/cubits.dart' show ChatSync, ChatViewCubit;
import 'package:playdown_mobile/features/composer/attachments.dart' show AttachLimits, PickedMedia, addAttachments;
import 'package:playdown_mobile/features/composer/composer_cubits.dart' show ComposerPicksCubit;
import 'package:playdown_mobile/features/composer/drafts.dart' show draftKey;
import 'package:playdown_mobile/features/composer/live_meta.dart' show modeChoices;
import 'package:playdown_mobile/features/composer/project_files.dart' show insertMention;
import 'package:playdown_mobile/features/composer/unsent_files.dart' show UnsentFiles;
import 'package:playdown_mobile/ui/chat/chat.dart' show Composer, ComposerSendMode, LiveChatBody;

import '../data/models.dart';
import '../files/path_drag.dart';
import '../files/text_marks.dart';
import '../kit/kit.dart';
import '../sessions/actions.dart' show endNow;
import '../state/drops.dart';
import '../state/panes.dart';
import '../state/touch.dart';
import '../state/window.dart';
import '../state/windows.dart';
import '../state/work.dart';
import '../voice/voice.dart' show chatPressed;
import 'chat_look.dart';
import 'chat_probe.dart';
import 'copy_text.dart';
import 'find.dart';
import 'list_lines.dart';
import 'message_menu.dart';
import 'recall.dart';
import 'typing.dart';

class PhoneChat extends StatefulWidget {
  const PhoneChat(this.session, {super.key, this.pattern, this.hit});

  final SessionRef session;

  /// What is looked for, and the hit one is at.
  final Pattern? pattern;
  final ChatHit? hit;

  @override
  State<PhoneChat> createState() => PhoneChatState();
}

class PhoneChatState extends State<PhoneChat> {
  /// Its message field needs this much; in a narrower pane the chat is cut off
  /// at the right.
  static const _least = 260.0;

  final _body = GlobalKey(), _marks = GlobalKey();

  /// Around all of it, to tell whether the keyboard is in here.
  final _inside = FocusNode(debugLabel: 'Chat', canRequestFocus: false, skipTraversal: true);
  late final _lines = LinesDelegate(() => _body.currentContext?.findRenderObject());

  @override
  void initState() {
    super.initState();
    useDeskChatLook();
    FocusManager.instance
      ..addEarlyKeyEventHandler(_key)
      ..addLateKeyEventHandler(_unused);
    FinderDrops.add(_fromFinder);
    chatShown(this, () => widget.session, () => _composer?.focusNode);
    WidgetsBinding.instance.addPostFrameCallback((_) => _tell());
  }

  @override
  void didUpdateWidget(PhoneChat oldWidget) {
    super.didUpdateWidget(oldWidget);
    final old = oldWidget;
    if (old.session != widget.session) _forget();
    if ((widget.pattern == null) != (old.pattern == null)) {
      WidgetsBinding.instance.addPostFrameCallback((_) => _tell());
    }
    final hit = widget.hit;
    if (hit == null || hit == old.hit && widget.pattern == old.pattern) return;
    WidgetsBinding.instance.addPostFrameCallback((_) {
      final body = _body.currentContext;
      final list = body == null ? null : chatList(body)?.controller;
      if (hit.ix == null) return list?.follow();
      // Its turn may be longer than the pane.
      list?.revealTurn(hit.ix!).then((there) {
        if (!there || !mounted || widget.hit != hit) return;
        (_marks.currentContext?.findRenderObject() as RenderMarkedWords?)?.showCurrent();
      });
    });
  }

  @override
  void dispose() {
    FocusManager.instance
      ..removeEarlyKeyEventHandler(_key)
      ..removeLateKeyEventHandler(_unused);
    FinderDrops.remove(_fromFinder);
    chatHidden(this);
    _forget();
    _inside.dispose();
    _lines.dispose();
    super.dispose();
  }

  /// What the chat has to know of the Mac around it.
  void _tell() {
    final body = _body.currentContext, ui = body == null ? null : chatList(body)?.ui;
    if (ui == null) return;
    ui.hasSelection = () => _lines.getSelectedContent()?.plainText.isNotEmpty ?? false;
    // A hit can be in a part that is folded.
    ui.unfolded = widget.pattern != null;
  }

  /// In the message field. On the phone Enter makes a new line; here it sends,
  /// and Shift+Enter makes the new line.
  KeyEventResult _key(KeyEvent e) {
    if (e is KeyUpEvent || !_keys.contains(e.logicalKey)) return KeyEventResult.ignored;
    final at = FocusManager.instance.primaryFocus?.context, composer = at?.findAncestorWidgetOfExactType<Composer>();
    if (composer == null || at!.findAncestorStateOfType<PhoneChatState>() != this) return KeyEventResult.ignored;
    final text = composer.controller, keys = HardwareKeyboard.instance;
    // Enter picks a word of a Japanese or Chinese keyboard.
    if (text == null || text.value.composing.isValid && !text.value.composing.isCollapsed) {
      return KeyEventResult.ignored;
    }
    final field = at.findAncestorStateOfType<EditableTextState>(), others = keys.isMetaPressed || keys.isAltPressed;
    if (e.logicalKey == LogicalKeyboardKey.tab) {
      if (!keys.isShiftPressed || others || keys.isControlPressed || !composer.enabled) return KeyEventResult.ignored;
      return _nextMode(e is KeyDownEvent);
    }
    if (e.logicalKey == LogicalKeyboardKey.arrowUp || e.logicalKey == LogicalKeyboardKey.arrowDown) {
      if (keys.isShiftPressed || others || keys.isControlPressed || !composer.enabled || field == null) {
        return KeyEventResult.ignored;
      }
      return _earlier(field, up: e.logicalKey == LogicalKeyboardKey.arrowUp);
    }
    if (keys.isShiftPressed) {
      // As typed: the field scrolls to the caret, ⌘Z takes it back, and
      // onChanged is told.
      field?.userUpdateTextEditingValue(withNewLine(text.value), SelectionChangedCause.keyboard);
      return KeyEventResult.handled;
    }
    if (others || keys.isControlPressed) return KeyEventResult.ignored;
    final something = text.text.trim().isNotEmpty || composer.attachments.isNotEmpty;
    if (e is KeyDownEvent && composer.enabled && something && composer.sendMode == ComposerSendMode.send) {
      composer.onSend?.call(text.text);
    }
    return KeyEventResult.handled;
  }

  static final _keys = {
    LogicalKeyboardKey.enter,
    LogicalKeyboardKey.numpadEnter,
    LogicalKeyboardKey.tab,
    LogicalKeyboardKey.arrowUp,
    LogicalKeyboardKey.arrowDown,
  };

  /// The next permission mode, as ⇧Tab does in Claude Code's terminal. Bypass
  /// is only picked in the menu, where it asks first.
  KeyEventResult _nextMode(bool pressed) {
    final chat = widget.session.chat, meta = context.read<ChatViewCubit>(chat).state.meta;
    final modes = [
      for (final m in modeChoices(meta))
        if (!m.danger) m.id,
    ];
    if (modes.isEmpty) return KeyEventResult.ignored;
    if (pressed) {
      final picks = context.read<ComposerPicksCubit>(chat);
      final next = modes[(modes.indexOf('${picks.state['mode'] ?? meta?['mode']}') + 1) % modes.length];
      picks.pick({'op': 'ui_mode', 'mode': next}, 'mode', next);
    }
    return KeyEventResult.handled;
  }

  /// The arrow up on the first line and down on the last one, as they are on
  /// screen: an earlier message, or the draft again.
  KeyEventResult _earlier(EditableTextState field, {required bool up}) {
    final now = field.textEditingValue, drawn = field.renderEditable;
    if (!now.selection.isValid || !now.selection.isCollapsed) return KeyEventResult.ignored;
    final edge = drawn.getLocalRectForCaret(TextPosition(offset: up ? 0 : now.text.length));
    final caret = drawn.getLocalRectForCaret(now.selection.extent);
    if ((caret.top - edge.top).abs() > drawn.preferredLineHeight / 2) return KeyEventResult.ignored;
    final chat = widget.session.chat, view = context.read<ChatViewCubit>(chat).state;
    final text = context
        .read<Recall>(chat)
        .step(
          now.text,
          up: up,
          sent: sentIn(view),
          older: view.olderAvailable ? () => unawaited(context.read<ChatSync>(chat).loadOlder()) : null,
        );
    if (text == null) return KeyEventResult.ignored;
    field.userUpdateTextEditingValue(
      TextEditingValue(
        text: text,
        selection: TextSelection.collapsed(offset: text.length),
      ),
      SelectionChangedCause.keyboard,
    );
    return KeyEventResult.handled;
  }

  Composer? get _composer {
    final body = mounted ? _body.currentContext : null;
    return body == null ? null : composerIn(body);
  }

  /// The keyboard is in this chat; or nothing particular has it and this is the
  /// one in front.
  bool get _isTyped {
    final at = FocusManager.instance.primaryFocus;
    if (at == null || at.ancestors.contains(_inside)) return at != null;
    final w = context.window.state;
    return _inside.ancestors.contains(at) &&
        context.read<WindowsCubit>().state.active == context.windowId &&
        w.view == MainView.work &&
        w.popup == null &&
        w.tab == ChatTab(widget.session);
  }

  /// From when this turn was asked to stop until it has.
  StreamSubscription<Object?>? _stopping;

  /// A second ⌃C until then ends the session.
  Timer? _again;

  void _stop() {
    final chat = context.read<ChatViewCubit>(widget.session.chat);
    _stopping ??= chat.stream.listen((v) => v.meta?['busy'] == true ? null : _forget());
    context.read<SessionsCubit>().stop(widget.session);
  }

  void _forget() {
    _again?.cancel();
    _stopping?.cancel();
    _stopping = null;
  }

  /// Esc and ⌃C that nothing else wanted, as in Claude Code's terminal: both
  /// stop the turn. When there is none ⌃C clears the message (⌘Z and the arrow
  /// up bring it back), and with nothing to clear a second one ends the session.
  /// A turn that does not stop does not keep one from that.
  KeyEventResult _unused(KeyEvent e) {
    final keys = HardwareKeyboard.instance;
    if (e is! KeyDownEvent || keys.isMetaPressed || keys.isAltPressed || keys.isShiftPressed) {
      return KeyEventResult.ignored;
    }
    final isEsc = e.logicalKey == LogicalKeyboardKey.escape && !keys.isControlPressed;
    final isStop = e.logicalKey == LogicalKeyboardKey.keyC && keys.isControlPressed;
    if (!isEsc && !isStop || !mounted || !_isTyped) return KeyEventResult.ignored;
    final composer = _composer, text = composer?.controller, ref = widget.session;
    // Only to look at; or Esc is for a word of a Japanese or Chinese keyboard.
    if (!(composer?.enabled ?? true) ||
        (text?.value.composing.isValid ?? false) && !text!.value.composing.isCollapsed) {
      return KeyEventResult.ignored;
    }
    final busy = context.read<ChatViewCubit>(ref.chat).state.meta?['busy'] == true;
    if (busy && (isEsc || _stopping == null)) {
      _stop();
    } else if (isEsc) {
      return KeyEventResult.ignored;
    } else if (composer != null && (text!.text.isNotEmpty || composer.attachments.isNotEmpty)) {
      context.read<Recall>(ref.chat).clear(text.text, sentIn(context.read<ChatViewCubit>(ref.chat).state));
      text.clear();
      composer.onChanged?.call('');
      unawaited(context.read<UnsentFiles>().write(draftKey(ref.chat), const []));
    } else if (_again?.isActive ?? false) {
      _again!.cancel();
      endNow(context.deps, ref);
    } else {
      // As long as the words are there.
      _again = Timer(const Duration(milliseconds: 2600), () {});
      final behind = !busy && context.read<SessionsCubit>().find(ref)?.state == SessionState.work;
      context.window.toast('Press ⌃C again to end the session${behind ? ' and stop what runs in the background' : ''}');
    }
    return KeyEventResult.handled;
  }

  void _menu(Offset at) {
    final body = _body.currentContext;
    if (body == null) return;
    int? mine;
    for (final MapEntry(:key, :value) in (chatList(body)?.ui?.bubbles ?? const <String, BuildContext>{}).entries) {
      final box = value.mounted ? value.findRenderObject() as RenderBox? : null;
      if (box != null && box.attached && (Offset.zero & box.size).contains(box.globalToLocal(at))) {
        mine = int.tryParse(key);
      }
    }
    showMessageMenuAt(
      context,
      widget.session,
      at,
      link: linkUnder(body, at),
      selected: _lines.getSelectedContent()?.plainText ?? '',
      word: wordUnder(body, at),
      mine: mine,
    );
  }

  /// Anywhere on the chat: the paths go in the message.
  bool _fromFinder(String windowId, Offset at, List<String> paths) {
    final box = mounted && context.window.id == windowId ? context.findRenderObject() as RenderBox? : null;
    // Behind another view.
    if (box != null && context.window.state.view != MainView.work) return false;
    if (box == null || !box.attached || !(Offset.zero & box.size).contains(box.globalToLocal(at))) return false;
    _drop(paths);
    return true;
  }

  late final _paste = _PasteAction(_pasted);

  Future<bool> _pasted() => _add((mac) => mac.pasted());

  /// Files picked in the Mac's own window.
  Future<void> pickFiles() => _add((mac) => mac.pickFiles(AttachLimits.maxFiles));

  /// Pictures go with the message, other files as their paths; false: nothing.
  Future<bool> _add(Future<Pasted?> Function(NativeWindows mac) from) async {
    final composer = _body.currentContext == null ? null : composerIn(_body.currentContext!);
    if (composer == null || !composer.enabled) return false;
    final unsent = context.read<UnsentFiles>(), window = context.window, key = draftKey(widget.session.chat);
    final got = await from(context.read<NativeWindows>());
    if (got == null) return false;
    if (got.pictures.isNotEmpty) {
      final (files, problem) = addAttachments(await unsent.read(key), [
        for (final (name, bytes) in got.pictures) PickedMedia(name: name, bytes: bytes),
      ]);
      // The message field follows this list.
      await unsent.write(key, files);
      if (problem != null) window.toast(problem, bad: true);
    }
    if (mounted && got.paths.isNotEmpty) _drop(got.paths);
    return true;
  }

  /// What was said, in the message.
  bool _say(String words) {
    final composer = mounted && _body.currentContext != null ? composerIn(_body.currentContext!) : null;
    final text = composer?.controller;
    if (text == null) return false;
    final now = text.text, put = now.isEmpty || now.trimRight() != now ? words : ' $words';
    text.value = TextEditingValue(
      text: '$now$put',
      selection: TextSelection.collapsed(offset: now.length + put.length),
    );
    composer!.onChanged?.call(text.text);
    composer.focusNode?.requestFocus();
    return true;
  }

  void _drop(List<String> paths) {
    final composer = composerIn(_body.currentContext!), text = composer?.controller;
    if (text == null) return;
    for (final p in paths) {
      text.value = insertMention(text.value, p);
    }
    composer!.onChanged?.call(text.text);
    composer.focusNode?.requestFocus();
  }

  @override
  Widget build(BuildContext context) => Focus(
    focusNode: _inside,
    // Else the words, when they have the keyboard, use it up.
    onKeyEvent: (_, e) => e.logicalKey == LogicalKeyboardKey.escape ? _unused(e) : KeyEventResult.ignored,
    child: LayoutBuilder(
      builder: (context, box) {
        final width = box.maxWidth < _least ? _least : box.maxWidth, hit = widget.hit;
        return ClipRect(
          // The phone's status mark rests with the others.
          child: ValueListenableBuilder(
            valueListenable: awake,
            builder: (context, on, child) => MediaQuery(
              data: MediaQuery.of(context).copyWith(disableAnimations: on ? null : true),
              child: child!,
            ),
            child: OverflowBox(
              alignment: Alignment.topLeft,
              minWidth: width,
              maxWidth: width,
              child: Stack(
                fit: StackFit.expand,
                children: [
                  MarkedWords(
                    key: _marks,
                    pattern: widget.pattern,
                    covered: true,
                    current: hit?.nth ?? -1,
                    currentIn: hit == null
                        ? null
                        : () => _body.currentContext == null ? const [] : drawnTurn(_body.currentContext!, hit.ix),
                    child: Listener(
                      onPointerDown: (e) {
                        chatPressed = _say;
                        if (e.buttons != kSecondaryButton) return;
                        // In a text field: its own menu.
                        if (_inField(e.position)) return;
                        // The word under the mouse is selected first.
                        WidgetsBinding.instance.addPostFrameCallback((_) => mounted ? _menu(e.position) : null);
                        WidgetsBinding.instance.scheduleFrame();
                      },
                      child: RawGestureDetector(
                        gestures: {
                          LinkTaps: GestureRecognizerFactoryWithHandlers<LinkTaps>(
                            () => LinkTaps(
                              isLink: (at) =>
                                  _body.currentContext != null && linkUnder(_body.currentContext!, at) != null,
                              onTap: (at) {
                                final link = linkUnder(_body.currentContext!, at);
                                if (link == null) return;
                                openLink(
                                  this.context,
                                  widget.session,
                                  link,
                                  show: HardwareKeyboard.instance.isMetaPressed,
                                );
                              },
                            ),
                            (_) {},
                          ),
                        },
                        child: SelectionArea(
                          contextMenuBuilder: (_, _) => const SizedBox.shrink(),
                          child: SelectionContainer(
                            delegate: _lines,
                            child: KeyedSubtree(
                              key: _body,
                              // The phone's message field takes the keyboard from
                              // whatever has it when a tap ends outside the field.
                              // With a surface of its own it hears only of the chat,
                              // not of a click in the editor or the terminal.
                              child: TapRegionSurface(
                                child: Actions(
                                  actions: {
                                    PasteTextIntent: _paste,
                                    ExtendSelectionVerticallyToAdjacentLineIntent: _UpDown(),
                                  },
                                  child: LiveChatBody(
                                    key: ValueKey(widget.session),
                                    chat: widget.session.chat,
                                    // The phone's own rule: a centred column once there is room.
                                    centeredWidth: width > 780 ? 740 : null,
                                  ),
                                ),
                              ),
                            ),
                          ),
                        ),
                      ),
                    ),
                  ),
                  Positioned(left: 0, right: 0, bottom: 0, height: 118, child: _DropHere(onDrop: _drop)),
                ],
              ),
            ),
          ),
        );
      },
    ),
  );

  bool _inField(Offset at) {
    final body = _body.currentContext;
    if (body == null) return false;
    for (final e in elementsBelow(body, (w) => w is EditableText)) {
      final box = e.renderObject! as RenderBox;
      if (box.attached && (Offset.zero & box.size).contains(box.globalToLocal(at))) return true;
    }
    return false;
  }
}

/// The arrows up and down in a text field of the chat: the field's own. The
/// SelectionArea around it means to leave them to the field too, but its action
/// (_NonOverrideAction in Flutter 3.50) is of a narrower type and throws.
class _UpDown extends Action<DirectionalCaretMovementIntent> {
  @override
  void invoke(DirectionalCaretMovementIntent intent) => callingAction?.invoke(intent);
}

/// Paste in a text field of the chat: first what is not text.
class _PasteAction extends Action<PasteTextIntent> {
  _PasteAction(this._other);

  final Future<bool> Function() _other;

  @override
  void invoke(PasteTextIntent intent) {
    // The field's own; it is only known during this call.
    final text = callingAction;
    _other().then((done) => done ? null : text?.invoke(intent), onError: (_) => text?.invoke(intent));
  }
}

/// Over the message field while files are dragged there.
class _DropHere extends StatelessWidget {
  const _DropHere({required this.onDrop});

  final ValueChanged<List<String>> onDrop;

  @override
  Widget build(BuildContext context) => DragTarget<Object>(
    onWillAcceptWithDetails: (d) => pathsOf(d.data).isNotEmpty,
    onAcceptWithDetails: (d) => onDrop(pathsOf(d.data)),
    builder: (context, over, _) => over.isEmpty
        ? const SizedBox.expand()
        : IgnorePointer(
            child: Container(
              margin: const EdgeInsets.all(12),
              alignment: Alignment.center,
              decoration: BoxDecoration(
                color: context.accent.box.withValues(alpha: .9),
                border: Border.all(color: context.accent.main, width: 2),
                borderRadius: BorderRadius.circular(24),
              ),
              child: Text('Add to message', style: Tx.strong),
            ),
          ),
  );
}
