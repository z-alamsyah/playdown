import type {
  Doc,
  Tab,
  EditorGroup,
  LayoutNode,
  ViewMode,
  Direction,
  DropEdge,
} from "../types";
import { tick } from "svelte";
import { EditorView } from "@codemirror/view";
import { openSearchPanel, gotoLine } from "@codemirror/search";
import { readFileStamped, adoptStamp, forgetStamps, writeFile, SaveConflict } from "../tauri/fs";
import { message } from "@tauri-apps/plugin-dialog";
import type { Heading } from "../markdown/render";
import type { Annotation } from "./annotations.svelte";
import { AGENT_SETUP_PATH, fileKind, hasPreview, isImage } from "../fileKind";
import { ui } from "./ui.svelte";
import { settings } from "./settings.svelte";

function uid(): string {
  return crypto.randomUUID();
}

function sortKeysDeep(v: unknown): unknown {
  if (Array.isArray(v)) return v.map(sortKeysDeep);
  if (v && typeof v === "object") {
    const out: Record<string, unknown> = {};
    for (const k of Object.keys(v as Record<string, unknown>).sort()) {
      out[k] = sortKeysDeep((v as Record<string, unknown>)[k]);
    }
    return out;
  }
  return v;
}

function baseName(path: string): string {
  return path.split(/[/\\]/).filter(Boolean).pop() ?? path;
}

export interface SessionState {
  layout: LayoutNode | null;
  groups: Array<{
    id: string;
    viewMode: ViewMode;
    activeIndex: number;
    tabPaths: string[];
  }>;
  activeGroupId: string;
}

/**
 * The editor model: a map of open documents (shared buffers keyed by path),
 * a list of editor groups, and a recursive split layout referencing them.
 */
class GroupsStore {
  documents = $state<Record<string, Doc>>({});
  groups = $state<EditorGroup[]>([]);
  layout = $state<LayoutNode | null>(null);
  activeGroupId = $state("");
  /** Was the editor used last, and not the terminal? App.svelte sets this from
   *  clicks and focus. Here it also follows what those cannot see: a click in an
   *  HTML preview, and a file opened from a palette or a drop. */
  usedLast = true;

  // Imperative registries (non-reactive) for outline navigation.
  private editors = new Map<string, EditorView>();
  private previews = new Map<string, HTMLElement>();

  // ---- getters -------------------------------------------------------------
  get activeGroup(): EditorGroup | null {
    return (
      this.groups.find((g) => g.id === this.activeGroupId) ??
      this.groups[0] ??
      null
    );
  }

  get activeTab(): Tab | null {
    const g = this.activeGroup;
    return g && g.activeIndex >= 0 ? g.tabs[g.activeIndex] ?? null : null;
  }

  group(id: string): EditorGroup | null {
    return this.groups.find((g) => g.id === id) ?? null;
  }

  groupActiveTab(g: EditorGroup): Tab | null {
    return g.activeIndex >= 0 ? g.tabs[g.activeIndex] ?? null : null;
  }

  // ---- documents -----------------------------------------------------------
  docContent(path: string): string {
    return this.documents[path]?.content ?? "";
  }

  setDocContent(path: string, content: string) {
    const doc = this.documents[path];
    if (doc) doc.content = content;
  }

  isDirtyPath(path: string): boolean {
    const doc = this.documents[path];
    return !!doc && doc.content !== doc.saved;
  }

  /** Saves still running, per path: a second save waits for the first, so
   *  two writes of one file never race (and the version check stays right). */
  private saving = new Map<string, Promise<void>>();

  /** Save a document. A file on a server that changed there since it was
   *  opened is only overwritten when the user says so. */
  saveDoc(path: string): Promise<void> {
    const run = (this.saving.get(path) ?? Promise.resolve()).then(() => this.saveNow(path));
    this.saving.set(path, run);
    void run.finally(() => {
      if (this.saving.get(path) === run) this.saving.delete(path);
    });
    return run;
  }

  private async saveNow(path: string, force = false): Promise<void> {
    const doc = this.documents[path];
    if (!doc || doc.content === doc.saved) return;
    const content = doc.content; // typing during the save stays unsaved
    try {
      await writeFile(path, content, force);
      doc.saved = content;
    } catch (e) {
      if (!(e instanceof SaveConflict)) {
        ui.flash(`Couldn't save ${baseName(path)}: ${e}`);
        return;
      }
      const yes = "Replace";
      const no = "Use the server's";
      const compare = "Compare first";
      const pick = await message(
        `${e.message}\n\nReplace it with your version, or drop your changes and load the server's? ` +
          `"Compare first" keeps your changes unsaved and shows both side by side; save again when you've decided.`,
        {
          title: "Save",
          kind: "warning",
          buttons: { yes, no, cancel: compare },
        },
      );
      if (pick === yes || pick === "Yes") return this.saveNow(path, true);
      if (pick === no || pick === "No") return this.reloadFromDisk(path, true);
      if (pick === compare) this.openChangesDiff(path);
    }
  }

  saveActive() {
    const t = this.activeTab;
    if (t) return this.saveDoc(t.path);
  }

  /** Re-read an open doc after it changed on disk (e.g. an AI agent edited
   *  the file) and push it into any editor showing it. Skipped if the doc has
   *  unsaved edits or a save lands meanwhile (never clobber the user), unless
   *  `force` (the user chose the file's version). */
  async reloadFromDisk(path: string, force = false): Promise<void> {
    const doc = this.documents[path];
    if (!doc || (!force && doc.content !== doc.saved)) return;
    const before = doc.saved;
    let f: { text: string; stamp: string | null };
    try {
      f = await readFileStamped(path);
    } catch {
      return; // gone: the tree refresh shows it
    }
    const now = this.documents[path];
    if (!now) return;
    if (!force && (now.saved !== before || now.content !== now.saved)) return;
    adoptStamp(path, f.stamp);
    if (now.content === f.text && now.saved === f.text) return;
    now.content = f.text;
    now.saved = f.text;
    for (const g of this.groups) {
      if (this.groupActiveTab(g)?.path === path) {
        const view = this.editors.get(g.id);
        view?.dispatch({ changes: { from: 0, to: view.state.doc.length, insert: f.text } });
      }
    }
  }

  private async ensureDoc(path: string) {
    if (this.documents[path]) return;
    const f = await readFileStamped(path);
    if (this.documents[path]) return;
    this.documents[path] = { content: f.text, saved: f.text };
    adoptStamp(path, f.stamp);
  }

  /** Close every tab at or under `prefix` and drop its buffers, unsaved ones
   *  too (the server they came from is gone). */
  dropUnder(prefix: string) {
    this.closeUnder(prefix);
    const base = prefix.replace(/\/+$/, "");
    for (const key of Object.keys(this.documents)) {
      if (key === base || key.startsWith(base + "/")) delete this.documents[key];
    }
    forgetStamps(base);
  }

  // ---- group lifecycle -----------------------------------------------------
  private newGroup(viewMode: ViewMode = "edit"): EditorGroup {
    return { id: uid(), tabs: [], activeIndex: -1, viewMode };
  }

  ensureInitial() {
    if (this.groups.length === 0 || !this.layout) {
      const g = this.newGroup();
      this.groups = [g];
      this.layout = { type: "leaf", groupId: g.id, size: 1 };
      this.activeGroupId = g.id;
    }
  }

  /** True if any open document has unsaved changes. */
  get anyDirty(): boolean {
    return Object.keys(this.documents).some((p) => this.isDirtyPath(p));
  }

  /** Discard all groups, tabs, and buffers; start from one empty group. */
  reset() {
    this.documents = {};
    this.groups = [];
    this.layout = null;
    this.activeGroupId = "";
    this.editors.clear();
    this.previews.clear();
    this.ensureInitial();
  }

  setActiveGroup(id: string) {
    this.usedLast = true;
    if (this.group(id)) this.activeGroupId = id;
  }

  // ---- opening files -------------------------------------------------------
  async openFile(path: string, name?: string, groupId?: string) {
    this.usedLast = true;
    this.ensureInitial();
    const g = groupId ? this.group(groupId) : this.activeGroup;
    if (!g) return;
    this.activeGroupId = g.id;

    const existing = g.tabs.findIndex((t) => t.path === path);
    if (existing >= 0) {
      g.activeIndex = existing;
      return;
    }
    if (!isImage(path)) await this.ensureDoc(path);
    g.tabs.push({ path, name: name ?? baseName(path) });
    g.activeIndex = g.tabs.length - 1;
    // Markdown and HTML open rendered; the Edit / Preview toggle (or ⌘E)
    // shows the source. Other files have no preview and open as text.
    if (hasPreview(path)) g.viewMode = "preview";
  }

  /** Open a file and show `line` (from 1). The keyboard stays where it is: who clicked a
   *  path in a chat goes on typing there, not in the file. */
  async openFileAt(path: string, line?: number) {
    await this.openFile(path);
    if (!line) return;
    await tick(); // the pane of the file shown before is gone after this
    for (let i = 0; i < 30 && this.activeTab?.path === path; i++) {
      if (this.scrollToLine(line - 1, false)) return;
      await new Promise((r) => requestAnimationFrame(r));
    }
  }

  /** Parse the active JSON doc, transform, and write it back. On parse
   *  errors, surface the message (and jump to the position when the engine
   *  reports one — V8 does, JavaScriptCore often doesn't). */
  private transformActiveJson(transform: (parsed: unknown) => string) {
    const g = this.activeGroup;
    const t = this.activeTab;
    if (!g || !t || fileKind(t.path) !== "json") return;
    const view = this.editors.get(g.id);
    const source = view ? view.state.doc.toString() : this.docContent(t.path);
    try {
      let parsed = JSON.parse(source);
      if (settings.jsonSortKeys) parsed = sortKeysDeep(parsed);
      const output = transform(parsed);
      if (view) {
        view.dispatch({ changes: { from: 0, to: view.state.doc.length, insert: output } });
      } else {
        this.setDocContent(t.path, output);
      }
      ui.flash(output === source ? "Already formatted" : "JSON formatted ✓", "ok", 2000);
    } catch (e) {
      const msg = String(e instanceof Error ? e.message : e).replace(/^JSON Parse error: /, "");
      const m = /position (\d+)/.exec(msg);
      let loc = "";
      if (m) {
        const pos = Math.min(Number(m[1]), source.length);
        loc = ` (line ${source.slice(0, pos).split("\n").length})`;
        if (view) {
          const p = Math.min(pos, view.state.doc.length);
          view.dispatch({
            selection: { anchor: p },
            effects: EditorView.scrollIntoView(p, { y: "center" }),
          });
          view.focus();
        }
      }
      ui.flash(`Invalid JSON${loc}: ${msg}`);
    }
  }

  // ---- diff tabs -------------------------------------------------------------
  /** Open a side-by-side compare of two files in a virtual tab. */
  openDiff(left: string, right: string) {
    this.openVirtual(`diff://${left}\u001f${right}`, `${baseName(left)} ↔ ${baseName(right)}`);
  }

  /** Your unsaved edits next to the file as it is now on disk (or on the
   *  server): the left side reads the file, the right side the live buffer. */
  openChangesDiff(path: string) {
    this.openVirtual(`diff://${path}\u001f${path}`, `${baseName(path)} (your changes)`);
  }

  /** Open a diff of a file against its committed HEAD version. */
  openGitDiff(path: string) {
    this.openVirtual(`gitdiff://${path}`, `${baseName(path)} (HEAD)`);
  }

  /** Open the Agent setup table, or bring it to the front wherever it
   *  already is: one is enough. */
  openAgentSetup() {
    this.usedLast = true;
    for (const g of this.groups) {
      const at = g.tabs.findIndex((t) => t.path === AGENT_SETUP_PATH);
      if (at >= 0) {
        this.activeGroupId = g.id;
        g.activeIndex = at;
        return;
      }
    }
    this.openVirtual(AGENT_SETUP_PATH, "Agent setup");
  }

  /** A tab whose path isn't a real file — no document buffer behind it.
   *  Such tabs are dropped on session restore (readFile fails → skipped). */
  private openVirtual(vpath: string, name: string) {
    this.usedLast = true;
    this.ensureInitial();
    const g = this.activeGroup;
    if (!g) return;
    this.activeGroupId = g.id;
    const existing = g.tabs.findIndex((t) => t.path === vpath);
    if (existing >= 0) {
      g.activeIndex = existing;
      return;
    }
    g.tabs.push({ path: vpath, name });
    g.activeIndex = g.tabs.length - 1;
  }

  /** Pretty-print the active JSON document (⌘⇧F). */
  formatActive() {
    this.transformActiveJson((v) => JSON.stringify(v, null, 2));
  }

  /** Minify the active JSON document (⌘⇧M). */
  minifyActive() {
    this.transformActiveJson((v) => JSON.stringify(v));
  }

  /** Preview find requests: PreviewPane of the matching group opens its find
   *  bar whenever seq bumps (⌘F while a markdown preview is active). */
  previewFind = $state<{ groupId: string; seq: number }>({ groupId: "", seq: 0 });

  /** Focus the active editor and open its find panel — or, when the active
   *  pane is a markdown preview, open the preview's find bar. Returns false
   *  only when there's nothing searchable (e.g. image/diff pane). */
  openSearch(): boolean {
    const g = this.activeGroup;
    if (!g) return false;
    if (g.viewMode !== "edit") {
      const t = g.activeIndex >= 0 ? g.tabs[g.activeIndex] : null;
      if (!t || fileKind(t.path) !== "markdown") return false;
      this.previewFind = { groupId: g.id, seq: this.previewFind.seq + 1 };
      return true;
    }
    const view = this.editors.get(g.id);
    if (!view) return false;
    view.focus();
    openSearchPanel(view);
    return true;
  }

  /** Focus the active group's editor (for keyboard focus-switching). */
  focusActiveEditor() {
    const g = this.activeGroup;
    if (g) this.editors.get(g.id)?.focus();
  }

  /** Focus the active editor and open the go-to-line prompt. */
  gotoLine(): boolean {
    const g = this.activeGroup;
    if (!g || g.viewMode !== "edit") return false;
    const view = this.editors.get(g.id);
    if (!view) return false;
    view.focus();
    gotoLine(view);
    return true;
  }

  // ---- tab navigation ------------------------------------------------------
  setActiveTab(groupId: string, index: number) {
    const g = this.group(groupId);
    if (!g) return;
    if (index >= 0 && index < g.tabs.length) {
      g.activeIndex = index;
      this.activeGroupId = groupId;
    }
  }

  nextTab() {
    const g = this.activeGroup;
    if (g && g.tabs.length) g.activeIndex = (g.activeIndex + 1) % g.tabs.length;
  }

  prevTab() {
    const g = this.activeGroup;
    if (g && g.tabs.length)
      g.activeIndex = (g.activeIndex - 1 + g.tabs.length) % g.tabs.length;
  }

  selectTab(n: number) {
    const g = this.activeGroup;
    if (g && n >= 0 && n < g.tabs.length) g.activeIndex = n;
  }

  focusAdjacentGroup(dir: 1 | -1) {
    if (this.groups.length < 2) return;
    const idx = this.groups.findIndex((g) => g.id === this.activeGroupId);
    const next = (idx + dir + this.groups.length) % this.groups.length;
    this.usedLast = true;
    this.activeGroupId = this.groups[next].id;
  }

  // ---- outline navigation --------------------------------------------------
  registerEditor(groupId: string, view: EditorView) {
    this.editors.set(groupId, view);
  }
  unregisterEditor(groupId: string) {
    this.editors.delete(groupId);
  }
  /** HTML previews live in a cross-origin frame: they scroll to an
   *  annotation themselves, given the annotation. */
  private htmlReveals = new Map<string, (a: Annotation) => void>();
  registerHtmlReveal(groupId: string, reveal: (a: Annotation) => void) {
    this.htmlReveals.set(groupId, reveal);
  }
  unregisterHtmlReveal(groupId: string, reveal: (a: Annotation) => void) {
    if (this.htmlReveals.get(groupId) === reveal) this.htmlReveals.delete(groupId);
  }
  /** Show an annotation: in the HTML preview when that is what the active
   *  group shows, else at its line. */
  revealAnnotation(a: Annotation) {
    const g = this.activeGroup;
    const reveal = g && g.viewMode !== "edit" ? this.htmlReveals.get(g.id) : undefined;
    if (reveal) reveal(a);
    else this.scrollToLine(a.line);
  }

  registerPreview(groupId: string, el: HTMLElement) {
    this.previews.set(groupId, el);
  }
  unregisterPreview(groupId: string) {
    this.previews.delete(groupId);
  }

  /** Scroll the active group's view to a heading. */
  scrollToHeading(h: Heading) {
    const g = this.activeGroup;
    if (!g) return;
    if (g.viewMode === "edit") {
      const view = this.editors.get(g.id);
      if (!view) return;
      const lineNo = Math.min(h.line + 1, view.state.doc.lines);
      const line = view.state.doc.line(lineNo);
      view.dispatch({
        selection: { anchor: line.from },
        effects: EditorView.scrollIntoView(line.from, { y: "start" }),
      });
      view.focus();
    } else {
      const el = this.previews.get(g.id);
      const target = el?.querySelector<HTMLElement>(`#${CSS.escape(h.slug)}`);
      if (!target) return;
      // Scroll only this pane's own scroll container — never an ancestor,
      // so other split panes don't move.
      const scroller = target.closest<HTMLElement>(".preview");
      if (scroller) {
        const top =
          target.getBoundingClientRect().top -
          scroller.getBoundingClientRect().top +
          scroller.scrollTop;
        scroller.scrollTo({ top, behavior: "smooth" });
      } else {
        target.scrollIntoView({ behavior: "smooth", block: "start" });
      }
    }
  }

  /** Scroll the active group's view to a source line (annotation jump).
   *  In preview, falls back to the nearest preceding block if the exact
   *  line's block no longer exists (file changed since annotating).
   *  False when there is nothing to scroll (yet). */
  scrollToLine(line: number, focus = true): boolean {
    const g = this.activeGroup;
    if (!g) return false;
    // Ask for the editor, not for the view mode: a file without a preview shows
    // in the editor in either mode.
    const view = this.editors.get(g.id);
    if (view) {
      const lineNo = Math.max(1, Math.min(line + 1, view.state.doc.lines));
      const l = view.state.doc.line(lineNo);
      view.dispatch({
        selection: { anchor: l.from },
        effects: EditorView.scrollIntoView(l.from, { y: "start" }),
      });
      if (focus) view.focus();
      return true;
    }
    const el = this.previews.get(g.id);
    if (!el) return false;
    let found = el.querySelector<HTMLElement>(`[data-line="${line}"]`);
    if (!found) {
      let bestLine = -1;
      for (const n of el.querySelectorAll<HTMLElement>("[data-line]")) {
        const ln = Number(n.dataset.line);
        if (ln <= line && ln > bestLine) {
          bestLine = ln;
          found = n;
        }
      }
    }
    if (!found) return false;
    const target = found;
    const scroller = target.closest<HTMLElement>(".preview");
    if (scroller) {
      const top =
        target.getBoundingClientRect().top -
        scroller.getBoundingClientRect().top +
        scroller.scrollTop -
        8;
      scroller.scrollTo({ top, behavior: "smooth" });
    } else {
      target.scrollIntoView({ behavior: "smooth", block: "start" });
    }
    target.classList.add("ann-flash");
    setTimeout(() => target.classList.remove("ann-flash"), 1200);
    return true;
  }

  // ---- view mode -----------------------------------------------------------
  setViewMode(groupId: string, mode: ViewMode) {
    const g = this.group(groupId);
    if (g) g.viewMode = mode;
  }

  toggleViewActive() {
    const g = this.activeGroup;
    if (!g) return;
    // Only kinds with a preview toggle; ⌘E on the others is a no-op.
    const t = g.activeIndex >= 0 ? g.tabs[g.activeIndex] : null;
    if (!t || !hasPreview(t.path)) return;
    g.viewMode = g.viewMode === "edit" ? "preview" : "edit";
  }

  // ---- closing -------------------------------------------------------------
  closeTab(groupId: string, index: number) {
    const g = this.group(groupId);
    if (!g) return;
    g.tabs.splice(index, 1);
    if (g.tabs.length === 0) {
      if (this.groups.length > 1) {
        this.closeGroup(groupId);
        return;
      }
      g.activeIndex = -1;
    } else if (g.activeIndex >= g.tabs.length) {
      g.activeIndex = g.tabs.length - 1;
    }
    this.evictUnusedDocs();
  }

  /** Remap open docs/tabs after a file/folder rename (exact path or under it). */
  renamePath(oldPath: string, newPath: string) {
    const base = oldPath.replace(/[/\\]+$/, "");
    const remap = (p: string): string | null => {
      if (p === oldPath || p === base) return newPath;
      if (p.startsWith(base + "/")) return newPath + p.slice(base.length);
      if (p.startsWith(base + "\\")) return newPath + p.slice(base.length);
      return null;
    };
    for (const key of Object.keys(this.documents)) {
      const np = remap(key);
      if (np && np !== key) {
        this.documents[np] = this.documents[key];
        delete this.documents[key];
      }
    }
    for (const g of this.groups) {
      for (const t of g.tabs) {
        const np = remap(t.path);
        if (np) {
          t.path = np;
          t.name = np.split(/[/\\]/).filter(Boolean).pop() ?? t.name;
        }
      }
    }
  }

  /** Close any open tabs at `target` or (for folders) under it, diffs of
   *  those files too. */
  closeUnder(target: string) {
    const base = target.replace(/[/\\]+$/, "");
    const match = (tab: string) => {
      const p = tab.replace(/^(git)?diff:\/\//, "").split("\u001f")[0];
      return p === target || p === base || p.startsWith(base + "/") || p.startsWith(base + "\\");
    };
    for (const id of this.groups.map((g) => g.id)) {
      let g = this.group(id);
      while (g) {
        const i = g.tabs.findIndex((t) => match(t.path));
        if (i < 0) break;
        this.closeTab(id, i);
        g = this.group(id);
      }
    }
  }

  /** Close every tab in the group except unsaved (dirty) ones. */
  closeAll(groupId: string) {
    const g = this.group(groupId);
    if (!g) return;
    const kept = g.tabs.filter((t) => this.isDirtyPath(t.path));
    g.tabs = kept;
    if (kept.length === 0) {
      if (this.groups.length > 1) this.closeGroup(groupId);
      else g.activeIndex = -1;
    } else {
      g.activeIndex = 0;
    }
    this.evictUnusedDocs();
  }

  /** Close all tabs except the one at `keepIndex` (and any unsaved ones). */
  closeOthers(groupId: string, keepIndex: number) {
    const g = this.group(groupId);
    if (!g) return;
    const keepPath = g.tabs[keepIndex]?.path;
    const kept = g.tabs.filter((t, i) => i === keepIndex || this.isDirtyPath(t.path));
    g.tabs = kept;
    const idx = kept.findIndex((t) => t.path === keepPath);
    g.activeIndex = idx >= 0 ? idx : kept.length - 1;
    this.evictUnusedDocs();
  }

  closeGroup(id: string) {
    if (this.groups.length <= 1 || !this.layout) return;
    this.groups = this.groups.filter((g) => g.id !== id);
    this.layout = this.removeLeaf(this.layout, id);
    if (this.activeGroupId === id) {
      this.activeGroupId = this.groups[0]?.id ?? "";
    }
    this.evictUnusedDocs();
  }

  /** Drop cached buffers for files no longer open in any group (keeping
   *  unsaved ones), so closing tabs releases heap instead of leaking it
   *  for the whole session. */
  private evictUnusedDocs() {
    const open = new Set<string>();
    for (const g of this.groups) for (const t of g.tabs) open.add(t.path);
    for (const key of Object.keys(this.documents)) {
      if (!open.has(key) && !this.isDirtyPath(key)) delete this.documents[key];
    }
  }

  // ---- split / move (drag-drop) --------------------------------------------
  /** Move a tab into another group (center drop), or reorder within a group. */
  moveTab(fromId: string, fromIndex: number, toId: string, toIndex?: number) {
    const from = this.group(fromId);
    const to = this.group(toId);
    if (!from || !to) return;
    const tab = from.tabs[fromIndex];
    if (!tab) return;

    if (fromId === toId) {
      // reorder
      from.tabs.splice(fromIndex, 1);
      let at = toIndex ?? from.tabs.length;
      if (at > fromIndex) at -= 1;
      from.tabs.splice(at, 0, tab);
      from.activeIndex = from.tabs.indexOf(tab);
      return;
    }

    from.tabs.splice(fromIndex, 1);
    const existing = to.tabs.findIndex((t) => t.path === tab.path);
    if (existing >= 0) {
      to.activeIndex = existing;
    } else {
      const at = toIndex ?? to.tabs.length;
      to.tabs.splice(at, 0, { path: tab.path, name: tab.name });
      to.activeIndex = to.tabs.findIndex((t) => t.path === tab.path);
    }
    this.activeGroupId = to.id;

    if (from.tabs.length === 0) this.closeGroup(fromId);
    else if (from.activeIndex >= from.tabs.length)
      from.activeIndex = from.tabs.length - 1;
  }

  /** Drop a tab onto an edge of a target group -> split and place it there. */
  splitWithTab(
    fromId: string,
    fromIndex: number,
    targetId: string,
    edge: DropEdge,
  ) {
    if (edge === "center") {
      this.moveTab(fromId, fromIndex, targetId);
      return;
    }
    const from = this.group(fromId);
    if (!from || !this.layout) return;
    const tab = from.tabs[fromIndex];
    if (!tab) return;
    // No-op: splitting a single-tab group against itself.
    if (fromId === targetId && from.tabs.length <= 1) return;

    const ng = this.newGroup(from.viewMode);
    from.tabs.splice(fromIndex, 1);
    ng.tabs.push({ path: tab.path, name: tab.name });
    ng.activeIndex = 0;

    this.groups.push(ng);
    this.insertSplit(targetId, ng.id, edge);
    this.activeGroupId = ng.id;

    if (from.tabs.length === 0) this.closeGroup(fromId);
    else if (from.activeIndex >= from.tabs.length)
      from.activeIndex = from.tabs.length - 1;
  }

  /**
   * Split the active group: the new pane shows the active file, and the
   * original pane switches to a different open tab (if any) so both files
   * stay visible. Without a file there is nothing to show twice: an empty
   * pane could not be closed again, and took its share of the next file.
   */
  splitActive(edge: DropEdge = "right") {
    const g = this.activeGroup;
    const t = g && this.groupActiveTab(g);
    if (!t) return;
    const ng = this.newGroup(g.viewMode);
    ng.tabs.push({ path: t.path, name: t.name });
    ng.activeIndex = 0;
    // Keep a different file visible in the original group.
    if (g.tabs.length > 1) {
      const other = g.activeIndex > 0 ? g.activeIndex - 1 : 1;
      g.activeIndex = Math.min(other, g.tabs.length - 1);
    }
    this.groups.push(ng);
    this.insertSplit(g.id, ng.id, edge);
    this.activeGroupId = ng.id;
  }

  // ---- layout tree helpers -------------------------------------------------
  private insertSplit(targetId: string, newGroupId: string, edge: DropEdge) {
    if (!this.layout) return;
    const direction: Direction =
      edge === "left" || edge === "right" ? "row" : "column";
    const before = edge === "left" || edge === "top";
    this.layout = this.replaceLeaf(this.layout, targetId, (leaf) => {
      const newLeaf: LayoutNode = { type: "leaf", groupId: newGroupId, size: 1 };
      const targetLeaf: LayoutNode = { ...leaf, size: 1 };
      return {
        type: "split",
        id: uid(),
        direction,
        size: leaf.size,
        children: before ? [newLeaf, targetLeaf] : [targetLeaf, newLeaf],
      };
    });
  }

  private replaceLeaf(
    node: LayoutNode,
    groupId: string,
    fn: (leaf: Extract<LayoutNode, { type: "leaf" }>) => LayoutNode,
  ): LayoutNode {
    if (node.type === "leaf") {
      return node.groupId === groupId ? fn(node) : node;
    }
    return {
      ...node,
      children: node.children.map((c) => this.replaceLeaf(c, groupId, fn)),
    };
  }

  private removeLeaf(node: LayoutNode, groupId: string): LayoutNode {
    if (node.type === "leaf") return node;
    const children = node.children
      .map((c) => this.removeLeaf(c, groupId))
      .filter((c) => !(c.type === "leaf" && c.groupId === groupId));
    if (children.length === 1) {
      // collapse single-child split, preserving the parent's size slot
      return { ...children[0], size: node.size };
    }
    return { ...node, children };
  }

  resize(node: LayoutNode, _index: number, sizes: number[]) {
    if (node.type !== "split") return;
    node.children.forEach((c, i) => {
      if (sizes[i] !== undefined) c.size = sizes[i];
    });
  }

  // ---- session persistence -------------------------------------------------
  serialize(): SessionState {
    return {
      layout: $state.snapshot(this.layout) as LayoutNode | null,
      groups: this.groups.map((g) => ({
        id: g.id,
        viewMode: g.viewMode,
        activeIndex: g.activeIndex,
        tabPaths: g.tabs.map((t) => t.path),
      })),
      activeGroupId: this.activeGroupId,
    };
  }

  async restore(state: SessionState | null): Promise<boolean> {
    if (!state || !state.layout || !state.groups?.length) return false;
    try {
      const groups: EditorGroup[] = [];
      for (const g of state.groups) {
        const tabs: Tab[] = [];
        for (const path of g.tabPaths) {
          try {
            if (!isImage(path)) await this.ensureDoc(path);
            tabs.push({ path, name: baseName(path) });
          } catch {
            /* file gone — skip */
          }
        }
        groups.push({
          id: g.id,
          tabs,
          activeIndex: Math.min(g.activeIndex, tabs.length - 1),
          viewMode: g.viewMode,
        });
      }
      // Prune layout leaves for groups that ended up empty.
      const nonEmpty = new Set(groups.filter((g) => g.tabs.length).map((g) => g.id));
      if (nonEmpty.size === 0) return false;
      let layout: LayoutNode | null = state.layout;
      for (const g of groups) {
        if (!nonEmpty.has(g.id) && layout) layout = this.removeLeaf(layout, g.id);
      }
      this.groups = groups.filter((g) => nonEmpty.has(g.id));
      this.layout = layout;
      this.activeGroupId = nonEmpty.has(state.activeGroupId)
        ? state.activeGroupId
        : this.groups[0].id;
      return true;
    } catch (e) {
      console.error("Failed to restore session:", e);
      return false;
    }
  }
}

export const groups = new GroupsStore();
