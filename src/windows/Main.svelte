<script lang="ts">
  import { onMount, tick } from "svelte";
  import { listen } from "@tauri-apps/api/event";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import { open as openDialog, save as saveDialog } from "@tauri-apps/plugin-dialog";
  import { api, type ScriptMeta, type UpdateInfo } from "../lib/api";
  import { spokenWordCount, formatDuration, highlight } from "../lib/script";
  import { settings, loadSettings } from "../lib/settings.svelte";
  import Icon from "../lib/Icon.svelte";
  import Inspector from "./main/Inspector.svelte";
  import HotkeysDialog from "./main/HotkeysDialog.svelte";
  import RemoteDialog from "./main/RemoteDialog.svelte";
  import UpdateDialog from "./main/UpdateDialog.svelte";
  import RehearsalsDialog from "./main/RehearsalsDialog.svelte";
  import AiDialog from "./main/AiDialog.svelte";
  import { getCurrentWebview } from "@tauri-apps/api/webview";

  const win = getCurrentWindow();

  let scripts = $state<ScriptMeta[]>([]);
  let selected = $state<string | null>(null);
  let title = $state("");
  let body = $state("");
  let query = $state("");
  let saving = $state<"idle" | "pending" | "saved" | "error">("idle");
  let confirmDelete = $state(false);
  let showHotkeys = $state(false);
  let showRemote = $state(false);
  let showUpdate = $state(false);
  let update = $state<UpdateInfo | null>(null);
  let showRehearsals = $state(false);
  let ai = $state<{ start: number; end: number } | null>(null);
  let undo = $state<{ title: string; body: string; id: string } | null>(null);
  let dropping = $state(false);
  let takeCount = $state(0);
  let prompterOpen = $state(false);
  let toast = $state("");
  let titleInput: HTMLInputElement | undefined = $state();
  let editor: HTMLTextAreaElement | undefined = $state();
  let backdrop: HTMLDivElement | undefined = $state();
  const marked = $derived(highlight(body));

  const filtered = $derived(
    query.trim()
      ? scripts.filter((s) => (s.title + " " + s.preview).toLowerCase().includes(query.trim().toLowerCase()))
      : scripts,
  );
  const words = $derived(spokenWordCount(body));
  const readTime = $derived((words / Math.max(40, settings.wpm)) * 60);

  function say(msg: string, ms = 3200) {
    toast = msg;
    if (!msg.startsWith("Rewrote")) undo = null;
    setTimeout(() => {
      if (toast === msg) {
        toast = "";
        undo = null;
      }
    }, ms);
  }

  /** One dialog at a time. */
  function closeDialogs() {
    showRehearsals = false;
    showRemote = false;
    showUpdate = false;
    showHotkeys = false;
    ai = null;
  }

  function openAi() {
    closeDialogs();
    ai = { start: editor?.selectionStart ?? 0, end: editor?.selectionEnd ?? 0 };
  }

  function applyAi(next: string, label: string) {
    if (!selected) return;
    const prev = { id: selected, title, body };
    body = next;
    edited();
    ai = null;
    say(`Rewrote: ${label}`, 8000);
    undo = prev;
  }

  function undoAi() {
    if (!undo || undo.id !== selected) return;
    body = undo.body;
    edited();
    undo = null;
    toast = "";
  }

  async function countTakes() {
    takeCount = selected ? (await api.listRehearsals(selected)).length : 0;
  }
  $effect(() => {
    selected;
    countTakes();
  });

  async function refresh() {
    scripts = await api.listScripts();
  }

  async function select(id: string) {
    await flush();
    const s = await api.getScript(id);
    if (!s) return;
    selected = s.id;
    title = s.title;
    body = s.body;
    saving = "idle";
    confirmDelete = false;
  }

  // ---- autosave -------------------------------------------------------------

  let saveTimer: ReturnType<typeof setTimeout> | undefined;
  let pendingSave: (() => Promise<void>) | null = null;

  function edited() {
    if (!selected) return;
    const id = selected;
    const t = title;
    const b = body;
    saving = "pending";
    pendingSave = async () => {
      try {
        const updated = await api.updateScript(id, t.trim() || "Untitled script", b);
        const i = scripts.findIndex((s) => s.id === id);
        if (i >= 0) {
          const meta = {
            ...scripts[i],
            title: t.trim() || "Untitled script",
            preview: b.replace(/^#.*$/gm, "").replace(/\s+/g, " ").trim().slice(0, 120),
            words: spokenWordCount(b),
            updated,
          };
          scripts = [meta, ...scripts.filter((s) => s.id !== id)];
        }
        if (selected === id) saving = "saved";
      } catch (e) {
        saving = "error";
        say(`Couldn't save: ${e}`);
      }
    };
    clearTimeout(saveTimer);
    saveTimer = setTimeout(flush, 400);
  }

  async function flush() {
    clearTimeout(saveTimer);
    const job = pendingSave;
    pendingSave = null;
    if (job) await job();
  }

  // ---- actions ----------------------------------------------------------------

  async function newScript(t = "Untitled script", b = "") {
    await flush();
    const s = await api.createScript(t, b);
    await refresh();
    await select(s.id);
    await tick();
    if (!b) {
      titleInput?.focus();
      titleInput?.select();
    }
  }

  async function remove() {
    if (!selected) return;
    if (!confirmDelete) {
      confirmDelete = true;
      setTimeout(() => (confirmDelete = false), 3000);
      return;
    }
    const id = selected;
    clearTimeout(saveTimer);
    pendingSave = null;
    await api.deleteScript(id);
    await refresh();
    selected = null;
    if (scripts.length) await select(scripts[0].id);
    else {
      title = "";
      body = "";
    }
  }

  let importExts: string[] = ["txt", "md", "markdown", "text", "docx", "odt", "pdf"];

  async function importPath(path: string) {
    try {
      const doc = await api.importFile(path);
      await newScript(doc.title, doc.body);
      say(`Imported ${doc.title}`);
    } catch (e) {
      say(`Couldn't import: ${e}`, 6000);
    }
  }

  async function importFile() {
    const path = await openDialog({
      multiple: false,
      filters: [
        { name: "Scripts and documents", extensions: importExts },
        { name: "Word", extensions: ["docx"] },
        { name: "PDF", extensions: ["pdf"] },
      ],
    });
    if (!path || Array.isArray(path)) return;
    await importPath(path);
  }

  async function exportFile() {
    if (!selected) return;
    await flush();
    const safe = (title.trim() || "script").replace(/[\\/:*?"<>|]+/g, "-");
    const path = await saveDialog({ defaultPath: `${safe}.md`, filters: [{ name: "Markdown", extensions: ["md", "txt"] }] });
    if (!path) return;
    try {
      await api.writeTextFile(path, body);
      say("Exported");
    } catch (e) {
      say(`Couldn't export: ${e}`);
    }
  }

  async function start() {
    if (!selected) return;
    await flush();
    await api.openPrompter(selected);
    prompterOpen = true;
  }

  /** Open the prompter on this script and the recorder beside it. */
  async function record() {
    if (!selected) return;
    await start();
    await api.recOpen();
  }

  /** Keep the highlighting under the text as it scrolls. */
  function syncScroll() {
    if (backdrop && editor) backdrop.scrollTop = editor.scrollTop;
  }

  /** The markup buttons under the editor. Typed in as if by hand, so Ctrl+Z undoes them. */
  function insert(kind: "heading" | "bold" | "note" | "pause" | "divider") {
    if (!editor) return;
    editor.focus();
    const { selectionStart: a, selectionEnd: b, value } = editor;
    const sel = value.slice(a, b);
    const lineStart = value.lastIndexOf("\n", a - 1) + 1;
    let text: string;
    let select: [number, number] | null = null;
    // Pauses and dividers go on a line of their own, after the line you're on.
    const ownLine = (t: string) => {
      const end = value.indexOf("\n", b) === -1 ? value.length : value.indexOf("\n", b);
      if (!value.slice(lineStart, end).trim()) {
        editor!.setSelectionRange(lineStart, end);
        return t;
      }
      editor!.setSelectionRange(end, end);
      return "\n" + t;
    };
    const line = value.slice(lineStart).split("\n")[0].trim();
    if (kind === "heading") {
      if (/^#{1,6}\s/.test(line)) return;
      if (/^(\[\s*pause\s*\]|-{3,}|\*{3,}|_{3,})$/i.test(line)) text = ownLine("# ");
      else {
        editor.setSelectionRange(lineStart, lineStart);
        text = "# ";
      }
    } else if (kind === "bold") {
      text = `**${sel || "stressed words"}**`;
      if (!sel) select = [a + 2, a + 2 + "stressed words".length];
    } else if (kind === "note") {
      text = `[${sel || "note to self"}]`;
      if (!sel) select = [a + 1, a + 1 + "note to self".length];
    } else text = ownLine(kind === "pause" ? "[pause]" : "---");
    document.execCommand("insertText", false, text);
    if (select) editor.setSelectionRange(...select);
  }

  function onKey(e: KeyboardEvent) {
    const mod = e.ctrlKey || e.metaKey;
    if (mod && e.key === "Enter") {
      e.preventDefault();
      start();
    } else if (mod && !e.shiftKey && e.key.toLowerCase() === "r") {
      e.preventDefault();
      record();
    } else if (mod && e.key.toLowerCase() === "n") {
      e.preventDefault();
      newScript();
    } else if (mod && e.key.toLowerCase() === "k" && selected) {
      e.preventDefault();
      openAi();
    } else if (mod && e.key.toLowerCase() === "s") {
      e.preventDefault();
      flush();
    }
  }

  function when(ms: number) {
    const d = (Date.now() - ms) / 1000;
    if (d < 60) return "Just now";
    if (d < 3600) return `${Math.floor(d / 60)} min ago`;
    if (d < 86400) return `${Math.floor(d / 3600)} h ago`;
    return new Date(ms).toLocaleDateString(undefined, { month: "short", day: "numeric" });
  }

  onMount(() => {
    loadSettings();
    (async () => {
      await refresh();
      const cur = await api.currentScript();
      if (cur && scripts.some((s) => s.id === cur)) await select(cur);
      else if (scripts.length) await select(scripts[0].id);
      prompterOpen = await api.prompterOpen();
    })();
    api.importExtensions().then((e) => (importExts = e));
    const un = listen("reko:prompter-closed", () => (prompterOpen = false));
    const unTakes = listen<string>("reko:rehearsal-saved", (e) => e.payload === selected && countTakes());
    // Drop documents onto the window to import them.
    const unDrop = getCurrentWebview().onDragDropEvent(async (e) => {
      const p = e.payload;
      if (p.type === "enter" || p.type === "over") dropping = true;
      else if (p.type === "leave") dropping = false;
      else if (p.type === "drop") {
        dropping = false;
        const files = p.paths.filter((f) => importExts.includes(f.split(".").pop()?.toLowerCase() ?? ""));
        if (!files.length) return say("Reko can import .txt, .md, .docx, .odt and .pdf files");
        for (const f of files) await importPath(f);
      }
    });
    const unRemote = listen("reko:show-remote", () => {
      closeDialogs();
      showRemote = true;
    });
    const unUpdate = listen<UpdateInfo>("reko:update-available", (e) => (update = e.payload));
    const unMain = listen<string>("reko:main-action", (e) => {
      if (e.payload === "check-updates") {
        closeDialogs();
        showUpdate = true;
        return;
      }
      if (!selected) return;
      if (e.payload === "rehearsals") {
        closeDialogs();
        showRehearsals = true;
      }
      else if (e.payload === "rewrite") openAi();
    });
    // Scripts changed outside the app, by the `reko script` commands.
    const unLib = listen<{ changed: string[]; removed: string[] }>("reko:library-changed", async (e) => {
      const { changed, removed } = e.payload;
      await refresh();
      if (!selected) {
        if (scripts.length) await select(scripts[0].id);
      } else if (removed.includes(selected)) {
        clearTimeout(saveTimer);
        pendingSave = null;
        selected = null;
        title = "";
        body = "";
        if (scripts.length) await select(scripts[0].id);
        say("That script was deleted from the terminal");
      } else if (changed.includes(selected)) {
        // Mid-edit, what's being typed here wins: it saves over the outside change.
        if (pendingSave) return say("This script was changed from the terminal while you were typing. Your version was kept.", 6000);
        const s = await api.getScript(selected);
        if (s && s.id === selected && (s.title !== title || s.body !== body)) {
          title = s.title;
          body = s.body;
          saving = "idle";
          say("Updated from the terminal");
        }
      }
    });
    // `reko script open <script>` shows the script here as well as in the prompter.
    const unSelect = listen<string>("reko:select", async (e) => {
      await refresh();
      if (e.payload !== selected && scripts.some((s) => s.id === e.payload)) await select(e.payload);
      prompterOpen = await api.prompterOpen();
    });
    const onBlur = () => flush();
    window.addEventListener("blur", onBlur);
    return () => {
      un.then((f) => f());
      unRemote.then((f) => f());
      unTakes.then((f) => f());
      unMain.then((f) => f());
      unUpdate.then((f) => f());
      unDrop.then((f) => f());
      unLib.then((f) => f());
      unSelect.then((f) => f());
      window.removeEventListener("blur", onBlur);
    };
  });
</script>

<svelte:window onkeydown={onKey} />

<div class="app">
  <header class="titlebar" role="toolbar" tabindex="-1" data-tauri-drag-region ondblclick={() => win.toggleMaximize()}>
    <div class="brand" data-tauri-drag-region>
      <svg width="17" height="17" viewBox="40 40 432 432" aria-hidden="true">
        <mask id="reko-mark"><rect x="0" y="0" width="512" height="512" fill="#fff" /><g stroke="#000" stroke-width="28" stroke-linecap="round"><path d="M182 256 H330" /><path d="M182 308 H330" /><path d="M182 360 H278" /></g></mask>
        <path d="M 74 200 L 112 86 L 222 182 L 290 182 L 400 86 L 438 200 L 380 404 Q 256 428 132 404 Z" fill="currentColor" stroke="currentColor" stroke-width="40" stroke-linejoin="round" mask="url(#reko-mark)" />
      </svg>
      Reko
    </div>
    <div class="win-btns">
      {#if update}
        <button class="update-pill" title="Reko {update.version} is available" onclick={() => { closeDialogs(); showUpdate = true; }}>
          <Icon name="download" size={12} /> Update
        </button>
      {/if}
      <button class="btn ghost icon" title="Phone remote" onclick={() => (showRemote = true)}><Icon name="phone" /></button>
      <button class="btn ghost icon" title="Shortcuts" onclick={() => (showHotkeys = true)}><Icon name="keyboard" /></button>
      <span class="sep"></span>
      <button class="btn ghost icon" title="Minimize" onclick={() => win.minimize()}><Icon name="minimize" size={14} /></button>
      <button class="btn ghost icon" title="Maximize" onclick={() => win.toggleMaximize()}><Icon name="maximize" size={12} /></button>
      <button class="btn ghost icon close" title="Close to tray" onclick={() => win.close()}><Icon name="close" size={14} /></button>
    </div>
  </header>

  <div class="body">
    <aside class="sidebar">
      <div class="side-top">
        <label class="search">
          <Icon name="search" size={14} />
          <input placeholder="Search scripts" bind:value={query} />
        </label>
        <button class="btn icon" title="New script (Ctrl+N)" onclick={() => newScript()}><Icon name="plus" size={15} /></button>
      </div>
      <div class="list">
        {#each filtered as s (s.id)}
          <button class="item" class:active={s.id === selected} onclick={() => select(s.id)}>
            <div class="item-title">{s.title || "Untitled script"}</div>
            <div class="item-preview">{s.preview || "Empty"}</div>
            <div class="item-meta tnum">{s.words} words · {when(s.updated)}</div>
          </button>
        {:else}
          <div class="list-empty">{query ? "No matches" : "No scripts yet"}</div>
        {/each}
      </div>
      <div class="side-bottom">
        <button class="btn ghost" onclick={importFile}><Icon name="upload" size={14} /> Import</button>
      </div>
    </aside>

    <main class="editor">
      {#if selected}
        <div class="editor-bar">
          <span class="stat tnum">{words} words</span>
          <span class="stat tnum">≈ {formatDuration(readTime)} at {settings.wpm} wpm</span>
          <span class="save-state">
            {#if saving === "pending"}Saving…{:else if saving === "saved"}Saved{:else if saving === "error"}Not saved{/if}
          </span>
          <span class="grow"></span>
          <button class="btn ghost" title="Rewrite with Claude (Ctrl+K)" onclick={openAi}><Icon name="pen" size={14} /> Rewrite</button>
          <button class="btn ghost" title="Rehearsals: how each read-through went" onclick={() => (showRehearsals = true)}>
            <Icon name="chart" size={14} />{takeCount ? `${takeCount} take${takeCount === 1 ? "" : "s"}` : ""}
          </button>
          <button class="btn ghost icon" title="Export" onclick={exportFile}><Icon name="download" size={15} /></button>
          <button class="btn ghost" class:danger={confirmDelete} onclick={remove}>
            <Icon name="trash" size={14} />{confirmDelete ? "Click again to delete" : ""}
          </button>
        </div>
        <div class="editor-scroll">
          <div class="page">
            <input
              class="title"
              bind:this={titleInput}
              bind:value={title}
              oninput={edited}
              placeholder="Untitled script"
              spellcheck="false"
            />
            <div class="ed">
              <div class="hl" bind:this={backdrop} aria-hidden="true">{@html marked}</div>
              <textarea
                bind:this={editor}
                bind:value={body}
                oninput={edited}
                onscroll={syncScroll}
                placeholder="Write or paste your script…"
                spellcheck="true"
              ></textarea>
            </div>
          </div>
        </div>
        <div class="hints">
          <button title="Section heading: shown small, not read out" onclick={() => insert("heading")}># Section</button>
          <button title="Stress: shown bold" onclick={() => insert("bold")}>**bold**</button>
          <button title="Note to self: shown dimmed, never read out" onclick={() => insert("note")}>[note]</button>
          <button title="Pause: constant scrolling stops here" onclick={() => insert("pause")}>[pause]</button>
          <button title="Divider" onclick={() => insert("divider")}>---</button>
          <span class="grow"></span>
          <span class="subtle"><span class="kbd">Ctrl</span> <span class="kbd">Enter</span> to start · <span class="kbd">Ctrl</span> <span class="kbd">R</span> to record</span>
        </div>
      {:else}
        <div class="blank">
          {#if scripts.length}
            <p>Pick a script on the left, or start a new one.</p>
            <button class="btn" onclick={() => newScript()}><Icon name="plus" size={14} /> New script</button>
          {:else}
            <h2>Write your first script</h2>
            <p>Type it here, or bring one in from a .txt, .md, .docx, .odt or .pdf file. You can also drop files onto this window.</p>
            <div class="blank-btns">
              <button class="btn primary lg" onclick={() => newScript()}><Icon name="plus" size={14} /> New script</button>
              <button class="btn lg" onclick={importFile}><Icon name="upload" size={14} /> Import a file</button>
            </div>
          {/if}
        </div>
      {/if}
    </main>

    <Inspector canStart={!!selected} {prompterOpen} onStart={start} onRecord={record} />
  </div>

  {#if toast}
    <div class="toast">
      {toast}
      {#if undo}<button class="undo" onclick={undoAi}>Undo</button>{/if}
    </div>
  {/if}
  {#if dropping}
    <div class="drop"><div>Drop to import<span>.txt .md .docx .odt .pdf</span></div></div>
  {/if}
  {#if showRehearsals && selected}
    <RehearsalsDialog scriptId={selected} {title} onClose={() => (showRehearsals = false)} />
  {/if}
  {#if ai && selected}
    <AiDialog {body} selStart={ai.start} selEnd={ai.end} onApply={applyAi} onClose={() => (ai = null)} />
  {/if}
  {#if showUpdate}
    <UpdateDialog initial={update} onClose={() => (showUpdate = false)} />
  {/if}
  {#if showRemote}
    <RemoteDialog onClose={() => (showRemote = false)} />
  {/if}
  {#if showHotkeys}
    <HotkeysDialog onClose={() => (showHotkeys = false)} />
  {/if}
</div>

<style>
  .app {
    display: flex;
    flex-direction: column;
    height: 100vh;
    background: var(--bg);
    border-radius: 10px;
    overflow: hidden;
    box-shadow: inset 0 0 0 1px var(--line-strong);
  }
  :global(html[data-window="main"]:fullscreen) .app {
    border-radius: 0;
  }

  .titlebar {
    display: flex;
    align-items: center;
    height: 40px;
    padding: 0 6px 0 14px;
    flex: none;
    border-bottom: 1px solid var(--line);
    background: var(--sidebar);
  }
  .brand {
    display: flex;
    align-items: center;
    gap: 8px;
    font-weight: 600;
    flex: 1;
    align-self: stretch;
  }
  .brand svg {
    pointer-events: none;
  }
  .win-btns {
    display: flex;
    align-items: center;
    gap: 2px;
  }
  .update-pill {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    height: 24px;
    margin-right: 6px;
    padding: 0 10px;
    border: 0;
    border-radius: 999px;
    background: var(--inverse-bg);
    color: var(--inverse-ink);
    font: 500 12px var(--font);
    cursor: pointer;
  }
  .update-pill:hover {
    opacity: 0.9;
  }
  .sep {
    width: 1px;
    height: 16px;
    background: var(--line-strong);
    margin: 0 6px;
  }
  .close:hover {
    background: var(--rec) !important;
    color: #fff !important;
  }

  .body {
    flex: 1;
    display: flex;
    min-height: 0;
  }

  .sidebar {
    width: 230px;
    flex: none;
    display: flex;
    flex-direction: column;
    background: var(--sidebar);
    border-right: 1px solid var(--line);
  }
  .side-top {
    display: flex;
    gap: 6px;
    padding: 10px;
  }
  .search {
    flex: 1;
    display: flex;
    align-items: center;
    gap: 6px;
    height: 28px;
    padding: 0 8px;
    border-radius: var(--r-s);
    background: var(--field);
    box-shadow: inset 0 0 0 1px var(--line);
    color: var(--ink-3);
  }
  .search input {
    flex: 1;
    border: 0;
    background: none;
    color: var(--ink);
  }
  .list {
    flex: 1;
    overflow-y: auto;
    padding: 0 6px 6px;
  }
  .item {
    display: block;
    width: 100%;
    text-align: left;
    padding: 9px 10px;
    border-radius: var(--r);
    margin-bottom: 1px;
  }
  .item:hover {
    background: var(--hover);
  }
  .item.active {
    background: var(--active);
  }
  .item-title {
    font-weight: 600;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .item-preview {
    color: var(--ink-2);
    font-size: 12px;
    margin-top: 2px;
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }
  .item-meta {
    color: var(--ink-3);
    font-size: 11.5px;
    margin-top: 4px;
  }
  .list-empty {
    padding: 24px 10px;
    text-align: center;
    color: var(--ink-3);
  }
  .side-bottom {
    padding: 8px 10px;
    border-top: 1px solid var(--line);
  }

  .editor {
    flex: 1;
    display: flex;
    flex-direction: column;
    min-width: 0;
  }
  .editor-bar {
    display: flex;
    align-items: center;
    gap: 14px;
    height: 44px;
    padding: 0 10px 0 20px;
    border-bottom: 1px solid var(--line);
    flex: none;
  }
  .stat {
    white-space: nowrap;
    color: var(--ink-2);
    font-size: 12px;
  }
  .save-state {
    white-space: nowrap;
    color: var(--ink-3);
    font-size: 12px;
  }
  .grow {
    flex: 1;
  }
  .danger {
    color: var(--rec) !important;
  }
  .editor-scroll {
    flex: 1;
    min-height: 0;
    display: flex;
  }
  .page {
    flex: 1;
    display: flex;
    flex-direction: column;
    max-width: 760px;
    margin: 0 auto;
    padding: 24px 28px 0;
    width: 100%;
  }
  .title {
    border: 0;
    background: none;
    font-size: 24px;
    font-weight: 650;
    letter-spacing: -0.01em;
    padding: 0;
    margin-bottom: 14px;
  }
  .title::placeholder,
  textarea::placeholder {
    color: var(--ink-3);
  }
  /* The text area is transparent and sits exactly over its highlighted copy:
     same font, size, wrapping, padding and (always shown) scrollbar. */
  .ed {
    flex: 1;
    min-height: 0;
    display: grid;
  }
  .ed > * {
    grid-area: 1 / 1;
    min-height: 0;
    margin: 0;
    padding: 0 0 32px;
    border: 0;
    font: 15.5px/1.75 var(--font);
    font-feature-settings: "cv11", "ss03";
    letter-spacing: normal;
    white-space: pre-wrap;
    overflow-wrap: break-word;
    word-break: normal;
    tab-size: 4;
    overflow-y: scroll;
  }
  .hl {
    color: var(--ink);
    pointer-events: none;
  }
  .hl::-webkit-scrollbar-thumb {
    background: transparent;
  }
  .hl :global(.h-mark) {
    color: var(--ink-3);
  }
  .hl :global(.h-head) {
    color: var(--ink-2);
  }
  .hl :global(.h-note) {
    color: var(--ink-3);
  }
  .hl :global(.h-bold) {
    /* bold without changing letter widths */
    text-shadow: 0.35px 0 0 currentColor, -0.35px 0 0 currentColor;
  }
  .hl :global(.h-pause) {
    color: var(--warn);
    background: color-mix(in srgb, var(--warn) 12%, transparent);
    box-shadow: 0 0 0 3px color-mix(in srgb, var(--warn) 12%, transparent);
    border-radius: 2px;
  }
  textarea {
    background: none;
    color: transparent;
    caret-color: var(--ink);
    resize: none;
    user-select: text;
    -webkit-user-select: text;
    cursor: text;
  }
  textarea:focus-visible {
    outline: none;
  }
  textarea::selection {
    color: transparent;
    background: color-mix(in srgb, var(--focus) 35%, transparent);
  }
  .hints {
    white-space: nowrap;
    overflow: hidden;
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 8px 20px;
    border-top: 1px solid var(--line);
    font-size: 11.5px;
    flex: none;
  }
  .hints button {
    flex: none;
    font-family: ui-monospace, "Ubuntu Mono", monospace;
    padding: 1px 6px;
    border-radius: 4px;
    background: var(--active);
    color: var(--ink-2);
    transition: background 0.12s var(--ease), color 0.12s var(--ease);
  }
  .hints button:hover {
    background: color-mix(in srgb, var(--active), var(--ink) 8%);
    color: var(--ink);
  }
  .hints .kbd {
    height: 16px;
    min-width: 16px;
    font-size: 10.5px;
  }
  .blank {
    flex: 1;
    display: grid;
    place-content: center;
    justify-items: center;
    gap: 10px;
    padding: 0 40px;
    text-align: center;
    color: var(--ink-3);
  }
  .blank h2 {
    margin: 0;
    font-size: 20px;
    font-weight: 650;
    color: var(--ink);
  }
  .blank p {
    margin: 0;
    max-width: 360px;
  }
  .blank .btn:not(.primary) {
    color: var(--ink);
  }
  .blank-btns {
    display: flex;
    gap: 8px;
    margin-top: 8px;
  }

  .toast {
    position: fixed;
    left: 50%;
    bottom: 22px;
    transform: translateX(-50%);
    padding: 8px 14px;
    border-radius: var(--r);
    background: var(--inverse-bg);
    color: var(--inverse-ink);
    font-weight: 500;
    animation: enter 0.18s var(--ease);
    box-shadow: 0 8px 24px rgb(0 0 0 / 0.3);
    display: flex;
    align-items: center;
    gap: 12px;
  }
  .undo {
    border: 0;
    background: none;
    color: inherit;
    font: inherit;
    font-weight: 600;
    text-decoration: underline;
    cursor: pointer;
    padding: 0;
  }
  .drop {
    position: fixed;
    inset: 10px;
    display: grid;
    place-items: center;
    border: 2px dashed var(--line-strong);
    border-radius: 12px;
    background: rgb(0 0 0 / 0.5);
    z-index: 30;
    pointer-events: none;
    font-size: 16px;
    font-weight: 600;
  }
  .drop div {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 4px;
  }
  .drop span {
    font-size: 12px;
    font-weight: 400;
    color: var(--ink-2);
  }
</style>
