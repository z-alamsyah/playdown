// What an area shows until its own agent has built it. Goes away with the last
// use.

import 'package:flutter/widgets.dart';

import '../kit/kit.dart';

class AreaPlaceholder extends StatelessWidget {
  const AreaPlaceholder(this.name, {super.key, this.ground});

  final String name;
  final Color? ground;

  @override
  Widget build(BuildContext context) => ColoredBox(
    color: ground ?? PdColors.bg,
    child: Center(
      child: Text(name, style: Tx.rowMuted, textAlign: TextAlign.center),
    ),
  );
}
