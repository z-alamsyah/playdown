# Playdown for macOS

The UI of the approved design "Option B", on `playdown-engine`, which is inside the app: chats, terminals, files, meters, limits and groups are real, and what the engine cannot do yet is hidden. A development build without an engine runs on fictional sample data; a release has none.

- Behaviour: `docs/SPEC-playdown-desktop.md` (chapters 2 to 4)
- Look: `design/canvas-b/shots/boards/*.png`, exact sizes in `design/canvas-b/project/o2.css` and `o2a.css`
- Proven techniques: `docs/HASIL-desktop-0.md`, `experiments/`

`design/`, `docs/` and `experiments/` are read only, and so are the neighbours `../playdown-mobile` and `../playdown-engine`.

## Run and check

Only Flutter 3.50.4: in `../tools/flutter-3.50.4`, or set `FLUTTER` to its `bin/flutter`. The phone app (`playdown-apps`, branch `main`) must be in `../playdown-mobile`.

```sh
tool/check.sh files test/files       # analyze, then these tests, in your own copy
tool/check.sh files                  # all tests
NO_TESTS=1 tool/check.sh files       # analyze only
NAME='part of a test name' tool/check.sh files test/files
```

The first word is **your** name (`files`, `chat`, `sessions`, `devices`, `commands`). Work and check in parallel only this way: running `flutter` in the project itself makes agents fight over `.dart_tool`. Pictures land in the `shots` folder the script prints. Look at them next to the board. `flutter build macos` and starting the app: only when your task says so.

### With the engine

```sh
cargo build --features demo --manifest-path <playdown repo>/engine/Cargo.toml
tool/demo.sh <playdown-engine>       # dist/Playdown.app on the engine's demo mode
tool/real.sh <playdown-engine>       # the same on the engine itself: real terminals of this Mac
PLAYDOWN_DEMO_ENGINE=<playdown-engine> tool/check.sh engine test/engine
```

Demo mode has made-up projects and agents: no `claude`, none of your files, no port. The last line tests the data layer against it, and against the engine itself (`real_test.dart`); without the variable those tests are left out. Chats there (`chat_test.dart`) are with the made-up Claude Code of the engine's own tests, `engine/tests/claude.py`: `PLAYDOWN_TEST_CLAUDE` says where it is when this folder is not in the playdown repo.

Which engine it is, is a setting and never an `if` in the code: `PLAYDOWN_ENGINE_BIN` (else `playdown-engine` beside the app's binary, else the sample data, which a release does not have: `withSample` in `lib/state/sources.dart`) and `PLAYDOWN_ENGINE_HOME` (else `~/.playdown-next`, port 7424, so that the old Playdown can run beside it). `lib/engine/` replaces the cubits and the `SessionSource` of `lib/state/` with ones that ask the engine over its socket (`contract/CONTRACT.md` in the playdown repo); widgets do not know the difference. Terminals and chats are attached only while they are shown. A message that waits for Claude is also given to the engine (`lib/engine/waiting.dart`), so it is sent when the app is closed by then.

Other computers of the group are on the same socket: `lib/engine/nodes.dart` splits its lines, and `Engines` (`lib/engine/group.dart`) has one `Engine` for each computer. A terminal of another computer is called `<node>/t1` in the app. To see them, start the demo with `--scenario group`. What the contract lacks is hidden: backups of agent setup, removing speech to text, the `playdown` command, settings of the old Playdown.

A test of your area goes into `test/<your folder>/`:

```dart
import '../support/harness.dart';

testWindow('the outline opens', (tester) async {          // not testWidgets
  final app = await pumpWindow(tester);                    // the whole window, 1440 x 876
  app.run('file.outline');                                 // a command, by id
  await app.settle();                                      // not pumpAndSettle: a working session turns for ever
  await app.shot('files-outline');                         // a PNG with the Mac's fonts
  expect(app.window.state.fileView('src/api/paging.ts').outline, isTrue);
});
```

- `pumpPiece(tester, widget, size: …)`: one widget alone, in the scope of a window. Popups need `pumpWindow`: the layer they are in is there.
- Both take `theme: ThemePick.light` (or `dimmed`) and `setups: [put<X>(x)]` to replace something. `pumpWindow` also: `place: null` (start screen), `secondWindow: true` ("Window 2" of the design), `kind: WindowKind.settings, section: 'Editor'`.
- `app.read<SessionsCubit>()`: any cubit. The agent's answer takes 2.4 s: `await app.settle(const Duration(seconds: 3))`.

## Folders and owners

Change files only in your own folders. Need something elsewhere? Report it (`needsFromOthers`), or solve it inside your folder.

| Folder | What | Owner |
|---|---|---|
| `lib/files/` | `FilesColumn` (Files, Search), `FilePane` | 1 files |
| `lib/chat/`, `lib/terminal/` | `ChatPane`, `PhoneChat`; `TerminalPane`, `Dock` | 2 chat |
| `lib/sessions/`, `lib/activity/` | `SessionsPage`, `NewAgentPopover`; `ActivityColumn`, `SessionDetails` | 3 sessions |
| `lib/devices/`, `lib/settings/` | `DevicesPage`, `PairDialog`; `SettingsWindow` | 4 devices |
| `lib/commands/`, `lib/dialogs/` | menu bar, `CommandPalette`, shortcuts; start screen, engine states, place switcher, questions, quitting | 5 commands |
| `lib/shell/` | title bar, columns, panes, tab dragging, status bar, popup layer, native windows | foundation |
| `lib/state/`, `lib/data/`, `lib/kit/`, `lib/theme/` | see below | foundation |

Each area has one entry file (`lib/files/files.dart`, …) with its public widgets, already placed in the shell. **Their constructors are final; fill in the bodies** and add files beside them. `AreaPlaceholder` marks what is still empty. `commands.dart` in each folder registers the area's commands and is already called.

Put sample data that only you need in your own folder, state that only you need in a cubit of your own (`extends AppCubit<…>`, made in a `State` and closed in `dispose`) or in plain widget state.

What the entry widgets are given: columns and the dock get their size and the line at their edge from the shell. `SessionsPage` and `DevicesPage` fill everything between title bar and status bar, their own left column included (`Sz.leftWide`, `Sz.leftDevices`). `SettingsWindow` is a whole window with the traffic lights over its top left corner; wrap its top strip in `WindowDragArea` (`lib/shell/title_bar.dart`) so that it can be dragged.

## State

Everything is a cubit in one container (`Deps`, the phone app's; `package:playdown_mobile/app/di/di.dart`). Never add `BlocProvider`s.

```dart
context.read<SessionsCubit>().answer(ref, allow: true);          // in callbacks
context.watch<DevicesCubit>().state                              // in build, every change
context.select((FilesCubit f) => f.of(place).isUnsaved(path))    // in build, only this
```

One for the app (`lib/state/`):

| Cubit | Holds |
|---|---|
| `SessionsCubit` | `List<Session>`; `answer send stop rename end start resume`; lists: `state.inState(…)`, `.at(place)`, `.notAt(place)` |
| `HistoryCubit` | ended sessions; `SessionsCubit.resume(entry)` brings one back |
| `DevicesCubit` | computers, phones, tablets, browsers; `nameOf(node)`, `add remove change` |
| `LoadsCubit`, `LimitsCubit` | CPU and memory per node, limits of the plan |
| `PlacesCubit` | folders opened before |
| `FilesCubit` | per `Place`: `of(place).children(folder) .text(path) .isUnsaved(path)`; `edit save discard create createFolder move delete` |
| `TerminalsCubit` | terminals; `screen(id)` is the xterm `Terminal`; `open rename interrupt clear end` |
| `SettingsCubit` | typed `Setting`s; define your own as `const Setting('editor.minimap', true)`, with `keep: true` to have it after a restart |
| `ShortcutsCubit` | the user's own shortcuts |
| `EngineCubit` | `EngineState`; `state.covers` = nothing can be done until it is solved |
| `WindowsCubit` | open windows; `openWork(place)`, `openSettings(section)`, `numberOf(id)`, `windowOf(place)` |

One for each window, `WindowCubit`:

```dart
context.window.openFile('docs/plan.md', line: 12);
context.win((w) => w.fileView(path).outline)          // in build
```

`WindowState` has the folder (`place`, null = start screen), `view`, columns and widths, the dock, `panes`, `details` (the right column shows `SessionDetails`), `popup`, `toast`, and the switches of each open file (`FileView`: find, outline, annotate, preview, caret) and chat (`ChatView`: asTerminal, find, history). Those switches are there so that a menu or a shortcut can turn them.

Often needed: `openFile`, `openSession` (goes to its folder and tab, or its terminal), `openBeside`, `openTab(ChatTab(ref) | FileTab(path) | TerminalTab(id))`, `showTerminal`, `newTerminal`, `showDetails`, `show(MainView.sessions)`, `toast('Path copied')`, `toast('…', bad: true)`. Closing a tab: `closeTabs(…)` in `lib/dialogs/dialogs.dart`, which asks about unsaved text; closing a window or quitting: `requestClose`, `requestQuit` there.

A session is known by `SessionRef(node, id)`, a folder by `Place(node, path)`; a file by its path inside the folder. Two computers may have a session with the same id and a folder with the same path.

### Sample data

`lib/data/sample/`. `SampleEngine` is the truth for sessions and chats. It speaks the phone's chat protocol, so the phone's chat widget works on it: messages, permissions, questions, stop, model and mode are answered after 2.4 s. A message with the word "choose" gets a question back. Nothing moves by itself, so pictures are the same every time.

The chat is `PhoneChat(session)`. It is the phone's widget, never redrawn. Its microphone is ours (`lib/voice/voice.dart`): `macos/Runner/Recorder.swift` records in memory only, and the engine writes it down (`voice_transcribe`). Without an engine it is a pretend one.

## Popups, dialogs, menus

One popup at a time per window. Everything in `kit/popover.dart` and `kit/menu.dart` closes on Escape and on a click outside.

```dart
// A popover that points at a button. Anchor('name') around the button makes it findable from a shortcut.
window.open(Popup('newAgent', anchor: window.anchorOf('agent:3'), (_) => const NewAgentPopover()));   // builds a Popover
window.closePopup();

// Your own button: context.anchor is where the widget of that context is.
window.open(Popup('sort', anchor: context.anchor, (_) => const Popover(width: 220, child: …)));

// Dialogs
if (await askFirst(window, title: 'End “Fix paging”?', text: '…', yes: 'End session', danger: true)) …
final pick = await askChoice(window, title: 'Save paging.ts?', choices: ['Don’t save', 'Cancel', 'Save'], danger: 'Don’t save');
final name = await askText(window, title: 'Rename', text: 'plan.md');
window.open(Popup('mine', dim: true, (_) => const DialogFrame(title: …, actions: […], child: …)));

// Menus
showMenuAt(context, at, [MenuItem('Open', onTap: …), const MenuLine(), MenuItem.command(context, 'tab.close')]);
showMenuUnder(context, […], end: true);        // under the widget of context, along its right edge; up: true above it
```

Opened from another area: `openNewAgent(window)`, `openPairing(window)`, `openPalette(window, PaletteMode.files)`, `openPlaceSwitcher(window)`, `context.read<WindowsCubit>().openSettings('Shortcuts')`.

## Commands

Write a command once; menu bar, palette, shortcuts and the Settings list read it from the registry (`lib/state/commands.dart`).

```dart
all.add(Command('file.save', 'Save', group: 'File',
    shortcut: const SingleActivator(LogicalKeyboardKey.keyS, meta: true),
    enabled: (c) => c.state.file != null,
    run: (c) => …));                               // c.window, c.state, c.files, c.sessions, c.deps, …

context.run('file.save');                          // false when it is off
```

`group` is the menu it is in: Playdown, File, Edit, View, Session, Terminal, Go, Window, Help (Theme and Devices are only in the palette). Ids are `area.act` and must be unique; so must shortcuts, `test/state_test.dart` checks both and runs every command.

There now:

- shell: `window.new .close`, `tab.close .closeOthers .closeAll .next .previous .1 … .9`, `pane.splitRight .splitDown .next .previous`, `view.work .sessions .devices .left .right .dock`, `zoom.in .out .reset`, `theme.auto .dark .dimmed .light`, `app.awake`
- files: `file.save .outline .preview .annotate`, `edit.find .findInFiles`
- chat: `chat.asTerminal .history .details`; terminal: `terminal.new .split .unsplit .next .previous .kill`
- sessions: `agent.new .newInTerminal`, `session.next .previous .resume .rename .end`
- devices: `devices.pair`; settings: `app.settings`, `help.shortcuts`, `agent.setup`
- commands and dialogs: `go.search .file .command .line`, `place.open`, `app.quit`

`lib/commands/menu_layout.dart` has the order of the menu bar; a command that is not in it still shows at the end of its menu.

## Kit

`import '../kit/kit.dart';` brings all of it and the theme. `test/kit_test.dart` draws every control (`kit-dark.png`).

| | |
|---|---|
| Buttons | `Btn('Allow', kind: BtnKind.primary, small: true)`; kinds plain, primary, flat, danger. `IconBtn(Ic.close, 'Close')`: the name is the tooltip and what a screen reader says. `ToolBtn('Find', Ic.search, on: …)` for the row over a file or a chat (`Sz.toolRow` high) |
| Choices | `Seg`, `Switcher`, `StepperBox`, `SelectField` |
| Text | `Field`, `Field.filter`, `Kbd`, `SectionLabel('Needs you', count: 2)`, `BlockTitle('Limits', note: 'Max plan')` |
| Marks | `PdIcon(Ic.search)`, `StateGlyph(session.state)`, `StateGlyph.on()`, `FileIcon('plan.md')`, `FolderIcon('docs')`, `deviceIcon(kind)` |
| Lists | `SessionCard(session)`, and its parts `PlaceLine`, `AskLine`, `AskButtons` |
| Tabs | `StripGround`, `TabChip`, `StripBtn`, `KeepInView`, `ColumnTabs`, `UnsavedDot`; dragging in `shell/tab_drag.dart` |
| Meters | `Bar(.62)`, `Sparkline(points)` |
| Rest | `DragLine` (resize), `Tap` (the base of every control: hover, focus ring, Enter and Space, right click, double click), `Tip` |

Icons: all 200 of the design are in `kit/icon_paths.dart` by the names of the design. File icons are 96 shapes of Material Icon Theme (MIT) in `kit/file_icon_shapes.dart`, made by `tool/file_icons.py`; which file gets which is in `kit/file_icon.dart`.

## Colours, sizes, text

- `PdColors.*` (the phone's) for everything it has. `Ink.*` for the rest: `line pit dim muted warn bad codeNumber terminalBg terminalText hover scrim`. Outside the chat use `Ink.muted` and `Ink.warn`, not the ones of `PdColors`: in light they are darker, as in the design.
- `Ink` values are getters: read them in `build`, never keep them in a `const` or a `static`. Then dark, dim and light work by themselves.
- `ui(12.5, w: FontWeight.w600, color: …, line: 16)` and `mono(12)` make text styles from the CSS sizes; the usual ones have names in `Tx`.
- Sizes used by more than one area are in `Sz`.
- Icons and controls are named for screen readers. File names are shown whole, with extension and icon.

## Windows

`lib/shell/windows.dart` is the only file that uses Flutter's internal window API; the Mac side is `macos/Runner/AppDelegate.swift` and `WindowStyle.swift`. Everything else talks to `WindowsCubit` and `NativeWindows`. Closing the last window is quitting, with the same questions (`requestClose`).

What stays after a restart is in one file, `~/Library/Application Support/app.playdown.playdownDesktop/desktop.json` (`lib/state/keep.dart`): settings with `keep: true`, shortcuts, and the windows with their panes, tabs and dock (`lib/state/window_keep.dart`). macOS itself keeps the size and place of each window, by its id. Tests write nothing.

`macos/Runner/Services.swift` has Finder, the clipboard and notifications, behind `NativeWindows`. `lib/shell/notices.dart` decides what is told: an agent asks or is done, a command ended (off at first), and never what is in front while the app is used. Paste in a chat takes pictures and files (`PhoneChat`).

`macos/MenuBar/` is the icon in the menu bar: a small Swift program of its own in `Playdown.app/Contents/Helpers`, so it stays when the app is closed or killed. Xcode builds it (`build.sh`). The app shows it through `NativeWindows.menuBar` while "Keep running after quitting" is on, which it is from the start. It is a client of `engine.sock`, holds nothing, and ends with the engine, when that switch goes off, or after 10 seconds without an engine. One for each engine; a second one ends at once. While the app is not running it also tells what the app would tell: an agent asks or is done. A click on that opens the app at the session (`PLAYDOWN_OPEN`; an app that runs already hears it through `AppDelegate.asked`).

macOS takes about 8 MB for the first menu a program opens, and gives them back only when it ends. So when the menu was opened and nobody has touched the Mac for a minute, the icon starts another one in its place and ends (`MenuBar.renew`). With other icons to its left it may move there then. U12 in `engine/tests/memory.py` holds the new one to the 15 MB of the icon.

Its menu (`Status.swift`) also has the group this Mac is in, the devices that are online now, and "Keep this Mac awake" with the choices of the app. Each part is only there when the engine has it in `caps`. A Member shows its Master and no devices, as those come through the Master. A click on a computer or a device opens the app at its page. `test/engine/menu_bar_test.dart` builds the icon and reads its menu on an engine in demo mode.

"Start at login" is a LaunchAgent for that icon (`lib/engine/at_login.dart`), written only by an installed app on the usual home. The icon then waits two minutes for the engine.

Files that cannot be shown or saved like others are a `FileFact` (`lib/state/files.dart`). To see them open the folder `api`: `db/dump.sql`, `bin/api.bin`, `reports/load.html`, `LICENSE`, `deploy/prod.env.example`. Save for a person with `saveFile` (`lib/files/saving.dart`): it says what went wrong and nothing closes.

`Caps` (`lib/data/caps.dart`) says what the engine can do, from `caps` in its `hello`. What it cannot do is hidden, not greyed: `if (context.can(Cap.files, place.node))` in `build`; a command says what it needs in `_needs` (`lib/commands/registration.dart`), a section of Settings in `_needs` (`lib/settings/settings.dart`). The engine of today has all of them (`test/engine/real_test.dart`); one that has only terminals is in `test/caps_test.dart`. An engine of another build than the one in the app (`hello.engine.build`) is replaced as soon as nothing is open in it, or when the person says so (`LiveEngineCubit`). Without `group`, other computers show "Coming soon" (`test/soon_test.dart`).

Web links open in the browser (`openInBrowser`, `lib/state/links.dart`). Files dropped from Finder go to whoever registered with `FinderDrops` (`lib/state/drops.dart`): the chat and the file list.

`dist/Playdown.app` is the last release build, made by `tool/build_app.sh [<engine folder>]`: numbered (`version` in `pubspec.yaml`: 2.0.0+12 is build 12 of 2.0.0, and the script counts on by one each time), Apple silicon only, without debug names, with the engine inside (some 35 MB; the script fails above 45). The engine folder is `../../engine` in the playdown repo; give it elsewhere. At rest it uses some 60 MB when macOS opens it: `MallocSpaceEfficient` in `Info.plist` saves a third. Started from a terminal it does not have that, so measure with it set. `dist/symbols` holds the names of that build: `flutter symbolize -d dist/symbols/app.darwin-arm64.symbols -i <trace>` reads a crash of it. `lib/files/assets/mermaid.min.js.gz`: `gzip -9n` of the library.

Format with `dart format` (120 columns, set in `analysis_options.yaml`), only your own files.
