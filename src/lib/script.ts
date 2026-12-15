// Turns a script's plain text into blocks the prompter can render.
//
//   # Heading        section marker (not spoken)
//   **bold**         emphasis
//   [anything]       note to self: shown dimmed, never spoken
//   [pause]          on its own line: constant scrolling stops here
//   [picture: path]  on its own line: an image file, kept on screen beside the
//                    text for as long as the part it stands in is being read
//   ---              divider

export type Inline =
  | { kind: "word"; text: string; bold: boolean; index: number }
  | { kind: "space" }
  | { kind: "break" }
  | { kind: "note"; text: string };

export type Block =
  | { kind: "heading"; text: string; picture?: string }
  | { kind: "picture"; src: string }
  | { kind: "divider" }
  | { kind: "pause" }
  | { kind: "para"; inlines: Inline[] };

export interface Parsed {
  blocks: Block[];
  /** Spoken words, in order. Index matches Inline.word.index. */
  words: string[];
}

const PAUSE = /^\[\s*pause\s*\]$/i;
const PICTURE = /^\[\s*(?:picture|image)\s*:\s*(.+?)\s*\]$/i;

export function parse(body: string): Parsed {
  const blocks: Block[] = [];
  const words: string[] = [];
  let para: string[] = [];
  // The heading a picture belongs to, while nothing has been said under it yet.
  let open: Extract<Block, { kind: "heading" }> | null = null;

  const flush = () => {
    if (para.length) {
      blocks.push({ kind: "para", inlines: inlines(para.join("\n"), words) });
      para = [];
      open = null;
    }
  };

  for (const raw of body.replace(/\r\n/g, "\n").split("\n")) {
    const line = raw.trim();
    if (!line) {
      flush();
    } else if (/^#{1,6}\s+/.test(line)) {
      flush();
      open = { kind: "heading", text: line.replace(/^#{1,6}\s+/, "") };
      blocks.push(open);
    } else if (/^(-{3,}|\*{3,}|_{3,})$/.test(line)) {
      flush();
      blocks.push({ kind: "divider" });
    } else if (PAUSE.test(line)) {
      flush();
      blocks.push({ kind: "pause" });
    } else if (PICTURE.test(line)) {
      flush();
      const src = PICTURE.exec(line)![1];
      // Right under a heading, the picture is the heading's: it is up from the
      // moment the heading reaches the reading line.
      if (open && !open.picture) open.picture = src;
      else blocks.push({ kind: "picture", src });
    } else {
      para.push(line);
    }
  }
  flush();
  return { blocks, words };
}

function inlines(text: string, words: string[]): Inline[] {
  const out: Inline[] = [];
  let bold = false;
  let i = 0;
  let buf = "";

  const pushText = (s: string) => {
    const parts = s.split(/(\s+)/);
    for (const p of parts) {
      if (!p) continue;
      if (/^\s+$/.test(p)) {
        if (p.includes("\n")) out.push({ kind: "break" });
        else if (out.length && out[out.length - 1].kind !== "space") out.push({ kind: "space" });
      } else {
        out.push({ kind: "word", text: p, bold, index: words.length });
        words.push(p);
      }
    }
  };

  while (i < text.length) {
    if (text.startsWith("**", i)) {
      pushText(buf);
      buf = "";
      bold = !bold;
      i += 2;
    } else if (text[i] === "[") {
      const end = text.indexOf("]", i + 1);
      if (end === -1) {
        buf += text[i++];
        continue;
      }
      pushText(buf);
      buf = "";
      out.push({ kind: "note", text: text.slice(i + 1, end) });
      i = end + 1;
    } else {
      buf += text[i++];
    }
  }
  pushText(buf);
  return out;
}

/** Words a reader will actually say: notes, headings and markers are left out. */
export function spokenWordCount(body: string): number {
  return parse(body).words.length;
}

export function formatDuration(seconds: number): string {
  const s = Math.max(0, Math.round(seconds));
  const m = Math.floor(s / 60);
  const h = Math.floor(m / 60);
  if (h) return `${h}:${String(m % 60).padStart(2, "0")}:${String(s % 60).padStart(2, "0")}`;
  return `${m}:${String(s % 60).padStart(2, "0")}`;
}

const esc = (s: string) => s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");

/**
 * The editor's highlighting, as HTML. Follows `parse`: what you'll say stays
 * bright, headings, notes, pauses and markers are dimmed. Only colour and
 * shadows change, never the size of a character, so it lines up exactly with
 * the text area drawn on top of it.
 */
export function highlight(body: string): string {
  let bold = false;
  const out: string[] = [];
  for (const line of body.split("\n")) {
    const t = line.trim();
    if (!t) {
      bold = false;
      out.push(esc(line));
    } else if (/^#{1,6}\s+/.test(t)) {
      bold = false;
      const m = /^(\s*#{1,6}\s+)(.*)$/.exec(line)!;
      out.push(`<span class="h-mark">${esc(m[1])}</span><span class="h-head">${esc(m[2])}</span>`);
    } else if (/^(-{3,}|\*{3,}|_{3,})$/.test(t)) {
      bold = false;
      out.push(`<span class="h-mark">${esc(line)}</span>`);
    } else if (PAUSE.test(t)) {
      bold = false;
      const m = /^(\s*)(.*?)(\s*)$/.exec(line)!;
      out.push(`${m[1]}<span class="h-pause">${esc(m[2])}</span>${m[3]}`);
    } else {
      let html = "";
      let i = 0;
      let buf = "";
      const text = () => {
        if (buf) html += bold ? `<span class="h-bold">${esc(buf)}</span>` : esc(buf);
        buf = "";
      };
      while (i < line.length) {
        if (line.startsWith("**", i)) {
          text();
          html += `<span class="h-mark">**</span>`;
          bold = !bold;
          i += 2;
        } else if (line[i] === "[" && line.indexOf("]", i + 1) !== -1) {
          text();
          const end = line.indexOf("]", i + 1);
          html += `<span class="h-note">${esc(line.slice(i, end + 1))}</span>`;
          i = end + 1;
        } else buf += line[i++];
      }
      text();
      out.push(html);
    }
  }
  // A trailing newline needs something after it to take up its line.
  return out.join("\n") + "​";
}
