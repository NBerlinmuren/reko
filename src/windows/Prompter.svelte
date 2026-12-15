<script lang="ts">
  import { onMount, tick, untrack } from "svelte";
  import { emit, listen } from "@tauri-apps/api/event";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import { api, type Script } from "../lib/api";
  import { parse, formatDuration } from "../lib/script";
  import { settings, update, loadSettings, FONTS, clamp } from "../lib/settings.svelte";
  import Icon from "../lib/Icon.svelte";
  import { Take } from "../lib/rehearsal";

  const win = getCurrentWindow();

  let script = $state<Script | null>(null);
  const parsed = $derived(parse(script?.body ?? ""));

  let content: HTMLDivElement | undefined = $state();
  let vh = $state(0);
  let contentH = $state(0);

  let pos = $state(0); // px scrolled from the top
  let playing = $state(false);
  let countdown = $state(0);
  let locked = $state(false);
  let fullscreen = $state(false);
  let pointerInside = $state(false);
  let idle = $state(false);

  // Voice / sound modes
  let listening = $state(false);
  let starting = $state(false);
  let speaking = $state(false);
  let level = $state(0);
  let heard = $state("");
  let notice = $state("");
  let currentWord = -1;
  let followTarget: number | null = null;
  let wordEls: HTMLElement[] = [];

  // Docked to the top edge (and around a MacBook notch)
  let docked = $state(false);
  let notchH = $state(0);

  let velocity = 0; // current px/s, eases toward the target
  let glide: number | null = null; // animated jump target
  const consumedPauses = new Set<number>();

  const lineH = $derived(settings.fontSize * settings.lineHeight);
  const pxPerSec = $derived(settings.speed * 0.1 * lineH);
  const topPad = $derived(Math.round(vh * settings.readingLinePos));
  const maxPos = $derived(Math.max(0, contentH - vh));
  const progress = $derived(maxPos ? pos / maxPos : 0);
  const remaining = $derived(pxPerSec ? (maxPos - pos) / pxPerSec : 0);
  // Whole seconds, so state updates go out once a second rather than every frame.
  const remainingSec = $derived(Math.round(remaining));
  const chrome = $derived(!locked && (pointerInside || !playing) && !idle);

  // ---- pictures: [picture: file] lines in the script ------------------------
  // The picture of the part at the reading line stays up in a panel under the
  // text, so it can be looked at while that part is read.

  let winW = $state(0);
  let winH = $state(0);
  const hasPictures = $derived(parsed.blocks.some((b) => b.kind === "picture" || (b.kind === "heading" && !!b.picture)));
  const picH = $derived(hasPictures ? Math.round(Math.min(winH * 0.58, (winW * 9) / 16)) : 0);
  /** Where each heading and picture line sits in the text, top to bottom. */
  let anchors = $state<{ top: number; src: string }[]>([]);
  const picSrc = $derived.by(() => {
    const y = pos + topPad + notchH + lineH;
    let src = "";
    for (const a of anchors) {
      if (a.top > y) break;
      src = a.src;
    }
    return src;
  });
  /** File path -> an address the window can show, or "!" and why it can't. */
  let picUrls = $state<Record<string, string>>({});
  const picAsked = new Set<string>();
  const PIC_TYPES: Record<string, string> = { jpg: "image/jpeg", jpeg: "image/jpeg", webp: "image/webp", gif: "image/gif", avif: "image/avif", bmp: "image/bmp" };

  async function loadPicture(src: string) {
    try {
      const bytes = await api.readPicture(src);
      const ext = src.split(".").pop()?.toLowerCase() ?? "";
      picUrls[src] = URL.createObjectURL(new Blob([bytes], { type: PIC_TYPES[ext] ?? "image/png" }));
    } catch (e) {
      picUrls[src] = `!${e}`;
    }
  }

  $effect(() => {
    // Measured again whenever the text or its layout changes.
    void parsed;
    void contentH;
    void vh;
    if (!content) return;
    const found = [...content.querySelectorAll<HTMLElement>("[data-pic]")].map((el) => ({ top: el.offsetTop, src: el.dataset.pic ?? "" }));
    untrack(() => {
      anchors = found;
      for (const a of found) {
        if (a.src && !picAsked.has(a.src)) {
          picAsked.add(a.src);
          loadPicture(a.src);
        }
      }
    });
  });

  const bg = $derived(`color-mix(in srgb, ${settings.bgColor} ${Math.round(settings.bgOpacity * 100)}%, transparent)`);
  const mirror = $derived(`scale(${settings.mirrorX ? -1 : 1}, ${settings.mirrorY ? -1 : 1})`);
  const mask = $derived.by(() => {
    if (!settings.dimRead) return "none";
    const a = Math.max(0, topPad - lineH * 0.9);
    return `linear-gradient(to bottom, rgb(0 0 0 / 0.32) 0px, rgb(0 0 0 / 0.32) ${a}px, #000 ${topPad}px, #000 calc(100% - 28px), rgb(0 0 0 / 0.5) 100%)`;
  });

  // ---- animation loop: runs only while something moves -------------------

  let raf = 0;
  let last = 0;
  let lastPosSent = 0;
  let lastPosValue = -1;

  function kick() {
    if (!raf) {
      last = performance.now();
      raf = requestAnimationFrame(frame);
    }
  }

  function frame(t: number) {
    const dt = Math.min(0.05, (t - last) / 1000);
    last = t;

    if (glide !== null) {
      const d = glide - pos;
      if (Math.abs(d) < 0.5) {
        pos = glide;
        glide = null;
      } else {
        pos += d * Math.min(1, dt * 12);
      }
    }

    if (followTarget !== null && glide === null) {
      const d = followTarget - pos;
      if (Math.abs(d) < 0.5) {
        pos = followTarget;
        followTarget = null;
      } else {
        // Ease toward the reader's line: quick enough to keep up, slow enough to read.
        pos += Math.sign(d) * Math.min(Math.abs(d), Math.max(Math.abs(d) * dt * 4, lineH * 1.5 * dt));
      }
    }

    const moving =
      settings.mode === "constant" ? playing && countdown === 0 : settings.mode === "sound" ? playing && speaking : false;
    const target = moving ? pxPerSec : 0;
    velocity += (target - velocity) * Math.min(1, dt * 5);
    if (target === 0 && Math.abs(velocity) < 0.3) velocity = 0;
    if (velocity) {
      pos += velocity * dt;
      checkPauses();
    }

    if (pos >= maxPos) {
      pos = maxPos;
      if (playing && countdown === 0 && settings.mode === "constant") playing = false;
    }
    if (pos < 0) pos = 0;

    if (t - lastPosSent > 100 && Math.abs(pos - lastPosValue) > 0.5) {
      lastPosSent = t;
      lastPosValue = pos;
      emit("reko:pos", { fraction: maxPos ? pos / maxPos : 0 });
    }

    if (playing || velocity || glide !== null || followTarget !== null) {
      raf = requestAnimationFrame(frame);
    } else {
      raf = 0;
    }
  }

  function pauseMarkers(): HTMLElement[] {
    return content ? Array.from(content.querySelectorAll<HTMLElement>("[data-pause]")) : [];
  }

  function checkPauses() {
    const line = pos + topPad;
    for (const el of pauseMarkers()) {
      const i = Number(el.dataset.pause);
      const top = el.offsetTop;
      if (consumedPauses.has(i)) {
        if (top > line + 4) consumedPauses.delete(i); // scrolled back above it
        continue;
      }
      if (settings.stopAtPause && playing && settings.mode !== "voice" && top <= line) {
        consumedPauses.add(i);
        playing = false;
        velocity = 0;
        pos = top - topPad;
        return;
      }
    }
  }

  // ---- controls -------------------------------------------------------------

  let countdownTimer: ReturnType<typeof setInterval> | undefined;

  function stopCountdown() {
    clearInterval(countdownTimer);
    countdownTimer = undefined;
    countdown = 0;
  }

  // ---- rehearsal takes ---------------------------------------------------------

  let take: Take | null = null;
  let takeWasActive = false;
  let sinceSave = 0;

  function beginTake() {
    if (take && take.mode !== settings.mode) endTake();
    if (!take && script) take = new Take(settings.mode, parsed.words, settings.wpm, wordAt(pos));
  }

  // ---- camera recording (the recorder window drives this) -----------------------

  let recCount = $state(0);
  let recording = $state(false);
  let recElapsed = $state(0);
  let recTimer: ReturnType<typeof setInterval> | undefined;
  let recTake: Take | null = null;
  let recStartedPrompter = false;

  function onRecState(p: { state: "countdown" | "recording" | "idle"; n?: number; startedAt?: number }) {
    if (p.state === "countdown") {
      recCount = p.n ?? 0;
      return;
    }
    recCount = 0;
    if (p.state === "recording") {
      recording = true;
      const t0 = p.startedAt ?? Date.now();
      recElapsed = 0;
      clearInterval(recTimer);
      recTimer = setInterval(() => (recElapsed = Math.floor((Date.now() - t0) / 1000)), 250);
      recStartedPrompter = false;
      if (settings.recStartPrompter && !playing && !listening) {
        // A recording is its own take.
        endTake();
        play(true);
        recStartedPrompter = true;
      } else beginTake();
      recTake = take;
    } else {
      if (recording && recStartedPrompter) pause();
      recording = false;
      clearInterval(recTimer);
    }
  }

  function onRecSaved(path: string) {
    const t = recTake;
    recTake = null;
    if (!t || !script) return;
    t.recording = path;
    const s = t.summary();
    if (s) api.saveRehearsal(t.id, script.id, t.started, s).catch(() => {});
  }

  function saveTake() {
    const s = take?.summary();
    if (take && s && script) api.saveRehearsal(take.id, script.id, take.started, s).catch(() => {});
    sinceSave = 0;
  }

  function endTake() {
    saveTake();
    take = null;
    takeWasActive = false;
  }

  function takeTick() {
    if (!take) return;
    const active = settings.mode === "constant" ? playing && countdown === 0 : listening;
    take.tick(250, active, settings.mode === "constant" ? active : speaking);
    // Scrolling modes read whatever passes the reading line; voice mode is
    // told word by word in onFollow.
    // (Constant mode stops itself on reaching the end, so also look one tick back.)
    if ((active || takeWasActive) && settings.mode !== "voice" && glide === null) {
      // At the end of the scroll the rest of the text is on screen and gets read too.
      take.read(pos >= maxPos - 1 ? parsed.words.length - 1 : wordAt(pos));
    }
    sinceSave += active ? 250 : 0;
    if ((takeWasActive && !active) || sinceSave >= 20_000) saveTake();
    takeWasActive = active;
  }

  // ---- word tracking ---------------------------------------------------------

  function collectWords() {
    wordEls = content ? Array.from(content.querySelectorAll<HTMLElement>("[data-w]")) : [];
  }

  /** The word sitting on the reading line at scroll position `p`. */
  function wordAt(p: number): number {
    const line = p + topPad;
    let lo = 0;
    let hi = wordEls.length - 1;
    // Past the last word (the end of the script is on screen): the last word.
    let ans = wordEls.length - 1;
    while (lo <= hi) {
      const mid = (lo + hi) >> 1;
      const el = wordEls[mid];
      if (el.offsetTop + el.offsetHeight <= line) {
        lo = mid + 1;
      } else {
        ans = mid;
        hi = mid - 1;
      }
    }
    return wordEls.length ? Number(wordEls[ans].dataset.w) : 0;
  }

  function clearHighlight() {
    content?.querySelectorAll(".read, .cur").forEach((el) => el.classList.remove("read", "cur"));
    currentWord = -1;
  }

  function highlight(word: number) {
    if (!settings.highlightWord) return;
    const prev = currentWord;
    if (prev >= 0) wordEls[prev]?.classList.remove("cur");
    if (word > prev) for (let i = Math.max(0, prev); i <= word; i++) wordEls[i]?.classList.add("read");
    else for (let i = word + 1; i <= prev; i++) wordEls[i]?.classList.remove("read");
    wordEls[word]?.classList.add("cur");
  }

  function onFollow(word: number) {
    take?.read(word, 6);
    highlight(word);
    currentWord = word;
    // Bring the line with the next word to the reading line.
    const next = wordEls[Math.min(word + 1, wordEls.length - 1)];
    if (next) {
      followTarget = clamp(next.offsetTop - topPad, 0, maxPos);
      kick();
    }
  }

  /** Tell the follower where the reader is after a manual move. */
  let syncTimer: ReturnType<typeof setTimeout> | undefined;
  function syncVoice(p: number) {
    if (!listening) return;
    followTarget = null;
    clearTimeout(syncTimer);
    syncTimer = setTimeout(() => {
      const w = wordAt(p);
      clearHighlight();
      if (w > 0) highlight(w - 1);
      currentWord = w - 1;
      api.voiceSetWord(w);
    }, 120);
  }

  async function startListening() {
    if (starting) return;
    starting = true;
    playing = true;
    collectWords();
    try {
      await api.startVoice({
        mode: settings.mode === "sound" ? "sound" : "voice",
        model: settings.voiceModel,
        device: settings.micDevice || null,
        words: parsed.words,
        startWord: wordAt(pos),
        commands: settings.voiceCommands,
      });
      listening = true;
      kick();
    } catch (e) {
      playing = false;
      say(String(e));
    } finally {
      starting = false;
    }
  }

  function stopListening() {
    if (listening || starting) api.stopVoice();
    listening = false;
    speaking = false;
    level = 0;
    heard = "";
  }

  let noticeTimer: ReturnType<typeof setTimeout> | undefined;
  function say(msg: string) {
    notice = msg;
    clearTimeout(noticeTimer);
    noticeTimer = setTimeout(() => (notice = ""), 5000);
  }

  function cycleMode() {
    const order = ["constant", "voice", "sound"] as const;
    const next = order[(order.indexOf(settings.mode) + 1) % order.length];
    pause();
    update({ mode: next });
    say(next === "voice" ? "Follows your voice" : next === "sound" ? "Scrolls while you talk" : "Constant speed");
  }

  // Changing mode elsewhere stops whatever was running.
  let lastMode = settings.mode;
  $effect(() => {
    const m = settings.mode;
    if (m !== lastMode) {
      lastMode = m;
      if (playing) pause();
      endTake();
      clearHighlight();
    }
  });

  function play(skipCountdown = false) {
    if (settings.mode !== "constant") {
      if (pos >= maxPos - 1) {
        endTake();
        glide = null;
        pos = 0;
        clearHighlight();
      }
      beginTake();
      startListening();
      return;
    }
    if (pos >= maxPos - 1) {
      // Finished: start over from the top.
      endTake();
      glide = null;
      pos = 0;
      consumedPauses.clear();
    }
    beginTake();
    playing = true;
    if (!skipCountdown && settings.countdown > 0 && pos < 1) {
      countdown = settings.countdown;
      countdownTimer = setInterval(() => {
        countdown -= 1;
        if (countdown <= 0) {
          stopCountdown();
          kick();
        }
      }, 1000);
    }
    kick();
  }

  function pause() {
    playing = false;
    stopCountdown();
    stopListening();
    followTarget = null;
    kick();
  }

  function toggle() {
    playing ? pause() : play();
  }

  function jumpTo(p: number) {
    glide = clamp(p, 0, maxPos);
    take?.moved(wordAt(glide));
    if (p <= 0) consumedPauses.clear();
    syncVoice(glide);
    kick();
  }

  function jump(lines: number) {
    jumpTo((glide ?? pos) + lines * lineH);
  }

  function restart() {
    pause();
    endTake();
    clearHighlight();
    jumpTo(0);
  }

  const round1 = (n: number) => Math.round(n * 10) / 10;
  function faster() {
    update({ speed: round1(clamp(settings.speed + (settings.speed < 2 ? 0.25 : 0.5), 0.25, 30)) });
  }
  function slower() {
    update({ speed: round1(clamp(settings.speed - (settings.speed <= 2 ? 0.25 : 0.5), 0.25, 30)) });
  }
  function bigger() {
    update({ fontSize: clamp(settings.fontSize + 4, 16, 160) });
  }
  function smaller() {
    update({ fontSize: clamp(settings.fontSize - 4, 16, 160) });
  }

  async function toggleFullscreen() {
    fullscreen = !(await win.isFullscreen());
    await win.setFullscreen(fullscreen);
  }

  function runAction(a: string) {
    switch (a) {
      case "toggle": return toggle();
      case "pause": return pause();
      case "faster": return faster();
      case "slower": return slower();
      case "back": return jump(-settings.jumpLines);
      case "forward": return jump(settings.jumpLines);
      case "restart": return listening ? jumpTo(0) : restart();
      case "end": return jumpTo(maxPos);
      case "mode": return cycleMode();
      case "dock": return setDock(!docked);
    }
  }

  function onKey(e: KeyboardEvent) {
    if (e.ctrlKey || e.metaKey || e.altKey) return;
    const k = e.key;
    let handled = true;
    if (k === " " || k === "b" || k === "." || k === "Enter") toggle();
    else if (k === "ArrowUp") faster();
    else if (k === "ArrowDown") slower();
    else if (k === "PageUp" || k === "ArrowLeft") jump(-settings.jumpLines);
    else if (k === "PageDown" || k === "ArrowRight") jump(settings.jumpLines);
    else if (k === "Home") restart();
    else if (k === "End") jumpTo(maxPos);
    else if (k === "+" || k === "=") bigger();
    else if (k === "-" || k === "_") smaller();
    else if (k === "m") update({ mirrorX: !settings.mirrorX });
    else if (k === "f") toggleFullscreen();
    else if (k === "l") api.setLocked(true);
    else if (k === "Escape") fullscreen ? toggleFullscreen() : pause();
    else handled = false;
    if (handled) e.preventDefault();
  }

  function onWheel(e: WheelEvent) {
    e.preventDefault();
    const scale = e.deltaMode === 1 ? lineH : e.deltaMode === 2 ? vh : 1;
    const dy = e.deltaY * scale * (settings.mirrorY ? -1 : 1);
    glide = null;
    pos = clamp(pos + dy, 0, maxPos);
    take?.moved(wordAt(pos));
    checkPauses();
    syncVoice(pos);
    kick(); // lets the frame loop tell the phone remote
  }

  /** Click a word or line to bring it to the reading line. */
  function onContentClick(e: MouseEvent) {
    const el = (e.target as HTMLElement).closest<HTMLElement>("[data-w], .block");
    if (!el || !content) return;
    let top = 0;
    for (let n: HTMLElement | null = el; n && n !== content; n = n.offsetParent as HTMLElement | null) top += n.offsetTop;
    jumpTo(top - topPad);
  }

  // Hide the toolbar and cursor while reading.
  let idleTimer: ReturnType<typeof setTimeout> | undefined;
  function onPointerMove() {
    idle = false;
    clearTimeout(idleTimer);
    idleTimer = setTimeout(() => (idle = playing), 1800);
  }

  // Keep roughly the same place in the text when it reflows.
  let prevH = 0;
  $effect(() => {
    const h = contentH;
    if (prevH && h && h !== prevH && !playing) pos = clamp((pos * h) / prevH, 0, Math.max(0, h - vh));
    prevH = h;
  });

  // ---- phone remote and other windows ----------------------------------------

  function broadcastScript() {
    emit("reko:script-info", { title: script?.title ?? "", body: script?.body ?? "" });
  }

  // State for the phone remote; cheap, so just send on every change.
  $effect(() => {
    emit("reko:state", {
      open: true,
      playing,
      listening,
      mode: settings.mode,
      speed: settings.speed,
      fontSize: settings.fontSize,
      mirrorX: settings.mirrorX,
      remaining: remainingSec,
      title: script?.title ?? "",
    });
  });

  async function setDock(on: boolean) {
    const info = await api.dockTop(on);
    applyDock(info);
    if (settings.dockTop !== on) update({ dockTop: on });
  }

  function applyDock(info: { docked: boolean; notchHeight: number }) {
    docked = info.docked;
    notchH = info.docked ? info.notchHeight : 0;
    if (!info.docked && settings.dockTop) update({ dockTop: false });
  }

  // ---- loading --------------------------------------------------------------

  async function load(id: string | null, keepPlace = false) {
    if (!id) return;
    const s = await api.getScript(id);
    if (!s) return;
    const wasListening = listening;
    if (keepPlace && wasListening) pause();
    script = s;
    if (!keepPlace) {
      pause();
      endTake();
      pos = 0;
      glide = null;
      consumedPauses.clear();
    }
    clearHighlight();
    await tick();
    collectWords();
    broadcastScript();
    if (keepPlace && wasListening) say("Script changed: press play to keep following");
  }

  onMount(() => {
    const unlisten: Promise<() => void>[] = [];
    (async () => {
      await loadSettings();
      await load(await api.currentScript());
      locked = await api.isLocked();
      fullscreen = await win.isFullscreen();
      if (settings.dockTop) setDock(true);
    })();
    const takeTimer = setInterval(takeTick, 250);
    unlisten.push(Promise.resolve(() => clearInterval(takeTimer)));
    unlisten.push(listen<string>("reko:load", (e) => load(e.payload)));
    unlisten.push(
      listen<string>("reko:script-updated", (e) => {
        if (e.payload === script?.id) load(e.payload, true);
      }),
    );
    unlisten.push(listen<string>("reko:action", (e) => runAction(e.payload)));
    unlisten.push(listen<{ state: "countdown" | "recording" | "idle"; n?: number; startedAt?: number }>("reko:rec-state", (e) => onRecState(e.payload)));
    unlisten.push(listen<string>("reko:rec-saved", (e) => onRecSaved(e.payload)));
    unlisten.push(listen<boolean>("reko:locked", (e) => (locked = e.payload)));
    unlisten.push(listen<{ word: number }>("reko:follow", (e) => listening && onFollow(e.payload.word)));
    unlisten.push(
      listen<boolean>("reko:speaking", (e) => {
        speaking = e.payload;
        kick();
      }),
    );
    unlisten.push(listen<number>("reko:level", (e) => (level = e.payload)));
    unlisten.push(listen<string>("reko:heard", (e) => (heard = e.payload)));
    unlisten.push(
      listen<boolean>("reko:listening", (e) => {
        if (!e.payload && listening) {
          listening = false;
          playing = false;
        }
      }),
    );
    unlisten.push(listen<string>("reko:voice-error", (e) => say(e.payload)));
    unlisten.push(listen<{ docked: boolean; notchHeight: number }>("reko:docked", (e) => applyDock(e.payload)));
    unlisten.push(
      listen("reko:remote-hello", () => {
        broadcastScript();
        lastPosValue = -1;
        emit("reko:pos", { fraction: maxPos ? pos / maxPos : 0 });
      }),
    );
    unlisten.push(
      listen<Record<string, unknown>>("reko:remote-set", (e) => {
        const v = e.payload;
        const patch: Record<string, unknown> = {};
        if (typeof v.speed === "number") patch.speed = clamp(v.speed, 0.25, 30);
        if (typeof v.fontSize === "number") patch.fontSize = clamp(Math.round(v.fontSize), 16, 160);
        if (typeof v.mirrorX === "boolean") patch.mirrorX = v.mirrorX;
        if (typeof v.mirrorY === "boolean") patch.mirrorY = v.mirrorY;
        if (v.mode === "constant" || v.mode === "voice" || v.mode === "sound") patch.mode = v.mode;
        update(patch);
      }),
    );
    unlisten.push(listen<number>("reko:remote-seek", (e) => jumpTo(e.payload * maxPos)));
    return () => {
      cancelAnimationFrame(raf);
      saveTake();
      stopCountdown();
      stopListening();
      emit("reko:state", { open: false });
      unlisten.forEach((p) => p.then((f) => f()));
    };
  });

  type Dir = "North" | "South" | "East" | "West" | "NorthEast" | "NorthWest" | "SouthEast" | "SouthWest";
  const edges: Dir[] = ["North", "South", "East", "West", "NorthEast", "NorthWest", "SouthEast", "SouthWest"];
</script>

<svelte:window onkeydown={onKey} />

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div
  class="prompter"
  class:docked
  class:fullscreen
  class:idle={idle && !locked}
  style:background={bg}
  onpointerenter={() => (pointerInside = true)}
  onpointerleave={() => (pointerInside = false)}
  onpointermove={onPointerMove}
  bind:clientWidth={winW}
  bind:clientHeight={winH}
>
  <div
    class="viewport"
    bind:clientHeight={vh}
    style:bottom="{picH}px"
    style:transform={mirror}
    style:mask-image={mask}
    style:-webkit-mask-image={mask}
    onwheel={onWheel}
  >
    <!-- svelte-ignore a11y_click_events_have_key_events -->
    <div
      class="content"
      bind:this={content}
      bind:offsetHeight={contentH}
      onclick={onContentClick}
      style:transform="translate3d(0, {-pos}px, 0)"
      style:padding-top="{topPad + notchH}px"
      style:padding-bottom="{Math.max(0, vh - topPad)}px"
      style:padding-left="{settings.margin}%"
      style:padding-right="{settings.margin}%"
      style:font-family={FONTS[settings.font].stack}
      style:font-size="{settings.fontSize}px"
      style:font-weight={settings.weight}
      style:line-height={settings.lineHeight}
      style:text-align={settings.align}
      style:color={settings.textColor}
    >
      {#if !script}
        <p class="block empty">Pick a script in Reko to start.</p>
      {:else if parsed.blocks.length === 0}
        <p class="block empty">This script is empty.</p>
      {/if}
      {#each parsed.blocks as b, bi (bi)}
        {#if b.kind === "heading"}
          <div class="block heading" data-pic={b.picture ?? ""}>{b.text}</div>
        {:else if b.kind === "picture"}
          <div class="pic-anchor" data-pic={b.src}></div>
        {:else if b.kind === "divider"}
          <div class="block divider"></div>
        {:else if b.kind === "pause"}
          <div class="block pause" data-pause={bi}><span>Pause</span></div>
        {:else}
          <p class="block">{#each b.inlines as it, ii (ii)}{#if it.kind === "word"}<span data-w={it.index} class:bold={it.bold}>{it.text}</span>{:else if it.kind === "space"}{" "}{:else if it.kind === "break"}<br />{:else}<span class="note">[{it.text}]</span>{/if}{/each}</p>
        {/if}
      {/each}
    </div>

    {#if settings.readingLine}
      <div class="reading-line" style:top="{topPad + notchH}px" style:height="{lineH}px"></div>
    {/if}
  </div>

  {#if hasPictures}
    <div class="picture" style:height="{picH}px">
      {#if picSrc && picUrls[picSrc]?.startsWith("!")}
        <span class="pic-missing">Can't show the picture: {picUrls[picSrc].slice(1)}</span>
      {:else if picSrc && picUrls[picSrc]}
        <img src={picUrls[picSrc]} alt="" draggable="false" />
      {/if}
    </div>
  {/if}

  {#if countdown > 0}
    <div class="countdown">{countdown}</div>
  {:else if recCount > 0}
    <div class="countdown rec-count"><span>{recCount}</span><small>Recording starts</small></div>
  {/if}

  {#if recording}
    <div class="rec-badge" style:top="{8 + notchH}px" title="Recording">
      <span class="rec-dot"></span><span class="tnum">{Math.floor(recElapsed / 60)}:{String(recElapsed % 60).padStart(2, "0")}</span>
    </div>
  {/if}

  {#if !locked}
    <div class="toolbar" class:show={chrome} style:top="{6 + notchH}px" data-tauri-drag-region>
      <span class="grip" data-tauri-drag-region><Icon name="drag" size={14} /></span>
      <button class="tb play" onclick={toggle} title="Play / pause (Space)">
        <Icon name={playing ? "pause" : "play"} size={15} />
      </button>
      <button class="tb mode" class:on={settings.mode !== "constant"} onclick={cycleMode} title="Scroll mode: {settings.mode === 'voice' ? 'follows your voice' : settings.mode === 'sound' ? 'moves while you talk' : 'constant speed'}">
        <Icon name={settings.mode === "voice" ? "mic" : settings.mode === "sound" ? "speaker" : "speed"} size={15} />
      </button>
      {#if settings.mode === "voice"}
        <div class="meter" title={listening ? "Listening" : "Press play to start listening"}>
          <div class="bar" class:live={speaking} style:transform="scaleX({listening ? Math.max(0.04, level) : 0})"></div>
        </div>
      {:else}
        <div class="group-ctl" title="Speed (↑ ↓)">
          <button class="tb" onclick={slower}><Icon name="minus" size={13} /></button>
          <span class="val tnum">{settings.speed.toFixed(settings.speed % 1 ? 2 : 0).replace(/0$/, "")}</span>
          <button class="tb" onclick={faster}><Icon name="plus" size={13} /></button>
        </div>
      {/if}
      <div class="group-ctl" title="Text size (+ −)">
        <button class="tb" onclick={smaller}><Icon name="minus" size={13} /></button>
        <span class="val"><Icon name="text" size={13} /></span>
        <button class="tb" onclick={bigger}><Icon name="plus" size={13} /></button>
      </div>
      <button class="tb" class:on={settings.mirrorX} onclick={() => update({ mirrorX: !settings.mirrorX })} title="Mirror (M)">
        <Icon name="flip" size={15} />
      </button>
      <span class="spacer" data-tauri-drag-region></span>
      <button class="tb" onclick={restart} title="Back to start (Home)"><Icon name="restart" size={14} /></button>
      <button class="tb" onclick={() => api.snapToCamera()} title="Move under the camera"><Icon name="target" size={15} /></button>
      <button class="tb" class:on={docked} onclick={() => setDock(!docked)} title={docked ? "Undock from the top edge" : "Dock to the top edge, around the camera"}><Icon name="dock" size={15} /></button>
      <button class="tb" onclick={toggleFullscreen} title="Full screen (F)"><Icon name="fullscreen" size={14} /></button>
      <button class="tb" onclick={() => api.setLocked(true)} title="Lock: clicks go to the app behind (L)">
        <Icon name="unlock" size={14} />
      </button>
      <button class="tb" onclick={() => win.close()} title="Close"><Icon name="close" size={14} /></button>
    </div>
  {:else}
    <div class="lock-badge" title="Locked. Unlock from the tray or with your shortcut."><Icon name="lock" size={12} /></div>
  {/if}

  {#if listening || starting}
    <div class="listen-chip" class:speaking title={starting ? "Starting the microphone…" : "Listening"}>
      <Icon name="mic" size={11} />
    </div>
  {/if}
  {#if settings.showHeard && listening && heard}
    <div class="heard">{heard.split(/\s+/).slice(-10).join(" ")}</div>
  {/if}
  {#if notice}
    <div class="notice">{notice}</div>
  {/if}

  {#if settings.showProgress && script}
    <div class="footer" class:show={chrome || !playing} style:bottom="{7 + picH}px">
      <span class="tnum">{formatDuration(remaining)} left</span>
    </div>
    <div class="progress" style:bottom="{picH}px"><div style:width="{progress * 100}%"></div></div>
  {/if}

  {#if !locked && !fullscreen}
    {#each edges as d (d)}
      <!-- svelte-ignore a11y_no_static_element_interactions -->
      <div class="edge {d}" onpointerdown={(e) => { e.preventDefault(); win.startResizeDragging(d); }}></div>
    {/each}
  {/if}
</div>

<style>
  :global(html[data-window="prompter"]),
  :global(html[data-window="prompter"] body) {
    background: transparent;
  }

  .prompter {
    position: relative;
    height: 100vh;
    overflow: hidden;
    border-radius: 12px;
    box-shadow: inset 0 0 0 1px rgb(255 255 255 / 0.07);
  }
  .prompter.docked {
    border-radius: 0 0 18px 18px;
    box-shadow: none;
  }
  .prompter.fullscreen {
    border-radius: 0;
    box-shadow: none;
  }
  .prompter.idle {
    cursor: none;
  }

  .viewport {
    position: absolute;
    inset: 0;
    overflow: hidden;
  }
  .content {
    position: relative;
    will-change: transform;
    overflow-wrap: break-word;
    font-feature-settings: "cv11", "ss03";
    -webkit-font-smoothing: antialiased;
  }
  .content p {
    margin: 0 0 0.75em;
  }
  .bold {
    font-weight: 800;
  }
  .content :global(.read) {
    opacity: 0.55;
    transition: opacity 0.25s;
  }
  .content :global(.cur) {
    opacity: 1;
    text-decoration: underline;
    text-decoration-color: #f5a524;
    text-decoration-thickness: 0.08em;
    text-underline-offset: 0.18em;
  }
  .note {
    font-style: italic;
    font-weight: 400;
    opacity: 0.42;
    font-size: 0.78em;
  }
  .heading {
    margin: 0.4em 0 0.35em;
    font-size: 0.42em;
    font-weight: 600;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    opacity: 0.5;
  }
  .divider {
    height: 0;
    margin: 0.5em 0 0.9em;
    border-top: 2px solid currentColor;
    opacity: 0.18;
  }
  .pause {
    margin: 0.2em 0 0.85em;
    font-size: 0.36em;
    line-height: 1;
  }
  .pause span {
    display: inline-block;
    padding: 0.45em 0.9em;
    border-radius: 99px;
    font-weight: 600;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: #f5a524;
    box-shadow: inset 0 0 0 1.5px rgb(245 165 36 / 0.5);
  }
  .empty {
    font-size: 0.5em;
    opacity: 0.5;
    font-weight: 500;
  }

  .pic-anchor {
    height: 0;
  }
  .picture {
    position: absolute;
    left: 0;
    right: 0;
    bottom: 0;
    display: flex;
    align-items: center;
    justify-content: center;
    background: rgb(0 0 0 / 0.45);
    pointer-events: none;
  }
  .picture img {
    max-width: 100%;
    max-height: 100%;
    object-fit: contain;
  }
  .pic-missing {
    padding: 0 16px;
    font-size: 12px;
    color: rgb(255 255 255 / 0.5);
    text-align: center;
    overflow-wrap: anywhere;
  }
  .reading-line {
    position: absolute;
    left: 0;
    right: 0;
    pointer-events: none;
    background: rgb(255 255 255 / 0.035);
  }
  .reading-line::before {
    content: "";
    position: absolute;
    left: 6px;
    top: 50%;
    border: 7px solid transparent;
    border-left: 9px solid #f5a524;
    transform: translateY(-50%);
  }

  .countdown {
    position: absolute;
    inset: 0;
    display: grid;
    place-items: center;
    font-size: 96px;
    font-weight: 700;
    color: #fff;
    background: rgb(0 0 0 / 0.45);
    font-variant-numeric: tabular-nums;
    pointer-events: none;
  }

  .rec-count {
    align-content: center;
    gap: 6px;
  }
  .rec-count small {
    font-size: 13px;
    font-weight: 500;
    color: rgb(255 255 255 / 0.75);
  }
  .rec-badge {
    position: absolute;
    right: 10px;
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 3px 8px;
    border-radius: 999px;
    background: rgb(0 0 0 / 0.55);
    color: #fff;
    font-size: 12px;
    font-weight: 600;
    pointer-events: none;
    z-index: 3;
  }
  .rec-dot {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: #e5484d;
    animation: rec-blink 1.2s ease-in-out infinite;
  }
  @keyframes rec-blink {
    50% {
      opacity: 0.35;
    }
  }

  .toolbar {
    position: absolute;
    top: 6px;
    left: 50%;
    transform: translate(-50%, -4px);
    display: flex;
    align-items: center;
    gap: 2px;
    width: min(560px, calc(100% - 12px));
    height: 34px;
    padding: 0 4px;
    border-radius: 9px;
    background: rgb(22 22 22 / 0.92);
    box-shadow: 0 0 0 1px rgb(255 255 255 / 0.1), 0 6px 20px rgb(0 0 0 / 0.35);
    color: #d8d8d8;
    opacity: 0;
    pointer-events: none;
    transition: opacity 0.18s var(--ease), transform 0.18s var(--ease);
  }
  .toolbar.show {
    opacity: 1;
    transform: translate(-50%, 0);
    pointer-events: auto;
  }
  .grip {
    display: grid;
    place-items: center;
    width: 18px;
    color: #777;
  }
  .grip :global(svg) {
    pointer-events: none;
  }
  .spacer {
    flex: 1;
    align-self: stretch;
  }
  .tb {
    display: grid;
    place-items: center;
    width: 28px;
    height: 26px;
    border-radius: 6px;
    flex: none;
  }
  .tb:hover {
    background: rgb(255 255 255 / 0.08);
    color: #fff;
  }
  .tb.on {
    color: #f5a524;
  }
  .tb.play {
    width: 32px;
    background: #ededed;
    color: #111;
    margin-right: 4px;
  }
  .tb.play:hover {
    background: #fff;
    color: #000;
  }
  .group-ctl {
    display: flex;
    align-items: center;
    border-radius: 7px;
    box-shadow: inset 0 0 0 1px rgb(255 255 255 / 0.08);
    margin: 0 2px;
  }
  .group-ctl .tb {
    width: 24px;
  }
  .val {
    display: grid;
    place-items: center;
    min-width: 26px;
    font-size: 12px;
    font-weight: 600;
    color: #bbb;
  }

  .meter {
    width: 64px;
    height: 6px;
    margin: 0 6px;
    border-radius: 3px;
    background: rgb(255 255 255 / 0.1);
    overflow: hidden;
  }
  .meter .bar {
    height: 100%;
    background: #9a9a9a;
    transform-origin: left;
    transition: transform 0.08s linear;
  }
  .meter .bar.live {
    background: #f5a524;
  }
  .listen-chip {
    position: absolute;
    top: 8px;
    right: 28px;
    display: grid;
    place-items: center;
    width: 20px;
    height: 20px;
    border-radius: 50%;
    color: rgb(255 255 255 / 0.55);
    background: rgb(255 255 255 / 0.08);
    pointer-events: none;
    transition: background 0.15s, color 0.15s;
  }
  .listen-chip.speaking {
    color: #111;
    background: #f5a524;
  }
  .heard {
    position: absolute;
    left: 12px;
    bottom: 8px;
    max-width: 70%;
    font-size: 12px;
    color: rgb(255 255 255 / 0.5);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    pointer-events: none;
  }
  .notice {
    position: absolute;
    left: 50%;
    bottom: 14px;
    transform: translateX(-50%);
    max-width: calc(100% - 24px);
    padding: 6px 12px;
    border-radius: 8px;
    background: rgb(22 22 22 / 0.95);
    box-shadow: 0 0 0 1px rgb(255 255 255 / 0.12);
    color: #e8e8e8;
    font-size: 12.5px;
    font-weight: 500;
    pointer-events: none;
    animation: enter 0.16s var(--ease);
  }
  .footer {
    position: absolute;
    right: 10px;
    bottom: 7px;
    font-size: 11px;
    font-weight: 500;
    color: rgb(255 255 255 / 0.55);
    opacity: 0;
    transition: opacity 0.2s var(--ease);
    pointer-events: none;
  }
  .footer.show {
    opacity: 1;
  }
  .progress {
    position: absolute;
    left: 0;
    right: 0;
    bottom: 0;
    height: 2px;
    background: rgb(255 255 255 / 0.06);
    pointer-events: none;
  }
  .progress div {
    height: 100%;
    background: rgb(255 255 255 / 0.4);
  }

  .lock-badge {
    position: absolute;
    top: 8px;
    right: 10px;
    color: rgb(255 255 255 / 0.3);
    pointer-events: none;
  }

  .edge {
    position: absolute;
    z-index: 5;
  }
  .North { top: 0; left: 10px; right: 10px; height: 5px; cursor: n-resize; }
  .South { bottom: 0; left: 10px; right: 10px; height: 5px; cursor: s-resize; }
  .East { right: 0; top: 10px; bottom: 10px; width: 5px; cursor: e-resize; }
  .West { left: 0; top: 10px; bottom: 10px; width: 5px; cursor: w-resize; }
  .NorthEast { top: 0; right: 0; width: 10px; height: 10px; cursor: ne-resize; }
  .NorthWest { top: 0; left: 0; width: 10px; height: 10px; cursor: nw-resize; }
  .SouthEast { bottom: 0; right: 0; width: 10px; height: 10px; cursor: se-resize; }
  .SouthWest { bottom: 0; left: 0; width: 10px; height: 10px; cursor: sw-resize; }
</style>
