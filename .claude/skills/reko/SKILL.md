---
name: reko
description: >
  Read, write and change the manuscripts (teleprompter scripts) in Reko, the teleprompter app, from the terminal with `reko script`: list them, print one, add a new one, replace or rename one, delete one, put one on the prompter, read rehearsal stats. Use when the user asks to write, draft, rewrite, shorten, lengthen, translate, fix or look at a manuscript, script, talk, voice-over or anything else they read from the teleprompter, or mentions Reko. Triggers: Reko, teleprompter, prompter, manuscript, manus, script for a video, voice-over text, talking points to read aloud, "put it in Reko", "what scripts do I have".
---

# Manuscripts in Reko

Reko is a teleprompter app. Its script library is one SQLite file, and the `reko script` commands read and write it directly. You never need the window: the commands work whether or not Reko is running, and an open Reko window shows a change within a second.

Don't open the database file yourself. Use the commands, which keep a backup of anything they replace.

If `reko` isn't on the PATH, say so; don't hunt for another way in.

## Commands

```bash
reko script list                          # id, words, last change, title
reko script list --json                   # the same for a program: id, title, preview, words, updated
reko script show <script>                 # the text on stdout (title and word count go to stderr)
reko script show <script> --json          # id, title, words, body, created, updated
reko script new "<title>" <file>          # add a script from a file
reko script new "<title>" -               # ... or from standard input
reko script set <script> <file>           # replace the text (or - for standard input)
reko script set <script> --title "<new>"  # rename only; the text stays
reko script rm <script>                   # delete it and its rehearsals
reko script open <script>                 # show it in the prompter (starts Reko if needed)
reko script takes <script>                # rehearsal stats as JSON
```

`<script>` is an id from `list` (the first 8 characters are enough), or a title, or a part of a title that only one script has. If more than one fits, the command lists the candidates and changes nothing: use an id then.

A file can be plain text or Markdown, or a `.docx`, `.odt` or `.pdf`, which is imported.

## How to work

To change a manuscript, work on a file, not on a string in a command:

```bash
reko script show "block 3 intro" > /tmp/intro.md   # 1. get the current text
# 2. edit /tmp/intro.md with your file tools
reko script set "block 3 intro" /tmp/intro.md      # 3. put it back
```

- **Read before you write.** Always `show` the current text first and edit that. The user may have changed it in the app since you last saw it.
- **`set` replaces the whole text.** There's no partial update, so the file you pass must be the complete manuscript.
- **A new manuscript is `new`, not `set`.** When asked for a different version of an existing one ("a shorter take", "an English version"), add it as a new script with a title that says what it is, unless the user asked to replace the original.
- **Only delete when asked to.** `rm` also deletes the script's rehearsal history.
- **Say what you changed.** After a `set`, tell the user in a sentence or two what is different, and the word count before and after (the command prints it).
- If the user is typing in that same script in the app at the moment you `set` it, what they typed wins and your change is dropped. If they say your change didn't appear, that's why: `show` it again and redo the change on the current text.

Backups: before `set` replaces a text or `rm` deletes a script, the old text is saved as a file in `~/.local/share/reko/backups/` and the command prints its path. To undo a change, `reko script set <script> <that file>`; to bring back a deleted script, `reko script new "<title>" <that file>`.

## What a manuscript looks like

Plain text with a little markup that the prompter understands:

| Write | Meaning |
|---|---|
| `# Opening` | A section marker. Shown small, not read aloud |
| `**really**` | Words to stress |
| `[smile]` | A note to the speaker, shown dimmed, not read aloud |
| `[pause]` on a line of its own | The scroll stops there until the speaker continues |
| `[picture: /absolute/path.png]` on a line of its own | That image file stays up in a panel under the text while the part it stands in is read (right under a `# heading`: for that whole section). Not read aloud, not counted. png, jpg, webp, gif |
| `---` on a line of its own | A divider |

Nothing else is markup: no lists, links, tables, italics or nested headings. Paragraphs are separated by a blank line. Keep the user's existing markup unless they ask otherwise.

## Writing for the prompter

A manuscript is heard, not read. When you write or rewrite one:

- Short sentences, everyday words, contractions where a person would say them. One idea per sentence.
- Write the user's language and keep their voice: look at their other manuscripts (`list`, `show`) for how they talk before writing a new one.
- No bullet points or headings-as-content. If it isn't going to be said, it's a `# section` marker or a `[note]`.
- Write numbers and abbreviations the way they are said aloud when that's unclear ("5 km" is fine; "3:45/km" is better as "three forty-five per kilometre").
- Use `**stress**` sparingly, one or two per paragraph at most, and `[pause]` only at real beats.
- Length: `list` and `show` give the spoken word count (headings and notes aren't counted). The default pace is 140 words a minute, so two minutes is about 280 words. The user's own pace, if they've rehearsed, is in `reko script takes <script>`.
- Don't invent facts, figures or quotes. If the manuscript needs something you don't have, ask, or leave a `[note]` where it goes.

## Rehearsals

`reko script takes <script>` prints one object per read-through, newest first: how long it took (`activeMs`), the speaking pace (`wpm`, against `targetWpm`), how much of the script was covered (`wordsRead` of `totalWords`, `finished`), the passages that were skipped (`skipped[].text`) and how often the speaker went back (`backJumps`). Use it when the user asks how a rehearsal went, or to see which parts they stumble on or leave out before you rewrite.

## Controlling the prompter

These go to the running app:

```bash
reko --action toggle     # play / pause
reko --action restart    # back to the start
reko --action faster     # or: slower, back, forward
reko --action visibility # show / hide the prompter
```

Only do these when the user asks: they may be mid-recording.

## Camera takes

Reko's recorder films the speaker while the prompter runs. `reko --action recorder` opens it and
`reko --action record` starts or stops a take (same rule: only when asked). Takes are saved to
`~/Videos/Reko/<manuscript title> <date> <time>.mp4`, and `reko script takes <script> --json` lists
each take with its `recording` file. To play one: the recorder's "Saved" card or Takes in the main
window, or `mpv <file>`.
