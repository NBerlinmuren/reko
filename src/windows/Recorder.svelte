<script lang="ts">
  // Record yourself on camera while the prompter runs under the lens.
  //
  // The camera preview lives here; the countdown and the recording light show
  // on the prompter, because that's where your eyes are. Encoded chunks go
  // straight to a file in the background, so long takes don't fill memory.

  import { onMount, onDestroy } from "svelte";
  import { emit, listen, type UnlistenFn } from "@tauri-apps/api/event";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import { api } from "../lib/api";
  import { settings, update, loadSettings } from "../lib/settings.svelte";
  import Icon from "../lib/Icon.svelte";

  type Phase = "starting" | "ready" | "countdown" | "recording" | "saving" | "done" | "error";

  const win = getCurrentWindow();
  let phase: Phase = $state("starting");
  let error = $state("");
  let warning = $state("");
  let videoEl: HTMLVideoElement | undefined = $state();
  let stream: MediaStream | null = null;
  let cameras: MediaDeviceInfo[] = $state([]);
  let mics: MediaDeviceInfo[] = $state([]);
  let level = $state(0);
  let count = $state(0);
  let elapsed = $state(0);
  let written = $state(0);
  let resolution = $state("");
  let title = $state("Recording");
  let scriptId: string | null = null;
  let showOptions = $state(false);
  let last: { path: string; bytes: number; seconds: number } | null = $state(null);

  let recorder: MediaRecorder | null = null;
  let recId = "";
  let queue: Promise<void> = Promise.resolve();
  let writeFailed = "";
  let startedAt = 0;
  let stoppedAt = 0;
  let tick: ReturnType<typeof setInterval> | undefined;
  let countTimer: ReturnType<typeof setInterval> | undefined;
  let closeAfterSave = false;

  // ---- camera and microphone ---------------------------------------------------

  async function listDevices() {
    try {
      const all = await navigator.mediaDevices.enumerateDevices();
      cameras = all.filter((d) => d.kind === "videoinput");
      mics = all.filter((d) => d.kind === "audioinput" && !d.label.startsWith("Reko microphone"));
    } catch {
      /* listing is best-effort */
    }
  }

  function constraints(withDevices: boolean): MediaStreamConstraints {
    const h = settings.recQuality === "720" ? 720 : 1080;
    return {
      video: {
        ...(withDevices && settings.recCamera ? { deviceId: { exact: settings.recCamera } } : {}),
        width: { ideal: Math.round((h * 16) / 9) },
        height: { ideal: h },
        frameRate: { ideal: 30 },
      },
      audio: {
        ...(withDevices && settings.recMic
          ? { deviceId: { exact: settings.recMic } }
          : withDevices && cleanMicId
            ? { deviceId: { exact: cleanMicId } }
            : {}),
        echoCancellation: false,
        autoGainControl: false,
        sampleRate: { ideal: 48000 },
        noiseSuppression: settings.recNoise,
      },
    };
  }

  async function startStream() {
    if (phase === "recording" || phase === "countdown") return;
    stopStream();
    phase = "starting";
    error = "";
    warning = "";
    if (!navigator.mediaDevices?.getUserMedia) {
      fail("Camera capture isn't available in this system's web view.");
      return;
    }
    // Some systems never answer (e.g. missing GStreamer plugins on Linux).
    const ask = (c: MediaStreamConstraints) =>
      Promise.race([
        navigator.mediaDevices.getUserMedia(c),
        new Promise<never>((_, reject) =>
          setTimeout(() => reject(Object.assign(new Error("The camera didn't respond."), { name: "TimeoutError" })), 15000),
        ),
      ]);
    try {
      try {
        stream = await ask(constraints(true));
      } catch (e) {
        // A saved device may be unplugged: fall back to the defaults.
        if ((e as Error).name === "OverconstrainedError" || (e as Error).name === "NotFoundError") {
          stream = await ask(constraints(false));
        } else throw e;
      }
    } catch (e) {
      // No microphone (or it's busy)? Record video only rather than nothing.
      try {
        const v = constraints(false);
        stream = await ask({ video: v.video });
        warning = "No microphone available: this recording will have no sound.";
      } catch {
        fail(describe(e as Error));
        return;
      }
    }
    if (webkitGtk && (await useCleanMic())) {
      const using = stream?.getAudioTracks()[0]?.getSettings().deviceId;
      if (using !== cleanMicId) {
        // Reopen camera and the hum-free mic in one request: WebKitGTK only
        // records video properly from a stream it captured in one go.
        stopStream();
        try {
          stream = await ask(constraints(true));
        } catch {
          cleanMicId = "";
          stream = await ask(constraints(true)).catch(() => null);
          if (!stream) {
            fail("Couldn't open the camera again.");
            return;
          }
        }
      }
    }
    if (videoEl) {
      videoEl.srcObject = stream;
      videoEl.play().catch(() => {});
    }
    const vt = stream.getVideoTracks()[0];
    const s = vt?.getSettings();
    resolution = s?.width && s?.height ? `${s.width}×${s.height}` : "";
    meter();
    await listDevices();
    phase = last ? "done" : "ready";
  }

  // Linux: PipeWire offers a hum-free copy of the mic (see cleanmic.rs), and
  // the recorder opens that one. Skipped when the user picked a specific mic
  // or turned the filter off. Device labels are only listed once the page has
  // camera/mic access, so this runs after the first open.
  let cleanMicId = "";
  async function useCleanMic(): Promise<boolean> {
    if (!settings.recClean || settings.recMic || !stream?.getAudioTracks().length) {
      cleanMicId = "";
      api.cleanMicStop().catch(() => {});
      return false;
    }
    const label = await api.cleanMicStart().catch(() => null);
    if (!label) return false;
    const all = await navigator.mediaDevices.enumerateDevices().catch(() => [] as MediaDeviceInfo[]);
    cleanMicId = all.find((d) => d.kind === "audioinput" && d.label.includes(label))?.deviceId ?? "";
    return !!cleanMicId;
  }

  function describe(e: Error): string {
    switch (e.name) {
      case "NotAllowedError":
        return "Reko isn't allowed to use the camera. Allow it in your system's privacy settings, then try again.";
      case "NotFoundError":
        return "No camera found. Plug one in and try again.";
      case "TimeoutError":
        return "The camera didn't respond. On Linux, make sure GStreamer's \"good\" plugins are installed (gstreamer1.0-plugins-good), then try again.";
      case "NotReadableError":
        return "The camera is busy. Close other apps that use it (video calls, OBS), then try again.";
      default:
        return `Couldn't start the camera: ${e.message || e.name}`;
    }
  }

  function fail(msg: string) {
    error = msg;
    phase = "error";
  }

  function stopStream() {
    stopMeter();
    stream?.getTracks().forEach((t) => t.stop());
    stream = null;
  }

  // Microphone level for the meter.
  let audioCtx: AudioContext | null = null;
  // The mic, passed through Web Audio at a known rate (see recordedStream).
  let routedAudio: MediaStreamTrack | null = null;
  let meterRaf = 0;
  function meter() {
    stopMeter();
    if (!stream?.getAudioTracks().length) return;
    try {
      try {
        audioCtx = new AudioContext({ sampleRate: 48000 });
      } catch {
        audioCtx = new AudioContext();
      }
      const src = audioCtx.createMediaStreamSource(stream);
      const dest = audioCtx.createMediaStreamDestination();
      // (On Linux the mic is already filtered by PipeWire.)
      const out = settings.recClean && !webkitGtk ? cleanup(audioCtx, src) : src;
      out.connect(dest);
      routedAudio = dest.stream.getAudioTracks()[0] ?? null;
      const an = audioCtx.createAnalyser();
      an.fftSize = 1024;
      out.connect(an);
      const buf = new Float32Array(an.fftSize);
      const loop = () => {
        an.getFloatTimeDomainData(buf);
        let sum = 0;
        for (const v of buf) sum += v * v;
        const db = 20 * Math.log10(Math.sqrt(sum / buf.length) + 1e-9);
        const target = Math.min(1, Math.max(0, (db + 60) / 50));
        level = target > level ? target : level * 0.9 + target * 0.1;
        meterRaf = requestAnimationFrame(loop);
      };
      loop();
    } catch {
      /* no meter, recording still works */
    }
  }
  // Mains hum (50 Hz in most of the world, 60 Hz in the Americas) and its
  // harmonics leak into laptop mics, especially on the charger, along with
  // desk and fan rumble. A steep low cut under the voice range plus narrow
  // notches at the hum frequencies removes them without touching speech.
  function cleanup(ctx: AudioContext, input: AudioNode): AudioNode {
    let node = input;
    const add = (type: BiquadFilterType, frequency: number, Q: number) => {
      const f = ctx.createBiquadFilter();
      f.type = type;
      f.frequency.value = frequency;
      f.Q.value = Q;
      node.connect(f);
      node = f;
    };
    add("highpass", 75, 0.54); // two stages: a 24 dB/octave Butterworth-style cut
    add("highpass", 75, 1.31);
    for (const hz of [50, 60, 100, 120, 150, 180]) add("notch", hz, hz < 70 ? 8 : 25);
    return node;
  }

  function stopMeter() {
    cancelAnimationFrame(meterRaf);
    audioCtx?.close().catch(() => {});
    audioCtx = null;
    routedAudio = null;
    level = 0;
  }

  // ---- recording ---------------------------------------------------------------

  const FORMATS: [string, string][] = [
    ["video/mp4;codecs=avc1.640028,mp4a.40.2", "mp4"],
    ["video/mp4;codecs=avc1.42E028,mp4a.40.2", "mp4"],
    ["video/mp4;codecs=avc1,mp4a", "mp4"],
    ["video/mp4", "mp4"],
    ["video/webm;codecs=vp9,opus", "webm"],
    ["video/webm;codecs=vp8,opus", "webm"],
    ["video/webm", "webm"],
  ];
  const webkitGtk = /Linux/.test(navigator.userAgent) && !/Chrome|Edg\//.test(navigator.userAgent);
  function pickFormat(): [string, string] | null {
    if (typeof MediaRecorder === "undefined") return null;
    // On Linux the order is by how light the encoder is, because WebKitGTK
    // encodes on the processor while you record. VP9 can't keep up at 1080p:
    // on an 8-core desktop it delivered about 10 different frames a second and
    // the picture ended seconds before the sound. So: H.264 first, as
    // Constrained Baseline (avc1.42E028), which every GStreamer encoder makes
    // (OpenH264, what many distros have instead of x264, can't make High
    // profile and would record nothing); then VP8; VP9 only as a last resort.
    // WebKitGTK damages the last second of an MP4's sound: TAIL_MS covers that.
    const order = webkitGtk
      ? [
          ...FORMATS.filter(([m]) => m.includes("42E028")),
          ...FORMATS.filter(([m]) => m.includes("vp8")),
          ...FORMATS.filter(([m, e]) => e === "webm" && !m.includes("vp8") && !m.includes("vp9")),
          ...FORMATS.filter(([m, e]) => e !== "webm" && !m.includes("42E028")),
          ...FORMATS.filter(([m]) => m.includes("vp9")),
        ]
      : FORMATS;
    return order.find(([m]) => MediaRecorder.isTypeSupported(m)) ?? null;
  }

  function stamp(d = new Date()) {
    const p = (n: number) => String(n).padStart(2, "0");
    return `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())} ${p(d.getHours())}-${p(d.getMinutes())}`;
  }

  async function loadScript() {
    scriptId = await api.currentScript().catch(() => null);
    const s = scriptId ? await api.getScript(scriptId).catch(() => null) : null;
    title = s?.title?.trim() || "Recording";
  }

  async function begin() {
    if (phase !== "ready" && phase !== "done") return;
    if (!stream) return;
    if (!pickFormat()) {
      fail("This system's web view can't record video (MediaRecorder isn't available).");
      return;
    }
    last = null;
    showOptions = false;
    await loadScript();
    if (settings.recStartPrompter && scriptId && !(await api.prompterOpen())) {
      await api.openPrompter(scriptId);
    }
    const n = settings.countdown > 0 ? settings.countdown : 0;
    if (n === 0) return startRecording();
    phase = "countdown";
    count = n;
    emit("reko:rec-state", { state: "countdown", n: count });
    countTimer = setInterval(() => {
      count -= 1;
      if (count <= 0) {
        clearInterval(countTimer);
        startRecording();
      } else emit("reko:rec-state", { state: "countdown", n: count });
    }, 1000);
  }

  function cancelCountdown() {
    clearInterval(countTimer);
    count = 0;
    phase = "ready";
    emit("reko:rec-state", { state: "idle" });
  }

  // WebKitGTK reads the audio format for the file from the mic track. With
  // PulseAudio/PipeWire mics it often reports a sample rate of 0, the encoder
  // can't be set up, and the whole take comes out empty. Web Audio's copy of
  // the mic always has a real rate, so record that instead when needed.
  function recordedStream(s: MediaStream): MediaStream {
    // WebKitGTK loses the video when a recording mixes camera video with a
    // Web Audio track, so on Linux record the captured stream as it is (the hum
    // filter runs in PipeWire there).
    if (webkitGtk) return s;
    const mic = s.getAudioTracks()[0];
    if (!mic || !routedAudio || routedAudio.readyState !== "live") return s;
    // The Web Audio copy carries the hum filter, and always has a real sample
    // rate (some mics report none, and the recorder then can't set up audio).
    if (mic.getSettings().sampleRate && !settings.recClean) return s;
    return new MediaStream([...s.getVideoTracks(), routedAudio]);
  }

  async function startRecording() {
    const fmt = pickFormat();
    if (!stream || !fmt) return;
    const [mime, ext] = fmt;
    try {
      const started = await api.recBegin(`${title} ${stamp()}`, ext);
      recId = started.id;
    } catch (e) {
      fail(`Couldn't create the recording file: ${e}`);
      emit("reko:rec-state", { state: "idle" });
      return;
    }
    writeFailed = "";
    written = 0;
    queue = Promise.resolve();
    const h = settings.recQuality === "720" ? 720 : 1080;
    try {
      recorder = new MediaRecorder(recordedStream(stream), {
        mimeType: mime,
        videoBitsPerSecond: h === 720 ? 5_000_000 : 8_000_000,
        audioBitsPerSecond: 160_000,
      });
    } catch {
      recorder = new MediaRecorder(recordedStream(stream));
    }
    const id = recId;
    recorder.ondataavailable = (e) => {
      if (!e.data.size) return;
      queue = queue.then(async () => {
        if (writeFailed) return;
        try {
          await api.recChunk(id, new Uint8Array(await e.data.arrayBuffer()));
          written += e.data.size;
        } catch (err) {
          writeFailed = String(err);
          stopRecording();
        }
      });
    };
    recorder.onstop = () => finish(id);
    recorder.onerror = () => {
      writeFailed = "The recorder stopped unexpectedly.";
      stopRecording();
    };
    recorder.start(1000);
    startedAt = Date.now();
    elapsed = 0;
    phase = "recording";
    emit("reko:rec-state", { state: "recording", startedAt });
    tick = setInterval(() => (elapsed = Math.floor((Date.now() - startedAt) / 1000)), 250);
    // The encoder hands over a chunk every second. If nothing has come after a
    // few, it isn't working; say so now rather than after a whole take.
    const watched = recorder;
    setTimeout(() => {
      if (recorder === watched && phase === "recording" && written === 0 && !writeFailed) {
        writeFailed = "The video encoder isn't producing anything, so nothing is being recorded. See Troubleshooting in Reko's README.";
        stopRecording();
      }
    }, 5000);
  }

  // WebKitGTK writes the audio of the final MP4 fragment (about a second)
  // wrongly, so on Linux keep recording a little past Stop: the damaged tail
  // then holds only that padding, never your last words.
  const TAIL_MS = webkitGtk ? 2000 : 0;
  let stopTimer: ReturnType<typeof setTimeout> | undefined;

  function stopRecording() {
    if (!recorder || recorder.state === "inactive" || stopTimer) return;
    phase = "saving";
    stoppedAt = Date.now();
    emit("reko:rec-state", { state: "idle" });
    const r = recorder;
    stopTimer = setTimeout(() => {
      stopTimer = undefined;
      if (r.state !== "inactive") r.stop();
    }, writeFailed ? 0 : TAIL_MS);
  }

  async function finish(id: string) {
    clearInterval(tick);
    const seconds = Math.round(((stoppedAt || Date.now()) - startedAt) / 1000);
    stoppedAt = 0;
    emit("reko:rec-state", { state: "idle" });
    await queue;
    recorder = null;
    try {
      if (written === 0) {
        await api.recDiscard(id);
        fail(writeFailed || "Nothing was recorded.");
      } else {
        const done = await api.recEnd(id);
        last = { path: done.path, bytes: done.bytes, seconds };
        phase = "done";
        if (writeFailed) warning = `The recording stopped early: ${writeFailed}`;
      }
    } catch (e) {
      fail(`Couldn't finish the recording: ${e}`);
    }
    if (closeAfterSave) win.close();
  }

  function toggleRecord() {
    if (phase === "recording") stopRecording();
    else if (phase === "countdown") cancelCountdown();
    else begin();
  }

  async function discardLast() {
    if (!last) return;
    try {
      await api.deleteRecording(last.path);
      last = null;
      phase = "ready";
    } catch (e) {
      warning = String(e);
    }
  }

  function close() {
    if (phase === "recording") {
      closeAfterSave = true;
      stopRecording();
    } else {
      if (phase === "countdown") cancelCountdown();
      win.close();
    }
  }

  // ---- formatting --------------------------------------------------------------

  const clock = (s: number) => `${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}`;
  function size(b: number) {
    if (b < 1e6) return `${Math.max(1, Math.round(b / 1e3))} KB`;
    if (b < 1e9) return `${(b / 1e6).toFixed(b < 1e7 ? 1 : 0)} MB`;
    return `${(b / 1e9).toFixed(2)} GB`;
  }
  const fileName = (p: string) => p.split(/[\\/]/).pop() ?? p;

  function setDevice(key: "recCamera" | "recMic", id: string) {
    update({ [key]: id });
    startStream();
  }
  function setQuality(q: "720" | "1080") {
    if (settings.recQuality === q) return;
    update({ recQuality: q });
    startStream();
  }
  function toggleClean() {
    update({ recClean: !settings.recClean });
    startStream();
  }
  function toggleNoise() {
    update({ recNoise: !settings.recNoise });
    startStream();
  }

  function onKey(e: KeyboardEvent) {
    const t = e.target as HTMLElement;
    if (t.tagName === "SELECT" || t.tagName === "INPUT") return;
    if (e.key === "r" || e.key === "R" || (e.key === " " && t.tagName !== "BUTTON")) {
      e.preventDefault();
      toggleRecord();
    } else if (e.key === "Escape") {
      if (phase === "countdown") cancelCountdown();
      else showOptions = false;
    }
  }

  const unlisten: Promise<UnlistenFn>[] = [];
  onMount(async () => {
    await loadSettings();
    await loadScript();
    unlisten.push(listen("reko:rec-toggle", () => toggleRecord()));
    unlisten.push(listen("reko:rec-close", () => close()));
    navigator.mediaDevices?.addEventListener?.("devicechange", listDevices);
    await startStream();
  });

  onDestroy(() => {
    clearInterval(tick);
    clearInterval(countTimer);
    stopStream();
    unlisten.forEach((u) => u.then((f) => f()));
    navigator.mediaDevices?.removeEventListener?.("devicechange", listDevices);
  });
</script>

<svelte:window onkeydown={onKey} />

<div class="rec">
  <header class="titlebar" data-tauri-drag-region>
    <div class="title" data-tauri-drag-region>
      <Icon name="camera" size={15} />
      <span data-tauri-drag-region>Record</span>
      <span class="script" data-tauri-drag-region>{title}</span>
    </div>
    <button class="btn ghost icon" title="Minimize" onclick={() => win.minimize()}><Icon name="minimize" size={14} /></button>
    <button class="btn ghost icon close" title="Close" onclick={close}><Icon name="close" size={14} /></button>
  </header>

  <div class="stage">
    <!-- svelte-ignore a11y_media_has_caption -->
    <video bind:this={videoEl} class:mirror={settings.recMirror} muted playsinline autoplay></video>

    {#if settings.recGrid && phase !== "error"}
      <div class="grid" aria-hidden="true"><i></i><i></i><i></i><i></i></div>
    {/if}

    {#if phase === "starting"}
      <div class="center"><span class="spinner"></span><span>Starting camera…</span></div>
    {:else if phase === "error"}
      <div class="center message">
        <Icon name="alert" size={20} />
        <p>{error}</p>
        <button class="btn" onclick={startStream}>Try again</button>
      </div>
    {:else if phase === "countdown"}
      <div class="count">{count}</div>
    {/if}

    {#if phase === "recording" || phase === "saving"}
      <div class="live">
        <span class="dot"></span>
        <span class="tnum">{clock(elapsed)}</span>
        <span class="muted tnum">{size(written)}</span>
      </div>
    {/if}

    {#if phase === "done" && last}
      <div class="saved">
        <div class="saved-head">
          <span class="ok"><Icon name="check" size={14} /></span>
          <div>
            <strong>Saved</strong>
            <div class="muted tnum">{clock(last.seconds)} · {size(last.bytes)}</div>
          </div>
        </div>
        <div class="fname" title={last.path}>{fileName(last.path)}</div>
        <div class="saved-actions">
          <button class="btn primary" onclick={() => last && api.openPath(last.path)}>Open</button>
          <button class="btn" onclick={() => last && api.revealPath(last.path)}><Icon name="folder" size={14} /> Show in folder</button>
          <button class="btn ghost" onclick={discardLast}><Icon name="trash" size={14} /> Delete</button>
        </div>
      </div>
    {/if}

    {#if warning}
      <div class="warning"><Icon name="alert" size={14} /> {warning}</div>
    {/if}
  </div>

  <footer class="bar">
    <div class="devices">
      <div class="select" title="Camera">
        <Icon name="camera" size={14} />
        <select value={settings.recCamera} disabled={phase === "recording" || phase === "countdown"} onchange={(e) => setDevice("recCamera", e.currentTarget.value)}>
          <option value="">Default camera</option>
          {#each cameras as c, i (c.deviceId || i)}
            {#if c.deviceId}<option value={c.deviceId}>{c.label || `Camera ${i + 1}`}</option>{/if}
          {/each}
        </select>
      </div>
      <div class="select mic" title="Microphone">
        <Icon name="mic" size={14} />
        <select value={settings.recMic} disabled={phase === "recording" || phase === "countdown"} onchange={(e) => setDevice("recMic", e.currentTarget.value)}>
          <option value="">Default microphone</option>
          {#each mics as m, i (m.deviceId || i)}
            {#if m.deviceId && m.deviceId !== "default"}<option value={m.deviceId}>{m.label || `Microphone ${i + 1}`}</option>{/if}
          {/each}
        </select>
        <span class="level" aria-hidden="true"><i style="transform: scaleX({level})"></i></span>
      </div>
    </div>

    <button
      class="recbtn"
      class:on={phase === "recording"}
      class:counting={phase === "countdown"}
      disabled={phase === "starting" || phase === "error" || phase === "saving"}
      title={phase === "recording" ? "Stop (R)" : phase === "countdown" ? "Cancel (Esc)" : "Record (R)"}
      onclick={toggleRecord}
    >
      <span class="inner"></span>
    </button>

    <div class="right">
      <div class="segmented" title="Video quality">
        <button class:active={settings.recQuality === "720"} disabled={phase === "recording"} onclick={() => setQuality("720")}>720p</button>
        <button class:active={settings.recQuality === "1080"} disabled={phase === "recording"} onclick={() => setQuality("1080")}>1080p</button>
      </div>
      <button class="btn ghost icon" class:active={showOptions} title="Options" onclick={() => (showOptions = !showOptions)}><Icon name="settings" size={15} /></button>
      <button class="btn ghost icon" title="Open the recordings folder" onclick={async () => api.revealPath(await api.recFolder())}><Icon name="folder" size={15} /></button>
    </div>

    {#if showOptions}
      <div class="options" role="dialog" aria-label="Recording options">
        <button class="orow" onclick={() => update({ recStartPrompter: !settings.recStartPrompter })}>
          <span><strong>Start the prompter with the recording</strong><small>Scrolls when recording starts, stops when it ends</small></span>
          <span class="switch" class:on={settings.recStartPrompter}></span>
        </button>
        <button class="orow" onclick={() => update({ recMirror: !settings.recMirror })}>
          <span><strong>Mirror the preview</strong><small>Like a mirror. The recording is never flipped</small></span>
          <span class="switch" class:on={settings.recMirror}></span>
        </button>
        <button class="orow" onclick={() => update({ recGrid: !settings.recGrid })}>
          <span><strong>Framing grid</strong><small>Rule-of-thirds lines on the preview</small></span>
          <span class="switch" class:on={settings.recGrid}></span>
        </button>
        <button class="orow" disabled={phase === "recording"} onclick={toggleClean}>
          <span><strong>Remove hum and rumble</strong><small>Electrical hum and low noise, often from a charger</small></span>
          <span class="switch" class:on={settings.recClean}></span>
        </button>
        <button class="orow" disabled={phase === "recording"} onclick={toggleNoise}>
          <span><strong>Reduce background noise</strong><small>Can make voices sound processed</small></span>
          <span class="switch" class:on={settings.recNoise}></span>
        </button>
        {#if resolution}<div class="omuted">Camera gives {resolution}</div>{/if}
      </div>
    {/if}
  </footer>
</div>

<style>
  .rec {
    height: 100vh;
    display: flex;
    flex-direction: column;
    background: var(--bg);
    color: var(--ink);
  }
  .titlebar {
    display: flex;
    align-items: center;
    gap: 2px;
    height: 40px;
    padding: 0 6px 0 14px;
    flex: none;
    border-bottom: 1px solid var(--line);
    background: var(--sidebar);
  }
  .title {
    flex: 1;
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
    font-weight: 600;
    align-self: stretch;
  }
  .title :global(svg) {
    color: var(--ink-2);
  }
  .script {
    font-weight: 400;
    color: var(--ink-3);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .close:hover {
    background: var(--rec) !important;
    color: #fff !important;
  }

  .stage {
    position: relative;
    flex: 1;
    min-height: 0;
    background: #000;
    overflow: hidden;
  }
  video {
    width: 100%;
    height: 100%;
    object-fit: contain;
    display: block;
  }
  video.mirror {
    transform: scaleX(-1);
  }
  .grid {
    position: absolute;
    inset: 0;
    pointer-events: none;
  }
  .grid i {
    position: absolute;
    background: rgb(255 255 255 / 0.22);
  }
  .grid i:nth-child(1),
  .grid i:nth-child(2) {
    top: 0;
    bottom: 0;
    width: 1px;
  }
  .grid i:nth-child(1) { left: 33.33%; }
  .grid i:nth-child(2) { left: 66.66%; }
  .grid i:nth-child(3),
  .grid i:nth-child(4) {
    left: 0;
    right: 0;
    height: 1px;
  }
  .grid i:nth-child(3) { top: 33.33%; }
  .grid i:nth-child(4) { top: 66.66%; }

  .center {
    position: absolute;
    inset: 0;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 12px;
    color: #cfcfcf;
  }
  .message {
    padding: 32px;
    text-align: center;
  }
  .message p {
    margin: 0;
    max-width: 420px;
    line-height: 1.5;
  }
  .count {
    position: absolute;
    inset: 0;
    display: grid;
    place-items: center;
    font-size: 120px;
    font-weight: 600;
    color: #fff;
    text-shadow: 0 2px 24px rgb(0 0 0 / 0.5);
    font-variant-numeric: tabular-nums;
  }
  .live {
    position: absolute;
    top: 12px;
    left: 12px;
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 5px 10px;
    border-radius: 999px;
    background: rgb(0 0 0 / 0.6);
    color: #fff;
    font-weight: 600;
    font-size: 12px;
  }
  .live .muted {
    color: rgb(255 255 255 / 0.6);
    font-weight: 400;
  }
  .dot {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--rec);
    animation: blink 1.2s ease-in-out infinite;
  }
  @keyframes blink {
    50% { opacity: 0.35; }
  }

  .saved {
    position: absolute;
    left: 50%;
    bottom: 18px;
    transform: translateX(-50%);
    width: min(440px, calc(100% - 32px));
    padding: 16px;
    border-radius: var(--r-l);
    background: var(--panel);
    box-shadow: var(--dialog-shadow);
  }
  .saved-head {
    display: flex;
    align-items: center;
    gap: 10px;
  }
  .ok {
    display: grid;
    place-items: center;
    width: 26px;
    height: 26px;
    border-radius: 50%;
    background: color-mix(in srgb, var(--ok) 18%, transparent);
    color: var(--ok);
  }
  .fname {
    margin: 10px 0 14px;
    color: var(--ink-2);
    font-size: 12px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .saved-actions {
    display: flex;
    gap: 6px;
  }
  .warning {
    position: absolute;
    top: 12px;
    right: 12px;
    max-width: 60%;
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 6px 10px;
    border-radius: var(--r);
    background: rgb(0 0 0 / 0.7);
    color: var(--warn);
    font-size: 12px;
  }

  .bar {
    position: relative;
    flex: none;
    display: grid;
    grid-template-columns: 1fr auto 1fr;
    align-items: center;
    gap: 12px;
    padding: 12px 14px;
    border-top: 1px solid var(--line);
    background: var(--sidebar);
  }
  .devices {
    display: flex;
    flex-direction: column;
    gap: 6px;
    min-width: 0;
  }
  .devices .select {
    display: flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
  }
  .devices .select :global(svg:first-child) {
    position: static;
    flex: none;
    color: var(--ink-3);
    pointer-events: none;
  }
  .devices select {
    flex: 1;
    min-width: 0;
    max-width: 230px;
  }
  .level {
    flex: none;
    width: 46px;
    height: 4px;
    border-radius: 2px;
    background: var(--active);
    overflow: hidden;
  }
  .level i {
    display: block;
    height: 100%;
    background: var(--ok);
    transform-origin: left;
    transition: transform 0.06s linear;
  }

  .recbtn {
    width: 54px;
    height: 54px;
    border-radius: 50%;
    border: 0;
    padding: 0;
    display: grid;
    place-items: center;
    background: transparent;
    box-shadow: inset 0 0 0 3px var(--line-strong);
    cursor: pointer;
  }
  .recbtn .inner {
    width: 40px;
    height: 40px;
    border-radius: 50%;
    background: var(--rec);
    transition: all 0.2s var(--ease);
  }
  .recbtn:hover .inner {
    background: var(--rec-hover);
  }
  .recbtn.on .inner {
    width: 20px;
    height: 20px;
    border-radius: 5px;
  }
  .recbtn.counting .inner {
    opacity: 0.55;
  }
  .recbtn:disabled {
    opacity: 0.4;
    cursor: default;
  }

  .right {
    display: flex;
    align-items: center;
    justify-content: flex-end;
    gap: 4px;
  }
  .right .segmented {
    margin-right: 4px;
  }
  .btn.active {
    background: var(--active);
  }

  .options {
    position: absolute;
    right: 14px;
    bottom: calc(100% + 8px);
    width: 320px;
    padding: 6px;
    border-radius: var(--r-l);
    background: var(--panel);
    box-shadow: var(--dialog-shadow);
    z-index: 5;
  }
  .orow {
    width: 100%;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 9px 10px;
    border: 0;
    border-radius: var(--r);
    background: transparent;
    color: var(--ink);
    text-align: left;
    cursor: pointer;
    font: inherit;
  }
  .orow:hover {
    background: var(--hover);
  }
  .orow:disabled {
    opacity: 0.5;
    cursor: default;
  }
  .orow strong {
    display: block;
    font-weight: 500;
  }
  .orow small {
    display: block;
    color: var(--ink-3);
    font-size: 12px;
  }
  .omuted {
    padding: 6px 10px 4px;
    color: var(--ink-3);
    font-size: 12px;
  }
</style>
