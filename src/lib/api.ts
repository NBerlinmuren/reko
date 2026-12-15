import { invoke } from "@tauri-apps/api/core";

export interface ScriptMeta {
  id: string;
  title: string;
  preview: string;
  words: number;
  updated: number;
}

export interface Script {
  id: string;
  title: string;
  body: string;
  created: number;
  updated: number;
}

export interface MonitorInfo {
  index: number;
  name: string;
  x: number;
  y: number;
  width: number;
  height: number;
  primary: boolean;
}

export interface HotkeyInfo {
  mode: "gnome" | "native";
  installed: boolean;
  bindings: Record<string, string>;
  labels: Record<string, string>;
  errors: string[];
}

export interface ModelInfo {
  id: string;
  label: string;
  lang: string;
  sizeMb: number;
  credit: string;
  installed: boolean;
}

export interface InputDevice {
  id: string;
  name: string;
  default: boolean;
}

export interface VoiceStart {
  mode: "voice" | "sound";
  model: string;
  device: string | null;
  words: string[];
  startWord: number;
  commands: boolean;
}

export interface RemoteInfo {
  running: boolean;
  url: string | null;
  qrSvg: string | null;
  clients: number;
}

export interface DockInfo {
  docked: boolean;
  notchWidth: number;
  notchHeight: number;
}

export interface Imported {
  title: string;
  body: string;
}

export interface AiModel {
  id: string;
  name: string;
  note: string;
}

export interface AiKeyStatus {
  set: boolean;
  hint: string | null;
  storage: "keychain" | "file" | null;
}

export interface AiRequest {
  id: string;
  task: string;
  text: string;
  context?: string | null;
  instruction?: string | null;
  targetWords?: number | null;
  model?: string | null;
}

export interface AiDone {
  id: string;
  stopReason: string;
  model: string;
  inputTokens: number;
  outputTokens: number;
}

export interface UpdateInfo {
  version: string;
  current: string;
  notes: string | null;
  canInstall: boolean;
  url: string;
}

export const api = {
  listScripts: () => invoke<ScriptMeta[]>("list_scripts"),
  getScript: (id: string) => invoke<Script | null>("get_script", { id }),
  createScript: (title: string, body: string) => invoke<Script>("create_script", { title, body }),
  updateScript: (id: string, title: string, body: string) => invoke<number>("update_script", { id, title, body }),
  deleteScript: (id: string) => invoke<void>("delete_script", { id }),
  getSetting: (key: string) => invoke<string | null>("get_setting", { key }),
  setSetting: (key: string, value: string) => invoke<void>("set_setting", { key, value }),
  openPrompter: (id: string) => invoke<void>("open_prompter", { id }),
  recOpen: () => invoke<void>("rec_open"),
  updateCheck: () => invoke<UpdateInfo | null>("update_check"),
  updateInstall: () => invoke<void>("update_install"),
  updateAuto: (on?: boolean) => invoke<boolean>("update_auto", { on: on ?? null }),
  appVersion: () => invoke<string>("app_version"),
  openReleases: () => invoke<void>("open_releases"),
  recBegin: (name: string, ext: string) => invoke<{ id: string; path: string }>("rec_begin", { name, ext }),
  recChunk: (id: string, bytes: Uint8Array) => invoke<void>("rec_chunk", bytes, { headers: { "x-rec-id": id } }),
  recEnd: (id: string) => invoke<{ path: string; bytes: number }>("rec_end", { id }),
  recDiscard: (id: string) => invoke<void>("rec_discard", { id }),
  cleanMicStart: () => invoke<string | null>("clean_mic_start"),
  cleanMicStop: () => invoke<void>("clean_mic_stop"),
  recFolder: () => invoke<string>("rec_folder"),
  openPath: (path: string) => invoke<void>("open_path", { path }),
  revealPath: (path: string) => invoke<void>("reveal_path", { path }),
  deleteRecording: (path: string) => invoke<void>("delete_recording", { path }),
  currentScript: () => invoke<string | null>("current_script"),
  /** The bytes of an image file named in a script's [picture: ...] line. */
  readPicture: (path: string) => invoke<ArrayBuffer>("read_picture", { path }),
  prompterOpen: () => invoke<boolean>("prompter_open"),
  runAction: (action: string) => invoke<void>("run_action", { action }),
  setLocked: (locked: boolean) => invoke<void>("set_locked", { locked }),
  isLocked: () => invoke<boolean>("is_locked"),
  listMonitors: () => invoke<MonitorInfo[]>("list_monitors"),
  prompterToMonitor: (index: number, fullscreen: boolean) => invoke<void>("prompter_to_monitor", { index, fullscreen }),
  snapToCamera: () => invoke<void>("snap_to_camera"),
  hotkeyInfo: () => invoke<HotkeyInfo>("hotkey_info"),
  setHotkeys: (bindings: Record<string, string>) => invoke<HotkeyInfo>("set_hotkeys", { bindings }),
  installGnomeHotkeys: () => invoke<HotkeyInfo>("install_gnome_hotkeys"),
  removeGnomeHotkeys: () => invoke<HotkeyInfo>("remove_gnome_hotkeys"),
  readTextFile: (path: string) => invoke<string>("read_text_file", { path }),
  writeTextFile: (path: string, contents: string) => invoke<void>("write_text_file", { path, contents }),
  listModels: () => invoke<ModelInfo[]>("list_models"),
  installModel: (id: string) => invoke<ModelInfo[]>("install_model", { id }),
  cancelDownload: () => invoke<void>("cancel_download"),
  removeModel: (id: string) => invoke<ModelInfo[]>("remove_model", { id }),
  listInputs: () => invoke<InputDevice[]>("list_inputs"),
  startVoice: (opts: VoiceStart) => invoke<void>("start_voice", { opts }),
  stopVoice: () => invoke<void>("stop_voice"),
  voiceSetWord: (word: number) => invoke<void>("voice_set_word", { word }),
  captureInfo: () => invoke<{ support: "full" | "partial" | "none"; enabled: boolean }>("capture_info"),
  setCaptureProtection: (enabled: boolean) => invoke<void>("set_capture_protection", { enabled }),
  dockTop: (enabled: boolean) => invoke<DockInfo>("dock_top", { enabled }),
  remoteStart: () => invoke<RemoteInfo>("remote_start"),
  remoteStop: () => invoke<void>("remote_stop"),
  remoteInfo: () => invoke<RemoteInfo>("remote_info"),
  importFile: (path: string) => invoke<Imported>("import_file", { path }),
  importExtensions: () => invoke<string[]>("import_extensions"),
  saveRehearsal: (id: string, scriptId: string, started: number, data: unknown) =>
    invoke<void>("save_rehearsal", { id, scriptId, started, data }),
  listRehearsals: (scriptId: string) => invoke<import("./rehearsal").TakeSummary[]>("list_rehearsals", { scriptId }),
  deleteRehearsal: (id: string) => invoke<void>("delete_rehearsal", { id }),
  aiModels: () => invoke<AiModel[]>("ai_models"),
  aiKeyStatus: () => invoke<AiKeyStatus>("ai_key_status"),
  aiSetKey: (key: string) => invoke<AiKeyStatus>("ai_set_key", { key }),
  aiClearKey: () => invoke<void>("ai_clear_key"),
  aiTest: (model: string | null) => invoke<string>("ai_test", { model }),
  aiRun: (request: AiRequest) => invoke<void>("ai_run", { request }),
  aiCancel: (id: string) => invoke<void>("ai_cancel", { id }),
  gamepads: () => invoke<string[]>("gamepads"),
  platformInfo: () => invoke<{ os: string; gnomeWayland: boolean }>("platform_info"),
};
