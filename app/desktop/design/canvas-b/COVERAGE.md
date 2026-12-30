# Coverage, all boards

813 inventory IDs, each with exactly one status; checked by script against the four inventory files (no unassigned, no duplicate, no unknown ID).

| Prefix | Inventory | drawn | behaviour | removed | unmerged | later | not needed | MISSING | total |
|---|---|---|---|---|---|---|---|---|---|
| S | 1-shell | 140 | 83 | 55 | 0 | 0 | 1 | 0 | 279 |
| C | 2-chat | 119 | 23 | 0 | 10 | 0 | 0 | 0 | 152 |
| E | 3-editor | 95 | 49 | 10 | 0 | 0 | 2 | 0 | 156 |
| P | 4-settings | 156 | 7 | 6 | 0 | 0 | 0 | 0 | 169 |
| N | 4-settings (section 2) | 39 | 11 | 7 | 0 | 0 | 0 | 0 | 57 |
| all | | 549 | 173 | 78 | 10 | 0 | 3 | 0 | 813 |

Spec decisions: D-30, D-31, D-33, D-34, D-35 drawn (O2-Computers, O2-Devices); D-32 behaviour (same screens as this computer).

Devices: phones, tablets, browsers and computers share one page, Devices (O2-Computers with a computer selected; O2-Devices with a phone and This Mac selected, and all states). P-061 to P-086 moved there from Settings; P-075 and P-076 are one popup with one QR code; N-043 is that page under its new name.

Master (user, 2026-12-30): the computer that shows the pairing code is the master; a computer that enters it joins. Phones and browsers pair with the master only. The desktop spec follows this (2.2, D-30 to D-35, R8.3); the engine spec is not ours, see docs/CATATAN-untuk-engine.md.

## MISSING


## Every ID

| ID | Item | Status | Board or reason |
|---|---|---|---|
| S-001 | Main window | drawn | O2-Main |
| S-002 | In-app title bar | drawn | O2-Main |
| S-003 | Title bar colour per window | drawn | O2-Settings |
| S-004 | New window | drawn | O2-Menus, O2-Window |
| S-005 | Native menu: Playdown (macOS) | drawn | O2-Menus |
| S-006 | Native menu: File | drawn | O2-Menus |
| S-007 | Native menu: Edit (macOS) | drawn | O2-Menus |
| S-008 | Native menu: Window (macOS) | drawn | O2-Menus |
| S-009 | Closing a window | drawn | O2-Dialogs |
| S-010 | Quitting | drawn | O2-Dialogs |
| S-011 | Launch state | behaviour |  |
| S-012 | Open from shell | behaviour |  |
| S-013 | CLI flags | behaviour |  |
| S-014 | Window opened by a paired device | behaviour |  |
| S-015 | App zoom | drawn | O2-Settings |
| S-016 | Theme | drawn | O2-Settings, O2-Menus |
| S-017 | Overall layout | drawn | O2-Main |
| S-018 | Start page | drawn | O2-Start |
| S-019 | Start page shortcut hints | drawn | O2-Start |
| S-020 | Start page Recent | drawn | O2-Start, O2-Window |
| S-021 | Start page behind the terminal | not needed | no start page sits behind the terminal; the dock stays under the editor and can be made taller |
| S-022 | Empty editor group | drawn | O2-Start |
| S-023 | Editor split panes | drawn | O2-Layout |
| S-024 | Drag ghost | drawn | O2-Layout |
| S-025 | Toast | drawn | O2-Dialogs |
| S-026 | Icon rail | drawn | O2-Main |
| S-027 | Rail: Files | drawn | O2-Main |
| S-028 | Rail: Servers | removed | SSH, spec |
| S-029 | Rail: Meters | drawn | O2-Main |
| S-030 | Rail: Outline | drawn | O2-Files |
| S-031 | Rail: Agent setup | drawn | O2-SetAgent |
| S-032 | Rail toggle rules | behaviour |  |
| S-033 | Stacked sections | drawn | O2-Main |
| S-034 | Fold a section | drawn | O2-MoreWork |
| S-035 | Files header title | drawn | O2-Main |
| S-036 | Collapse sidebar | drawn | O2-Main |
| S-037 | Resize sidebar | behaviour |  |
| S-038 | Outline list | drawn | O2-Files |
| S-039 | Open folder | drawn | O2-Start, O2-Window |
| S-040 | Header actions | drawn | O2-Main |
| S-041 | New file (header) | drawn | O2-Main |
| S-042 | New folder (header) | drawn | O2-Main |
| S-043 | Refresh | drawn | O2-MoreWork |
| S-044 | Close folder | removed | close folder: user decision, one folder per window |
| S-045 | Local + server roots | removed | SSH, spec |
| S-046 | Open folder on the server | removed | SSH, spec |
| S-047 | Loading state | drawn | O2-Tree |
| S-048 | Empty: no local folder | drawn | O2-Start, O2-Tree |
| S-049 | Empty: no server folder | removed | SSH, spec |
| S-050 | Error: cannot list | drawn | O2-Tree |
| S-051 | Empty folder | drawn | O2-Tree |
| S-052 | Very large folder | drawn | O2-Tree |
| S-053 | What the tree lists | drawn | O2-Tree |
| S-054 | Auto refresh | behaviour |  |
| S-055 | Reveal in explorer | behaviour |  |
| S-056 | Folder row | drawn | O2-Tree |
| S-057 | File row | drawn | O2-Tree |
| S-058 | HTML double-click | behaviour |  |
| S-059 | Multi-select: add | drawn | O2-Tree |
| S-060 | Multi-select: range | drawn | O2-Tree |
| S-061 | Clear multi-select | behaviour |  |
| S-062 | Rename by key | behaviour |  |
| S-063 | Delete by key | drawn | O2-Tree |
| S-064 | Copy path by key | drawn | O2-Dialogs |
| S-065 | Arrow keys | behaviour |  |
| S-066 | Row menu: Open in Browser | drawn | O2-Tree |
| S-067 | Row menu: Reveal | drawn | O2-Tree |
| S-068 | Row menu: Copy Path | drawn | O2-Tree |
| S-069 | Row menu: Copy Relative Path | drawn | O2-Tree |
| S-070 | Row menu: Rename… | drawn | O2-Tree |
| S-071 | Row menu: New File… | drawn | O2-Tree |
| S-072 | Row menu: New Folder… | drawn | O2-Tree |
| S-073 | Row menu: Compare with Selected | drawn | O2-Tree |
| S-074 | Row menu: Select for Compare | drawn | O2-Tree |
| S-075 | Row menu: Diff vs HEAD | removed | git, user |
| S-076 | Row menu: Delete | drawn | O2-Tree |
| S-077 | Row menu order | drawn | O2-Tree |
| S-078 | Selection menu | drawn | O2-Tree |
| S-079 | Tree background menu | behaviour |  |
| S-080 | Context menu widget | drawn | O2-Menus |
| S-081 | Start a drag | behaviour |  |
| S-082 | Move files in the tree | drawn | O2-Tree |
| S-083 | Refused moves | drawn | O2-Tree |
| S-084 | Local rows onto a server folder | removed | SSH, spec |
| S-085 | Drop files from the OS onto the tree | drawn | O2-Tree |
| S-086 | Drop files from the OS elsewhere | behaviour |  |
| S-087 | Drop a folder from the OS | behaviour |  |
| S-088 | Drop from the OS onto a server folder | removed | SSH, spec |
| S-089 | Upload progress | removed | SSH, spec |
| S-090 | Tab | drawn | O2-Layout |
| S-091 | Tab menu | drawn | O2-Layout |
| S-092 | Close a tab with unsaved edits | drawn | O2-Dialogs |
| S-093 | Close Others / Close All | drawn | O2-Menus |
| S-094 | Drag a tab to split | drawn | O2-Layout |
| S-095 | Drag a tab to another group | behaviour |  |
| S-096 | Reorder tabs | behaviour |  |
| S-097 | Virtual tabs | drawn | O2-FileViews |
| S-098 | Annotate switch | drawn | O2-Files |
| S-099 | Edit / preview button | drawn | O2-Files |
| S-100 | Split right button | drawn | O2-Layout |
| S-101 | Overlay behaviour | drawn | O2-Search |
| S-102 | Quick open | drawn | O2-Search |
| S-103 | Global search | drawn | O2-Search |
| S-104 | Global search results | drawn | O2-Search |
| S-105 | Global search states | drawn | O2-Search |
| S-106 | Global search limits | behaviour |  |
| S-107 | Command palette | drawn | O2-Search |
| S-108 | Palette: standard actions | drawn | O2-Search |
| S-109 | Palette: New agent terminal (<agent command>) | drawn | O2-MoreWork |
| S-110 | Palette: Split terminal / Split terminal: add a pane | drawn | O2-MoreWork |
| S-111 | Palette: arrange panes | drawn | O2-MoreWork |
| S-112 | Palette: Connect to server… | removed | SSH, spec |
| S-113 | Palette: Disconnect from <name> (closes its terminals here) | removed | SSH, spec |
| S-114 | Palette: Show <name>'s folder in the explorer | removed | SSH, spec |
| S-115 | Palette: Open a folder on <name>… | removed | SSH, spec |
| S-116 | Palette: New local terminal (on this computer) | removed | SSH, spec |
| S-117 | Palette: New worktree + agent… | removed | git, user |
| S-118 | Palette: Switch to worktree: <branch> | removed | git, user |
| S-119 | Palette: Remove worktree: <branch> | removed | git, user |
| S-120 | Palette: Close folder | removed | close folder: user decision, one folder per window |
| S-121 | Palette: Close <server>'s folder in the explorer | removed | SSH, spec |
| S-122 | Palette: Open recent: <name> | drawn | O2-Search |
| S-123 | Not in the palette | behaviour |  |
| S-124 | Open folder | behaviour |  |
| S-125 | Quick open (find file) | behaviour |  |
| S-126 | Search in files | behaviour |  |
| S-127 | Command palette | behaviour |  |
| S-128 | Save file | behaviour |  |
| S-129 | Go to line | behaviour |  |
| S-130 | Toggle edit / preview | behaviour |  |
| S-131 | Collapse / expand the sidebar | behaviour |  |
| S-132 | Show / hide Outline in the sidebar | behaviour |  |
| S-133 | Close tab | behaviour |  |
| S-134 | Close other tabs | behaviour |  |
| S-135 | Close all tabs | behaviour |  |
| S-136 | Split right | behaviour |  |
| S-137 | Next tab | behaviour |  |
| S-138 | Previous tab | behaviour |  |
| S-139 | Focus next group | behaviour |  |
| S-140 | Focus previous group | behaviour |  |
| S-141 | Zoom in | behaviour |  |
| S-142 | Zoom out | behaviour |  |
| S-143 | Reset zoom | behaviour |  |
| S-144 | Format JSON | behaviour |  |
| S-145 | Minify JSON | behaviour |  |
| S-146 | Toggle terminal | behaviour |  |
| S-147 | New terminal session | behaviour |  |
| S-148 | Next terminal session | behaviour |  |
| S-149 | Previous terminal session | behaviour |  |
| S-150 | Close terminal session | behaviour |  |
| S-151 | Focus terminal / editor | behaviour |  |
| S-152 | Switch terminal pane (split) | behaviour |  |
| S-153 | Unsplit terminal (back to one pane) | behaviour |  |
| S-154 | Toggle annotate mode | behaviour |  |
| S-155 | Browse skills, agents & commands | behaviour |  |
| S-156 | Pull requests (GitHub) | removed | git, user |
| S-157 | Agent setup: skills, rules and subagents (beta) | behaviour |  |
| S-158 | Show / hide Meters in the sidebar | behaviour |  |
| S-159 | Voice input (hold to talk, or tap to start / stop) | behaviour |  |
| S-160 | Keep awake on / off (macOS) | behaviour |  |
| S-161 | New Claude session (chat UI) | behaviour |  |
| S-162 | Resume Claude session… | behaviour |  |
| S-163 | Show the Claude session as chat UI / as terminal | behaviour |  |
| S-164 | Open settings | behaviour |  |
| S-165 | ⌘1-⌘9 / Ctrl+1-9 | behaviour |  |
| S-166 | ⌘F / Ctrl+F | behaviour |  |
| S-167 | Ctrl+C in a Claude chat | behaviour |  |
| S-168 | ⌘C on tree rows, Enter, ⌘⌫/Delete, Esc | behaviour |  |
| S-169 | ⌘⇧N | behaviour |  |
| S-170 | Right Option (hold or tap), Esc | behaviour |  |
| S-171 | Prompt keys | behaviour |  |
| S-172 | ⌘↵ in pickers | drawn | O2-Menus |
| S-173 | Rebinding | drawn | O2-SetApp |
| S-174 | New worktree + agent… | removed | git, user |
| S-175 | Worktree creation errors | removed | git, user |
| S-176 | Remove worktree | removed | git, user |
| S-177 | Pull requests picker | removed | git, user |
| S-178 | PR row | removed | git, user |
| S-179 | Check out a PR | removed | git, user |
| S-180 | Open a PR on GitHub | removed | git, user |
| S-181 | PR states | removed | git, user |
| S-182 | Browse skills, agents & commands | drawn | O2-Menus |
| S-183 | Servers panel | removed | SSH, spec |
| S-184 | Current connection | removed | SSH, spec |
| S-185 | Host field | removed | SSH, spec |
| S-186 | Folder field | removed | SSH, spec |
| S-187 | Show this folder in the explorer | removed | SSH, spec |
| S-188 | Connect / Cancel | removed | SSH, spec |
| S-189 | Connect steps | removed | SSH, spec |
| S-190 | Login approval | removed | SSH, spec |
| S-191 | Connect failure | removed | SSH, spec |
| S-192 | Recent servers | removed | SSH, spec |
| S-193 | Tailscale list | removed | SSH, spec |
| S-194 | Tailscale list states | removed | SSH, spec |
| S-195 | Panel note | removed | SSH, spec |
| S-196 | After connecting | removed | SSH, spec |
| S-197 | Connect to the same host again | removed | SSH, spec |
| S-198 | Switch servers | removed | SSH, spec |
| S-199 | Disconnect | removed | SSH, spec |
| S-200 | Dropped connection | removed | SSH, spec |
| S-201 | Save conflict on a server file | removed | SSH, spec |
| S-202 | Not possible with server files | removed | SSH, spec |
| S-203 | Prompt dialog | drawn | O2-Devices |
| S-204 | Rename terminal | drawn | O2-Terminal |
| S-205 | Delete | drawn | O2-Tree |
| S-206 | Close folder | drawn | O2-Dialogs |
| S-207 | Disconnect | removed | SSH, spec |
| S-208 | Remove worktree | removed | git, user |
| S-209 | Restart after an update | drawn | O2-Dialogs |
| S-210 | Update states | drawn | O2-SetApp |
| S-211 | No confirmation | behaviour |  |
| S-212 | Explorer toasts | drawn | O2-Dialogs |
| S-213 | Upload toasts | removed | SSH, spec |
| S-214 | Save toast | drawn | O2-Dialogs |
| S-215 | JSON toasts | drawn | O2-Dialogs |
| S-216 | Worktree and PR toasts | removed | git, user |
| S-217 | Server toast | removed | SSH, spec |
| S-218 | Terminal split toast | drawn | O2-Dialogs |
| S-219 | Chat/terminal switch toasts | drawn | O2-Dialogs |
| S-220 | Keep awake toast | drawn | O2-Dialogs |
| S-221 | Notification: Agent needs input | drawn | O2-Dialogs |
| S-222 | Notification: Agent finished | drawn | O2-Dialogs |
| S-223 | Notification: Command failed (exit <n>) / Command finished | drawn | O2-Dialogs |
| S-224 | Notification rules | drawn | O2-Settings |
| S-225 | File path | drawn | O2-Main |
| S-226 | Counts | drawn | O2-Main |
| S-227 | Voice pill | drawn | O2-SetAccounts |
| S-228 | Zoom | drawn | O2-MoreWork |
| S-229 | Meters chip | drawn | O2-Files |
| S-230 | Agent chip | drawn | O2-Main |
| S-231 | Server chip | removed | SSH, spec |
| S-232 | Terminal button | drawn | O2-Main |
| S-233 | Keep awake cup | drawn | O2-Main |
| S-234 | Keep awake menu | drawn | O2-Menus |
| S-235 | Keep awake action | behaviour |  |
| S-236 | Theme button | drawn | O2-Main |
| S-237 | Settings button | drawn | O2-Menus |
| S-238 | Not in the status bar | behaviour |  |
| S-239 | Show / hide | drawn | O2-Main |
| S-240 | Dock bottom | drawn | O2-Terminal |
| S-241 | Dock right | drawn | O2-Layout |
| S-242 | Resize panel | behaviour |  |
| S-243 | ＋ menu | drawn | O2-Sessions |
| S-244 | New terminal | drawn | O2-Terminal |
| S-245 | Session tab | drawn | O2-Terminal |
| S-246 | Session tab tooltip | drawn | O2-MoreWork |
| S-247 | Session name | behaviour |  |
| S-248 | Status: idle | drawn | O2-Terminal |
| S-249 | Status: working | drawn | O2-Terminal |
| S-250 | Status: blocked | drawn | O2-Terminal |
| S-251 | Status: done | drawn | O2-MoreWork |
| S-252 | Exit code badge | drawn | O2-Terminal |
| S-253 | Terminal menu | drawn | O2-Menus, O2-Terminal |
| S-254 | Chat row menu | drawn | O2-Menus |
| S-255 | Server terminal menu | removed | SSH, spec |
| S-256 | Kill | behaviour |  |
| S-257 | Empty state | drawn | O2-MoreWork |
| S-258 | Chat UI ⇄ terminal | drawn | O2-Main |
| S-259 | Next / previous session | behaviour |  |
| S-260 | Editor ⇄ terminal focus | behaviour |  |
| S-261 | Reorder sessions | behaviour |  |
| S-262 | Split / add a pane | drawn | O2-Terminal |
| S-263 | Pane header | drawn | O2-Terminal |
| S-264 | Focused pane | drawn | O2-Terminal |
| S-265 | Drop on a pane's edge | drawn | O2-MoreWork |
| S-266 | Drop on the panel's rim | drawn | O2-MoreWork |
| S-267 | Drop in a pane's middle | behaviour |  |
| S-268 | Resize panes | behaviour |  |
| S-269 | Arrange | drawn | O2-Terminal |
| S-270 | Unsplit | drawn | O2-Menus |
| S-271 | Move between panes | behaviour |  |
| S-272 | Click another tab while split | behaviour |  |
| S-273 | Terminal | behaviour |  |
| S-274 | Process ended | drawn | O2-Terminal |
| S-275 | Start failure | drawn | O2-Terminal |
| S-276 | Used by a remote device | drawn | O2-Terminal |
| S-277 | Actions from a paired device | behaviour |  |
| S-278 | Paste into the terminal | behaviour |  |
| S-279 | Not there | drawn | O2-Terminal |
| C-001 | New chat | drawn | O2-Sessions |
| C-002 | New Claude session in a terminal instead | drawn | O2-Sessions |
| C-003 | Which folder a chat runs in | behaviour |  |
| C-004 | Resume picker | drawn | O2-ChatTools |
| C-005 | Resume picker: row content | drawn | O2-ChatTools |
| C-006 | Resume picker: search | drawn | O2-ChatTools |
| C-007 | Resume picker: states | drawn | O2-MoreWork |
| C-008 | Resume picker: keys | drawn | O2-ChatTools |
| C-009 | Resuming an already open session | behaviour |  |
| C-010 | Reading a past conversation | drawn | O2-Chat |
| C-011 | Empty chat | drawn | O2-Chat |
| C-012 | Ended session placeholder | drawn | O2-Chat |
| C-013 | Fork session from a message | drawn | O2-ChatTools |
| C-014 | Fork refusals | drawn | O2-MoreWork |
| C-015 | Exit Claude Code | drawn | O2-Dialogs |
| C-016 | Close (kill) a chat | behaviour |  |
| C-017 | Chats are not reopened after a restart | behaviour |  |
| C-018 | Tab badge | drawn | O2-Main |
| C-019 | Tab status | drawn | O2-Main |
| C-020 | Tab title | behaviour |  |
| C-021 | Rename | drawn | O2-Terminal |
| C-022 | Tab context menu of a chat | drawn | O2-Layout |
| C-023 | Chat in a split | drawn | O2-Files |
| C-024 | System notifications | drawn | O2-Dialogs |
| C-025 | Show chat as terminal | drawn | O2-ChatTools |
| C-026 | Show terminal as chat | drawn | O2-ChatTools |
| C-027 | Switch failures | drawn | O2-ChatTools |
| C-028 | Where switching is available | behaviour |  |
| C-029 | Your message | drawn | O2-Chat |
| C-030 | Copy your message | drawn | O2-Chat |
| C-031 | Message time | drawn | O2-Chat |
| C-032 | Day dividers | drawn | O2-Chat |
| C-033 | Pictures on a message | drawn | O2-Chat |
| C-034 | Full-size picture | drawn | O2-Chat |
| C-035 | File chips on a message | drawn | O2-Chat |
| C-036 | Slash command line | drawn | O2-Chat |
| C-037 | Command answered by Claude Code itself | drawn | O2-Chat |
| C-038 | Reply text | drawn | O2-Chat |
| C-039 | Reply streaming | drawn | O2-Chat |
| C-040 | Thinking | drawn | O2-Chat |
| C-041 | Compacted conversation | drawn | O2-Chat |
| C-042 | Notices | drawn | O2-Chat |
| C-043 | Stopped turn | drawn | O2-Chat |
| C-044 | Failed turn | drawn | O2-Chat |
| C-045 | Background task ended | drawn | O2-Chat |
| C-046 | Turn footer | drawn | O2-Chat |
| C-047 | Working indicator | drawn | O2-Chat |
| C-048 | Claude continues by itself | behaviour |  |
| C-049 | Rewound branches | behaviour |  |
| C-050 | Follow new output | behaviour |  |
| C-051 | "Latest" button | drawn | O2-Chat |
| C-052 | Pinned message | drawn | O2-Chat |
| C-053 | Card anatomy | drawn | O2-Chat |
| C-054 | Open by default | behaviour |  |
| C-055 | Verbs | drawn | O2-Chat |
| C-056 | Input while streaming | behaviour |  |
| C-057 | Long output | drawn | O2-MoreWork |
| C-058 | Bash | drawn | O2-Chat |
| C-059 | Edit / MultiEdit | drawn | O2-Chat |
| C-060 | Write | drawn | O2-Chat |
| C-061 | Read | drawn | O2-Chat |
| C-062 | Update todos | drawn | O2-Chat |
| C-063 | Search / Find files / Web search / Fetch | drawn | O2-Chat |
| C-064 | Plan (ExitPlanMode) | drawn | O2-Chat |
| C-065 | Question (AskUserQuestion) | drawn | O2-Chat |
| C-066 | MCP tools | drawn | O2-Chat |
| C-067 | Any other tool | drawn | O2-Chat |
| C-068 | Pictures in tool results | drawn | O2-Chat |
| C-069 | Hidden tool | behaviour |  |
| C-070 | Background status chip | drawn | O2-Chat |
| C-071 | Agent card | drawn | O2-Chat |
| C-072 | Agent card open | drawn | O2-Chat |
| C-073 | Background agent states | drawn | O2-Chat |
| C-074 | Agent's work from history | drawn | O2-Chat |
| C-075 | Workflow card | drawn | O2-Chat |
| C-076 | What it does now | drawn | O2-Chat |
| C-077 | Phases | drawn | O2-Chat |
| C-078 | Agent rows | drawn | O2-Chat |
| C-079 | Agent row unfolded | drawn | O2-Chat |
| C-080 | All steps of an agent | drawn | O2-Chat |
| C-081 | Workflow footer | drawn | O2-Chat |
| C-082 | Starting state | drawn | O2-Chat |
| C-083 | Workflow in a resumed chat | drawn | O2-Chat |
| C-084 | Running bar | drawn | O2-Chat |
| C-085 | Running list | drawn | O2-Chat |
| C-086 | Request card, general | drawn | O2-Composer |
| C-087 | Permission: command | drawn | O2-Composer |
| C-088 | Permission: file change | drawn | O2-Composer |
| C-089 | Permission: MCP or other tool | drawn | O2-Composer |
| C-090 | Permission: answers | drawn | O2-Composer |
| C-091 | Remembered rule wording | drawn | O2-Composer |
| C-092 | Say no with a reason | drawn | O2-Composer |
| C-093 | Question | drawn | O2-Composer |
| C-094 | Plan approval | drawn | O2-Composer |
| C-095 | Request withdrawn | behaviour |  |
| C-096 | Unsupported requests | drawn | O2-Composer |
| C-097 | Text field | drawn | O2-Composer |
| C-098 | Send button | drawn | O2-Composer |
| C-099 | Stop | drawn | O2-Composer |
| C-100 | Writing while Claude works | drawn | O2-Composer |
| C-101 | Ctrl+C as in a terminal | behaviour |  |
| C-102 | Earlier messages | behaviour |  |
| C-103 | Slash menu | drawn | O2-Composer |
| C-104 | Slash menu states | drawn | O2-MoreWork |
| C-105 | File menu | drawn | O2-Composer |
| C-106 | Paste pictures | drawn | O2-Composer |
| C-107 | Attach files or drop them on the chat | drawn | O2-Composer |
| C-108 | Text sent from elsewhere | behaviour |  |
| C-109 | Draft kept | behaviour |  |
| C-110 | Focus | behaviour |  |
| C-111 | Warm-up | behaviour |  |
| C-112 | Mode pill | drawn | O2-Composer |
| C-113 | Mode menu | drawn | O2-Composer |
| C-114 | Shift+Tab | behaviour |  |
| C-115 | Bypass confirmation | drawn | O2-Composer |
| C-116 | Mode refused | drawn | O2-Composer |
| C-117 | Mode changed by Claude | behaviour |  |
| C-118 | Model pill | drawn | O2-Composer |
| C-119 | Model list | drawn | O2-Composer |
| C-120 | Changing the model | drawn | O2-Chat |
| C-121 | Effort slider | drawn | O2-Composer |
| C-122 | Ultracode switch | drawn | O2-Composer |
| C-123 | Typed /model and /effort | behaviour |  |
| C-124 | Tokens in context | drawn | O2-Composer |
| C-125 | Cost | drawn | O2-Composer |
| C-126 | Rate limits / plan limits | drawn | O2-Composer |
| C-127 | Not logged in | drawn | O2-Composer, O2-Start |
| C-128 | Claude Code not found | drawn | O2-Composer, O2-Start |
| C-129 | Process ended | drawn | O2-Composer |
| C-130 | Could not start or send | drawn | O2-Composer |
| C-131 | Web links | drawn | O2-Menus |
| C-132 | Paths look like links | drawn | O2-Menus |
| C-133 | Click a path | drawn | O2-Menus |
| C-134 | ⌘/Ctrl-click | drawn | O2-Menus |
| C-135 | Path problems | drawn | O2-Menus |
| C-136 | Right-click a web link | drawn | O2-Menus |
| C-137 | Right-click a path | drawn | O2-Menus |
| C-138 | Right-click elsewhere | drawn | O2-Menus |
| C-139 | Browse skills, agents & commands | drawn | O2-Menus |
| C-140 | Skills picker: actions | drawn | O2-Menus |
| C-141 | Skills picker: states | drawn | O2-Menus |
| C-142 | Phone drives the same chat | behaviour |  |
| C-143 | UNMERGED: queue one message (both branches) | unmerged |  |
| C-144 | UNMERGED: copy a reply (both) | unmerged |  |
| C-145 | UNMERGED: context percentage (both) | unmerged |  |
| C-146 | UNMERGED: attach files (both) | unmerged |  |
| C-147 | UNMERGED: drop files on a chat (both) | unmerged |  |
| C-148 | UNMERGED: long chats drawn in part (slim-chat) | unmerged |  |
| C-149 | UNMERGED: hidden chats keep place and open cards (slim-chat) | unmerged |  |
| C-150 | UNMERGED: calmer streaming (slim-chat) | unmerged |  |
| C-151 | UNMERGED: unused chats free their process (slim-chat) | unmerged |  |
| C-152 | UNMERGED: effort kept on restart (slim-chat) | unmerged |  |
| E-001 | Editor group | drawn | O2-Layout |
| E-002 | Empty group | drawn | O2-Start |
| E-003 | Start page instead of editor | drawn | O2-Start |
| E-004 | Terminal takes the whole main area | not needed | no start page sits behind the terminal; the dock stays under the editor and can be made taller |
| E-005 | Split right (button) | drawn | O2-Layout |
| E-006 | Split right (shortcut) | behaviour |  |
| E-007 | Split by dragging a tab | drawn | O2-Layout |
| E-008 | Drag ghost | drawn | O2-Layout |
| E-009 | Move tab to another group | behaviour |  |
| E-010 | Resize splits | behaviour |  |
| E-011 | Focus next / previous group | behaviour |  |
| E-012 | Group closes by itself | behaviour |  |
| E-013 | Focus editor from terminal | behaviour |  |
| E-014 | Layout is not restored | behaviour |  |
| E-015 | Tab strip | drawn | O2-Layout |
| E-016 | Tab visual states | drawn | O2-Layout |
| E-017 | Duplicate-name hint | drawn | O2-MoreWork |
| E-018 | Unsaved dot | drawn | O2-Main |
| E-019 | Close one tab | drawn | O2-Layout |
| E-020 | Close others | drawn | O2-Layout |
| E-021 | Close all | drawn | O2-Layout |
| E-022 | Tab context menu | drawn | O2-Layout |
| E-023 | Next / previous tab | behaviour |  |
| E-024 | Select tab by number | behaviour |  |
| E-025 | Reorder tabs | behaviour |  |
| E-026 | Open file: reuse | behaviour |  |
| E-027 | File entry points | behaviour |  |
| E-028 | Custom tab label | drawn | O2-MoreWork |
| E-029 | Tabs follow rename / delete / close | behaviour |  |
| E-030 | Agent setup tab | drawn | O2-SetAgent |
| E-031 | Titlebar file name | not needed | the title bar names computer and folder; the tabs name the file |
| E-032 | Markdown | drawn | O2-FileViews |
| E-033 | HTML | drawn | O2-FileViews |
| E-034 | JSON | drawn | O2-MoreWork |
| E-035 | Images | drawn | O2-FileViews |
| E-036 | Code | drawn | O2-Main |
| E-037 | Everything else | behaviour |  |
| E-038 | Binary / not UTF-8 | drawn | O2-FileViews |
| E-039 | Size limits when opening text | drawn | O2-FileViews |
| E-040 | Opening state | drawn | O2-FileViews |
| E-041 | Save | behaviour |  |
| E-042 | Save failed | drawn | O2-FileViews |
| E-043 | Save conflict (server files only) | removed | SSH, spec |
| E-044 | Compare first | drawn | O2-FileViews |
| E-045 | Local file changed on disk, no edits | drawn | O2-FileViews |
| E-046 | Local file changed on disk, with edits | drawn | O2-FileViews |
| E-047 | File deleted on disk | drawn | O2-FileViews |
| E-048 | Unsaved work at quit | drawn | O2-FileViews |
| E-049 | Status bar for the open file | drawn | O2-Main |
| E-050 | Editor basics | drawn | O2-Main |
| E-051 | Selection | behaviour |  |
| E-052 | Markdown editing | drawn | O2-FileViews |
| E-053 | Frontmatter in editor | drawn | O2-FileViews |
| E-054 | Folding | drawn | O2-MoreWork |
| E-055 | Editor themes | drawn | O2-Light |
| E-056 | Find / replace panel | drawn | O2-Files |
| E-057 | Find keys | behaviour |  |
| E-058 | Go to line | drawn | O2-MoreWork |
| E-059 | Editing keys | behaviour |  |
| E-060 | Format JSON | drawn | O2-Menus |
| E-061 | Minify JSON | drawn | O2-Menus |
| E-062 | Invalid JSON | drawn | O2-FileViews |
| E-063 | Sort keys option | drawn | O2-SetApp |
| E-064 | Git change marks | removed | git, user |
| E-065 | Click a git mark | removed | git, user |
| E-066 | Baseline after commit | removed | git, user |
| E-067 | Zoom | drawn | O2-MoreWork |
| E-068 | Read-only editor | drawn | O2-FileViews |
| E-069 | Edit / preview toggle | drawn | O2-FileViews |
| E-070 | View mode belongs to the group | behaviour |  |
| E-071 | Side-by-side edit and preview | drawn | O2-Files |
| E-072 | Rendered markdown | drawn | O2-FileViews |
| E-073 | Code highlighting in preview | drawn | O2-FileViews |
| E-074 | Task lists | drawn | O2-FileViews |
| E-075 | Links in preview | behaviour |  |
| E-076 | Images in markdown | drawn | O2-MoreWork |
| E-077 | Frontmatter card | drawn | O2-FileViews |
| E-078 | Mermaid diagrams | drawn | O2-FileViews |
| E-079 | Mermaid errors | drawn | O2-MoreWork |
| E-080 | Mermaid fence variants | behaviour |  |
| E-081 | Find in preview | drawn | O2-MoreWork |
| E-082 | Find in preview: limits | behaviour |  |
| E-083 | JSON preview | behaviour |  |
| E-084 | Empty document | behaviour |  |
| E-085 | Live page | drawn | O2-FileViews |
| E-086 | Live reload | behaviour |  |
| E-087 | Loading state | drawn | O2-MoreWork |
| E-088 | Error state | drawn | O2-FileViews |
| E-089 | What the page may load | behaviour |  |
| E-090 | Preview limit | behaviour |  |
| E-091 | Links in the page | behaviour |  |
| E-092 | App shortcuts inside the page | behaviour |  |
| E-093 | Find in HTML preview | behaviour |  |
| E-094 | Open in real browser | behaviour |  |
| E-095 | Image view | drawn | O2-FileViews |
| E-096 | Image controls | behaviour |  |
| E-097 | Image states | drawn | O2-MoreWork |
| E-098 | Image changed on disk | behaviour |  |
| E-099 | Diff against HEAD | removed | git, user |
| E-100 | Compare two files | drawn | O2-FileViews |
| E-101 | Compare your edits | drawn | O2-FileViews |
| E-102 | Compare from Agent setup | behaviour |  |
| E-103 | Diff layout | drawn | O2-FileViews |
| E-104 | Change colours and legend | drawn | O2-FileViews |
| E-105 | Collapsed unchanged parts | drawn | O2-FileViews |
| E-106 | Diff loading / error | drawn | O2-MoreWork |
| E-107 | No differences | behaviour |  |
| E-108 | Missing diff tools | behaviour |  |
| E-109 | Diff does not update | behaviour |  |
| E-110 | Annotate mode switch | drawn | O2-FileViews |
| E-111 | Annotations panel | drawn | O2-FileViews |
| E-112 | Resize the panel | behaviour |  |
| E-113 | Pick a block (markdown) | drawn | O2-FileViews |
| E-114 | Quote exact text | drawn | O2-FileViews |
| E-115 | Pick an element (HTML) | drawn | O2-FileViews |
| E-116 | Note prompt | drawn | O2-FileViews |
| E-117 | Marks on annotated places | drawn | O2-FileViews |
| E-118 | Note list | drawn | O2-FileViews |
| E-119 | Jump to a note | behaviour |  |
| E-120 | Delete a note | drawn | O2-MoreWork |
| E-121 | Edit a note | behaviour |  |
| E-122 | Clear a file's notes | drawn | O2-FileViews |
| E-123 | Notes in other files | drawn | O2-FileViews |
| E-124 | Empty states | drawn | O2-MoreWork |
| E-125 | Copy as prompt | drawn | O2-FileViews |
| E-126 | Send to terminal | drawn | O2-FileViews |
| E-127 | Prompt format | behaviour |  |
| E-128 | Where notes are kept | behaviour |  |
| E-129 | Notes after edits, rename, delete | behaviour |  |
| E-130 | Outline section | drawn | O2-Files |
| E-131 | Heading list | drawn | O2-MoreWork |
| E-132 | Jump to heading | behaviour |  |
| E-133 | Outline states | drawn | O2-MoreWork |
| E-134 | Outline on other file kinds | drawn | O2-Files |
| E-135 | Hold to talk | behaviour |  |
| E-136 | Tap to start / stop | behaviour |  |
| E-137 | Custom shortcut | drawn | O2-MoreWork |
| E-138 | Cancel | behaviour |  |
| E-139 | Status pill | drawn | O2-SetAccounts |
| E-140 | Limits | behaviour |  |
| E-141 | Transcribing | drawn | O2-SetAccounts |
| E-142 | Where the text goes | behaviour |  |
| E-143 | Nothing heard | drawn | O2-SetAccounts |
| E-144 | Voice errors | drawn | O2-SetAccounts |
| E-145 | Voice is off | drawn | O2-MoreWork |
| E-146 | On / off | drawn | O2-SetAccounts |
| E-147 | Install the engine | drawn | O2-SetAccounts |
| E-148 | Download the model | drawn | O2-SetAccounts |
| E-149 | Choose the model | drawn | O2-SetAccounts |
| E-150 | Language | drawn | O2-SetAccounts |
| E-151 | Setup finished / refresh | drawn | O2-SetAccounts |
| E-152 | New worktree + agent | removed | git, user |
| E-153 | Switch / remove worktree | removed | git, user |
| E-154 | Pull request picker | removed | git, user |
| E-155 | Check out a PR | removed | git, user |
| E-156 | Git status list | removed | git, user |
| P-001 | Settings modal | drawn | O2-Settings |
| P-002 | Four tabs | drawn | O2-Settings |
| P-003 | Toast messages | drawn | O2-Dialogs |
| P-004 | Prompt dialog (single text input) | drawn | O2-Devices |
| P-005 | Theme | drawn | O2-Settings |
| P-006 | Auto theme schedule | drawn | O2-MoreSettings |
| P-007 | Title bar color | drawn | O2-Settings |
| P-008 | Sidebar position | drawn | O2-Settings |
| P-009 | Zoom | drawn | O2-Settings |
| P-010 | JSON: "Sort keys on format / minify" | drawn | O2-SetApp |
| P-011 | Install the command | drawn | O2-SetApp |
| P-012 | Installed state and uninstall | drawn | O2-SetApp |
| P-013 | Install errors | drawn | O2-SetApp |
| P-014 | `playdown [path]`, `playdown .` | drawn | O2-SetApp |
| P-015 | `playdown --update` | behaviour |  |
| P-016 | `--version` / `-v`, `--help` / `-h` | behaviour |  |
| P-017 | Version and check | drawn | O2-SetApp |
| P-018 | Up to date | drawn | O2-SetApp |
| P-019 | Update in place | drawn | O2-SetApp |
| P-020 | Restart to finish | drawn | O2-SetApp |
| P-021 | Restart confirm | drawn | O2-SetApp |
| P-022 | Update by command | drawn | O2-SetApp |
| P-023 | Update by download page | drawn | O2-SetApp |
| P-024 | Update errors | drawn | O2-SetApp |
| P-025 | Notifications switch | drawn | O2-Settings |
| P-026 | Failed command marks | drawn | O2-SetApp |
| P-027 | Agent command | drawn | O2-SetApp |
| P-028 | Meters in status bar | drawn | O2-SetApp |
| P-029 | quota-axi install | drawn | O2-SetAccounts |
| P-030 | quota-axi installed / update / uninstall | drawn | O2-SetAccounts |
| P-031 | Node.js missing | drawn | O2-SetAccounts |
| P-032 | Stop an install | drawn | O2-MoreSettings |
| P-033 | Provider list | drawn | O2-SetAccounts |
| P-034 | Provider login state | drawn | O2-SetAccounts |
| P-035 | Connect / Disconnect provider | drawn | O2-SetAccounts |
| P-036 | Allow Keychain access | drawn | O2-SetAccounts |
| P-037 | Show all / hide | drawn | O2-SetAccounts |
| P-038 | Check again | drawn | O2-SetAccounts |
| P-039 | Privacy paragraph | drawn | O2-MoreSettings |
| P-040 | Add another account | drawn | O2-SetAccounts |
| P-041 | Accounts found on this computer | drawn | O2-SetAccounts |
| P-042 | Extra account row | drawn | O2-SetAccounts |
| P-043 | Log in to an extra account | drawn | O2-SetAccounts |
| P-044 | Remove an extra account | drawn | O2-SetAccounts |
| P-045 | Account folder errors | drawn | O2-SetAccounts |
| P-046 | Claude Code login state | drawn | O2-SetAccounts |
| P-047 | Connect / Disconnect status line | drawn | O2-SetAccounts |
| P-048 | Log in | drawn | O2-SetAccounts |
| P-049 | Check again | drawn | O2-SetAccounts |
| P-050 | Status line errors | drawn | O2-SetAccounts |
| P-051 | Voice on / off | drawn | O2-SetAccounts |
| P-052 | whisper.cpp install | drawn | O2-SetAccounts |
| P-053 | Model choice | drawn | O2-SetAccounts |
| P-054 | Model download | drawn | O2-SetAccounts |
| P-055 | Language | drawn | O2-SetAccounts |
| P-056 | Refresh | drawn | O2-SetAccounts |
| P-057 | Push to talk and tap mode | behaviour |  |
| P-058 | Voice pill | drawn | O2-SetAccounts |
| P-059 | Where text goes | drawn | O2-SetAccounts |
| P-060 | Voice messages | drawn | O2-SetAccounts |
| P-061 | Remote access switch | drawn | O2-Devices |
| P-062 | Companion not installed | removed | spec |
| P-063 | Start error | drawn | O2-Devices |
| P-064 | Companion stopped | removed | spec |
| P-065 | Companion version and update | removed | spec |
| P-066 | HTTPS via Tailscale | drawn | O2-Devices |
| P-067 | HTTPS states | drawn | O2-Devices |
| P-068 | One-time link and QR | drawn | O2-Computers, O2-Devices |
| P-069 | Companion arguments | removed | spec |
| P-070 | Connected companions | removed | spec |
| P-071 | Bridge socket line | removed | spec |
| P-072 | Telegram | drawn | O2-Devices |
| P-073 | Pair a device button | drawn | O2-Computers, O2-Devices |
| P-074 | Pairing dialog | drawn | O2-Computers, O2-Devices |
| P-075 | Way 1: "In a browser" | drawn | O2-Computers, O2-Devices |
| P-076 | Way 2: "In the Playdown app" | drawn | O2-Computers, O2-Devices |
| P-077 | Pairing timer | drawn | O2-Computers, O2-Devices |
| P-078 | Approve a device | drawn | O2-Devices |
| P-079 | Access on approval | drawn | O2-Devices |
| P-080 | Request outcomes | drawn | O2-Devices |
| P-081 | Pairing closed | drawn | O2-Devices |
| P-082 | Paired list | drawn | O2-Computers, O2-Devices |
| P-083 | Change access | drawn | O2-Devices |
| P-084 | Rename device | drawn | O2-Devices |
| P-085 | Remove device | drawn | O2-Devices |
| P-086 | Device list not saved | drawn | O2-Devices |
| P-087 | Terminal in use elsewhere | drawn | O2-Terminal |
| P-088 | Changes made from a device | behaviour |  |
| P-089 | Uploads from a device | behaviour |  |
| P-090 | Plan limits on a device | behaviour |  |
| P-091 | Keep awake control | drawn | O2-Menus |
| P-092 | Keep awake menu | drawn | O2-Menus |
| P-093 | While agents are working | drawn | O2-Menus |
| P-094 | Keep the screen on too | drawn | O2-Menus |
| P-095 | Quick toggle | drawn | O2-Menus |
| P-096 | Keep awake errors | drawn | O2-Dialogs |
| P-097 | "Agent needs input" | drawn | O2-Dialogs |
| P-098 | "Agent finished" | drawn | O2-Dialogs |
| P-099 | "Command failed (exit N)" | drawn | O2-Dialogs |
| P-100 | "Command finished" | drawn | O2-Dialogs |
| P-101 | CPU / RAM chip | drawn | O2-Files |
| P-102 | Agent counts chip | drawn | O2-Main |
| P-103 | Theme button | drawn | O2-Main |
| P-104 | Zoom value | drawn | O2-MoreWork |
| P-105 | Meters view | drawn | O2-Main |
| P-106 | CPU gauge | drawn | O2-Main |
| P-107 | Memory gauge | drawn | O2-Main |
| P-108 | CPU sparkline | drawn | O2-Main |
| P-109 | Top processes | drawn | O2-Computers, O2-Devices |
| P-110 | End a process | drawn | O2-Computers, O2-Devices |
| P-111 | Force quit a process | drawn | O2-MoreSettings |
| P-112 | Process errors | drawn | O2-MoreSettings |
| P-113 | Accounts header | drawn | O2-SetAccounts |
| P-114 | Accounts empty / loading | drawn | O2-MoreSettings |
| P-115 | Account card | drawn | O2-SetAccounts |
| P-116 | Limit bars | drawn | O2-SetAccounts |
| P-117 | Card actions | drawn | O2-SetAccounts |
| P-118 | Card footer | drawn | O2-MoreSettings |
| P-119 | Terminals on the account | drawn | O2-MoreSettings |
| P-120 | Sessions list | drawn | O2-MoreSettings |
| P-121 | Limit reached in a session | drawn | O2-MoreSettings |
| P-122 | Agent setup tab | drawn | O2-SetAgent |
| P-123 | Scope | drawn | O2-SetAgent |
| P-124 | Refresh | drawn | O2-SetAgent |
| P-125 | Read error | drawn | O2-SetAgent |
| P-126 | Kinds | drawn | O2-SetAgent |
| P-127 | Empty lists | drawn | O2-SetAgent |
| P-128 | Show all agents | drawn | O2-SetAgent |
| P-129 | Notes and one-click fix | drawn | O2-MoreSettings |
| P-130 | Also read by the agents | drawn | O2-MoreSettings |
| P-131 | Legend | drawn | O2-SetAgent |
| P-132 | Matrix | drawn | O2-SetAgent |
| P-133 | Cell click | drawn | O2-SetAgent |
| P-134 | Row details | drawn | O2-SetAgent |
| P-135 | Compare copies | drawn | O2-SetAgent |
| P-136 | Keep one copy | drawn | O2-SetAgent |
| P-137 | Edit a rule | drawn | O2-MoreSettings |
| P-138 | Give a rule to all | drawn | O2-MoreSettings |
| P-139 | Delete | drawn | O2-SetAgent |
| P-140 | Update a skill | drawn | O2-SetAgent |
| P-141 | Adopt a managed skill | drawn | O2-MoreSettings |
| P-142 | Managed group | drawn | O2-SetAgent |
| P-143 | Plan and confirm | drawn | O2-SetAgent |
| P-144 | Blocked change | drawn | O2-MoreSettings |
| P-145 | Unsaved file guard | drawn | O2-SetAgent |
| P-146 | Files changed meanwhile | drawn | O2-SetAgent |
| P-147 | Result | drawn | O2-SetAgent |
| P-148 | Backups | drawn | O2-SetAgent |
| P-149 | Size limits | drawn | O2-SetAgent |
| P-150 | Add a rule | drawn | O2-SetAgent |
| P-151 | Edit a rule | drawn | O2-SetAgent |
| P-152 | Discard guard | drawn | O2-SetAgent |
| P-153 | Fetch a repository | drawn | O2-SetAgent |
| P-154 | Trust warning | drawn | O2-SetAgent |
| P-155 | Choose skills | drawn | O2-SetAgent |
| P-156 | Read before install | drawn | O2-SetAgent |
| P-157 | Replace installed copies | drawn | O2-SetAgent |
| P-158 | Install | drawn | O2-MoreSettings |
| P-159 | Fetch errors | drawn | O2-SetAgent |
| P-160 | Rebind | drawn | O2-SetApp |
| P-161 | Reset all | drawn | O2-SetApp |
| P-162 | Defaults: files and search | drawn | O2-SetApp |
| P-163 | Defaults: view and tabs | drawn | O2-SetApp |
| P-164 | Defaults: zoom, JSON, annotate | drawn | O2-MoreSettings |
| P-165 | Defaults: terminal | drawn | O2-SetApp |
| P-166 | Actions without a default | drawn | O2-SetApp |
| P-167 | Remembered layout | behaviour |  |
| P-168 | Close a window | drawn | O2-Dialogs |
| P-169 | Quit | drawn | O2-Dialogs |
| N-001 | Engine starts by itself | drawn | O2-Engine |
| N-002 | Engine status | drawn | O2-Settings |
| N-003 | Engine mode | drawn | O2-Settings |
| N-004 | "Start at login" | drawn | O2-Settings |
| N-005 | Turning Engine mode off | drawn | O2-Dialogs |
| N-006 | Menu bar icon | drawn | O2-MoreSettings |
| N-007 | Engine is busy when stopping | drawn | O2-Dialogs |
| N-008 | Quit confirmation | drawn | O2-Dialogs |
| N-009 | Unsaved files at quit | drawn | O2-Dialogs |
| N-010 | Close one window | drawn | O2-Dialogs |
| N-011 | Quit in Engine mode | drawn | O2-Dialogs |
| N-012 | Disconnected state | drawn | O2-Engine |
| N-013 | Engine crashed | drawn | O2-Engine |
| N-014 | "Engine perlu di-restart" | drawn | O2-Engine |
| N-015 | Older engine | drawn | O2-Engine |
| N-016 | Folder access refused | drawn | O2-Engine |
| N-017 | Disk full | drawn | O2-Engine |
| N-018 | "riwayat tidak tersedia" | drawn | O2-Engine |
| N-019 | Engine data damaged or too new | drawn | O2-Engine |
| N-020 | Browser and phone access unavailable | drawn | O2-Devices |
| N-021 | Session Detail screen | drawn | O2-ChatTools |
| N-022 | Current use, split | drawn | O2-ChatTools |
| N-023 | Top 5 processes of the session | drawn | O2-ChatTools |
| N-024 | CPU / RAM graphs | drawn | O2-ChatTools |
| N-025 | Gaps in graphs | drawn | O2-Computers |
| N-026 | Whole-computer graphs | drawn | O2-MoreWork |
| N-027 | SSH session message | removed | SSH, spec |
| N-028 | "Hapus riwayat CPU/RAM" | drawn | O2-Settings |
| N-029 | Sessions survive an engine restart | behaviour |  |
| N-030 | Workspaces separate from windows | behaviour |  |
| N-031 | Idle Claude stopped | behaviour |  |
| N-032 | "Show more" on cut content | drawn | O2-MoreWork |
| N-033 | Older turns loaded on demand | drawn | O2-Chat |
| N-034 | Dangerous modes always marked | drawn | O2-Composer |
| N-035 | Two owners of settings | behaviour |  |
| N-036 | Telegram as a real setting | drawn | O2-Devices |
| N-037 | Keep awake is remembered | behaviour |  |
| N-038 | First start copies the old app | drawn | O2-Start |
| N-039 | Engine update waits | drawn | O2-Engine, O2-SetApp |
| N-040 | Claude Code check | drawn | O2-Start |
| N-041 | Everything by keyboard | behaviour |  |
| N-042 | Engine commands | behaviour |  |
| N-043 | Computers page | drawn | O2-Computers, O2-Devices |
| N-044 | Add computer via SSH | removed | SSH, spec |
| N-045 | Invite and join | drawn | O2-Devices |
| N-046 | Computer states | drawn | O2-Computers, O2-Devices |
| N-047 | Rights per computer | drawn | O2-Computers, O2-Devices |
| N-048 | Sessions grouped by computer | drawn | O2-Sessions |
| N-049 | Wi-Fi / LAN access removed | removed | spec |
| N-050 | Browser without Tailscale removed | removed | spec |
| N-051 | playdown-remote as a separate program removed | removed | spec |
| N-052 | Third-party companions removed | removed | spec |
| N-053 | SSH servers panel removed later | removed | SSH, spec |
| N-054 | No chat cache on disk in the desktop | behaviour |  |
| N-055 | Notifications only while the desktop is open | behaviour |  |
| N-056 | Linux and Windows stay on Tauri for now | behaviour |  |
| N-057 | Open: which Tauri features are dropped | behaviour |  |
