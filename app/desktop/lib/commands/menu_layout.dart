// The order of the menus (board O2-Menus), by command id. A command that is
// not here still shows, at the end of the menu its group names: nobody has to
// come back to this list to be found.

const menuNames = ['File', 'Edit', 'View', 'Session', 'Terminal', 'Go', 'Window', 'Help'];

/// Each inner list is a group between two lines. '>recent' and '>theme' are
/// submenus, '>edit' and '>windows' are filled by the menu bar.
const menuLayout = <String, List<List<String>>>{
  'File': [
    ['window.new', 'place.open', '>recent'],
    ['file.new', 'file.newFolder', 'file.save'],
    ['tab.close', 'tab.closeOthers', 'tab.closeAll', 'window.close'],
  ],
  'Edit': [
    ['>edit'],
    ['edit.find', 'edit.findInFiles'],
    ['edit.formatJson', 'edit.minifyJson'],
  ],
  'View': [
    ['view.work', 'view.sessions', 'view.devices'],
    ['view.left', 'view.right', 'file.outline', 'view.dock'],
    ['file.preview', 'file.annotate', 'pane.splitRight', 'pane.splitDown'],
    ['zoom.in', 'zoom.out', 'zoom.reset', '>theme'],
  ],
  'Session': [
    ['agent.new', 'agent.newInTerminal', 'session.resume'],
    ['chat.asTerminal', 'chat.details', 'session.rename', 'session.end'],
    ['agent.skills', 'agent.setup', 'chat.voice', 'app.awake'],
  ],
  'Terminal': [
    ['terminal.new', 'terminal.split', 'terminal.unsplit', 'terminal.switchPane'],
    ['terminal.next', 'terminal.previous', 'terminal.focus'],
    ['terminal.find', 'terminal.clear'],
    ['terminal.rename', 'terminal.kill'],
  ],
  'Go': [
    ['go.search', 'go.file', 'go.command', 'go.line'],
    ['session.next', 'session.previous'],
    ['tab.next', 'tab.previous', '>tabs'],
    ['pane.next', 'pane.previous'],
  ],
  'Window': [
    ['window.minimize', 'window.zoom', 'window.moveTab'],
    ['window.front'],
    ['>windows'],
  ],
  'Help': [
    ['help.playdown', 'help.shortcuts', 'help.log'],
  ],
};
