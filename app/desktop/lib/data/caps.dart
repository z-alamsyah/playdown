import 'package:flutter/widgets.dart';
import 'package:playdown_mobile/app/di/di.dart';

import 'sample/data.dart' show thisNode;

/// What an engine can have or not (contract, K6: `caps`). The app shows
/// nothing of what is not there, but for [group]: "Coming soon".
enum Cap {
  /// Agents as a chat, and past sessions. Without it they run in a terminal.
  chat,

  /// The tree, the editor, searching in files.
  files,

  /// CPU, memory and processes.
  load,

  /// Other computers join this Mac, or it joins one.
  group,

  /// Accounts and the limits of the plan.
  limits(ofThisMac: true),

  /// Keeping the Mac awake.
  awake(ofThisMac: true),

  /// Skills, rules and subagents.
  setup(ofThisMac: true),

  /// Newer versions of Playdown.
  update(ofThisMac: true),

  /// Speech to text.
  voice(ofThisMac: true);

  const Cap({this.ofThisMac = false});

  /// Asked of the engine here, also in a window on another computer.
  final bool ofThisMac;
}

/// What the engine of each computer can do. This one is the sample: all of it,
/// but for [without].
class Caps extends AppCubit<int> {
  Caps({this.without = const {}, this.imports = 'Theme, shortcuts, 2 devices'}) : super(0);

  final Set<Cap> without;

  /// What was taken over from the old Playdown; '' for nothing.
  final String imports;

  /// Also while it has not said it yet: hardly anything is missing as a rule.
  bool has(Cap cap, [String? node]) => !without.contains(cap);

  bool get group => has(Cap.group, thisNode);
}

extension CapsOf on BuildContext {
  /// In build: whether the engine of [node], else of this Mac, has [cap].
  bool can(Cap cap, [String? node]) => select((Caps c) => c.has(cap, node));
}
