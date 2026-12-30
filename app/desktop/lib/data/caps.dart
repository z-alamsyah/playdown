/// What the engine can do. The real one will say it in `hello` (`caps`).
class Caps {
  const Caps({this.group = true, this.setup = true});

  /// Other computers join this Mac, or it joins one. An engine without it: the
  /// app says "Coming soon".
  final bool group;

  /// It tells how Claude Code is installed and signed in here. Without it the
  /// start screen says nothing of it.
  final bool setup;
}
