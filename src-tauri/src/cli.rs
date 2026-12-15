//! `reko script …`: the script library from a terminal.
//!
//! These commands read and write the same library file as the app, so a
//! person, a shell script or a coding agent can list, read, write and change
//! scripts without the window. They work whether or not Reko is running; when
//! it is, it notices the change within a second and shows it (see
//! `watch_library` in lib.rs).
//!
//! Before a script's text is replaced or the script is deleted, the old text
//! is copied to the `backups` folder next to the library, because the
//! terminal has no undo.

use crate::store::{spoken_words, Script, ScriptMeta, Store};
use anyhow::{anyhow, bail, Context, Result};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

pub const USAGE: &str = "\
Work with Reko's script library from the terminal.

  reko script list                       Every script: id, words, last change, title
  reko script show <script>              Print a script's text
  reko script new <title> [<file>|-]     Add a script (text from a file, or - for standard input)
  reko script set <script> [<file>|-] [--title <title>]
                                         Replace a script's text, rename it, or both
  reko script rm <script>                Delete a script and its rehearsals
  reko script open <script>              Show a script in the prompter (starts Reko if needed)
  reko script takes <script>             Rehearsal stats for a script, as JSON

<script> is an id from `list` (or the start of one), or a title (or a part
of one that only one script has).

Options:
  --json     list, show, new, set: print JSON instead of text
  --empty    set: allow replacing the text with nothing

A file can be text or Markdown, or a .docx, .odt or .pdf to import.
The text a `set` or `rm` replaces is kept in the backups folder beside the
library. An open Reko window shows changes within a second.";

const MAX_TEXT: u64 = 5 * 1024 * 1024;
const KEEP_BACKUPS: usize = 200;

/// Run `reko script …` (`args` starts after the word `script`).
/// Returns the process exit code.
pub fn run(args: &[String]) -> i32 {
    let store = match Store::open() {
        Ok(s) => s,
        Err(e) => {
            eprintln!("reko: {e:#}");
            return 1;
        }
    };
    let backups = crate::store::data_dir().join("backups");
    let (mut stdin, mut stdout, mut stderr) = (std::io::stdin().lock(), std::io::stdout().lock(), std::io::stderr().lock());
    let outcome = exec(&store, &backups, args, &mut stdin, &mut stdout, &mut stderr).and_then(|open| match open {
        Some(id) => open_in_app(&id),
        None => Ok(()),
    });
    match outcome {
        Ok(()) => 0,
        Err(e) => {
            let usage = e.downcast_ref::<UsageError>().is_some();
            let _ = writeln!(stderr, "reko: {e:#}");
            if usage {
                let _ = writeln!(stderr, "Try `reko script help`.");
                2
            } else {
                1
            }
        }
    }
}

/// A mistake in how the command was typed, as opposed to a failure doing it.
#[derive(Debug)]
struct UsageError(String);

impl std::fmt::Display for UsageError {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for UsageError {}

fn usage<T>(msg: impl Into<String>) -> Result<T> {
    Err(UsageError(msg.into()).into())
}

#[derive(Default)]
struct Args {
    words: Vec<String>,
    json: bool,
    empty: bool,
    title: Option<String>,
}

fn parse(args: &[String]) -> Result<Args> {
    let mut out = Args::default();
    let mut it = args.iter();
    let mut flags = true;
    while let Some(a) = it.next() {
        match a.as_str() {
            "--" if flags => flags = false,
            "--json" if flags => out.json = true,
            "--empty" if flags => out.empty = true,
            "--title" if flags => match it.next() {
                Some(t) => out.title = Some(t.clone()),
                None => return usage("--title needs a title after it"),
            },
            f if flags && f.starts_with("--") => return usage(format!("unknown option {f}")),
            _ => out.words.push(a.clone()),
        }
    }
    Ok(out)
}

/// One command against `store`. Returns the id of a script to show in the
/// prompter, for `open`.
fn exec(store: &Store, backups: &Path, args: &[String], stdin: &mut dyn Read, out: &mut dyn Write, note: &mut dyn Write) -> Result<Option<String>> {
    let a = parse(args)?;
    let cmd = a.words.first().map(String::as_str).unwrap_or("help");
    let rest = &a.words[1.min(a.words.len())..];
    let arg = |i: usize, what: &str| -> Result<&str> {
        match rest.get(i) {
            Some(s) => Ok(s.as_str()),
            None => usage(format!("`reko script {cmd}` needs {what}")),
        }
    };
    let at_most = |n: usize| -> Result<()> {
        if rest.len() > n {
            return usage(format!("`reko script {cmd}` got more than it takes: {:?}. Put a title with spaces in quotes.", &rest[n..]));
        }
        Ok(())
    };
    match cmd {
        "help" | "-h" => writeln!(out, "{USAGE}")?,
        "list" | "ls" => {
            at_most(0)?;
            let all = store.list()?;
            if a.json {
                writeln!(out, "{}", serde_json::to_string_pretty(&all)?)?;
            } else if all.is_empty() {
                writeln!(note, "No scripts yet. Add one with `reko script new <title> <file>`.")?;
            } else {
                let now = now_ms();
                writeln!(out, "{:<8}  {:>5}  {:<10}  TITLE", "ID", "WORDS", "CHANGED")?;
                for s in &all {
                    writeln!(out, "{:<8}  {:>5}  {:<10}  {}", short(&s.id), s.words, age(now - s.updated), shown(&s.title))?;
                }
            }
        }
        "show" | "cat" => {
            at_most(1)?;
            let s = resolve(store, arg(0, "a script")?)?;
            if a.json {
                writeln!(out, "{}", serde_json::to_string_pretty(&as_json(&s))?)?;
            } else {
                writeln!(note, "{} ({}, {} words)", shown(&s.title), short(&s.id), spoken_words(&s.body))?;
                out.write_all(s.body.as_bytes())?;
                if !s.body.ends_with('\n') {
                    writeln!(out)?;
                }
            }
        }
        "new" | "add" => {
            at_most(2)?;
            let title = arg(0, "a title")?.trim();
            if title.is_empty() {
                return usage("the title is empty");
            }
            let body = match rest.get(1) {
                Some(src) => read_text(src, stdin)?,
                None => String::new(),
            };
            let s = store.create(title, &body)?;
            if a.json {
                writeln!(out, "{}", serde_json::to_string_pretty(&as_json(&s))?)?;
            } else {
                writeln!(out, "Added {} ({}, {} words)", shown(&s.title), short(&s.id), spoken_words(&s.body))?;
            }
        }
        "set" | "update" => {
            at_most(2)?;
            let old = resolve(store, arg(0, "a script")?)?;
            let title = match a.title.as_deref().map(str::trim) {
                Some("") => return usage("the new title is empty"),
                Some(t) => t.to_string(),
                None => old.title.clone(),
            };
            let body = match rest.get(1) {
                Some(src) => {
                    let text = read_text(src, stdin)?;
                    if text.trim().is_empty() && !a.empty {
                        bail!("the new text is empty, so {} was left alone. Add --empty to really clear it.", shown(&old.title));
                    }
                    text
                }
                None if a.title.is_some() => old.body.clone(),
                None => return usage("`reko script set` needs a file (or - for standard input), --title, or both"),
            };
            if body != old.body {
                if let Some(path) = backup(backups, &old)? {
                    writeln!(note, "The old text is kept in {}", path.display())?;
                }
            }
            store.update(&old.id, &title, &body)?;
            let new = Script { title, body, ..old.clone() };
            if a.json {
                writeln!(out, "{}", serde_json::to_string_pretty(&as_json(&new))?)?;
            } else if new.body == old.body {
                writeln!(out, "Renamed {} to {} ({})", shown(&old.title), shown(&new.title), short(&new.id))?;
            } else {
                writeln!(out, "Updated {} ({}): {} → {} words", shown(&new.title), short(&new.id), spoken_words(&old.body), spoken_words(&new.body))?;
            }
        }
        "rm" | "delete" => {
            at_most(1)?;
            let s = resolve(store, arg(0, "a script")?)?;
            if let Some(path) = backup(backups, &s)? {
                writeln!(note, "Its text is kept in {}", path.display())?;
            }
            store.delete(&s.id)?;
            writeln!(out, "Deleted {} ({})", shown(&s.title), short(&s.id))?;
        }
        "open" | "prompt" => {
            at_most(1)?;
            let s = resolve(store, arg(0, "a script")?)?;
            writeln!(out, "Opening {} in the prompter", shown(&s.title))?;
            return Ok(Some(s.id));
        }
        "takes" | "rehearsals" => {
            at_most(1)?;
            let s = resolve(store, arg(0, "a script")?)?;
            writeln!(out, "{}", serde_json::to_string_pretty(&store.list_rehearsals(&s.id)?)?)?;
        }
        other => return usage(format!("unknown command `reko script {other}`")),
    }
    Ok(None)
}

/// Find one script by id, the start of an id, its title, or part of its title.
fn resolve(store: &Store, what: &str) -> Result<Script> {
    let what = what.trim();
    if what.is_empty() {
        return usage("which script? Give its id or title.");
    }
    if let Some(s) = store.get(what)? {
        return Ok(s);
    }
    let all = store.list()?;
    let lower = what.to_lowercase();
    let tiers: [&dyn Fn(&ScriptMeta) -> bool; 3] = [
        &|m| lower.len() >= 4 && m.id.starts_with(&lower),
        &|m| m.title.trim().to_lowercase() == lower,
        &|m| m.title.to_lowercase().contains(&lower),
    ];
    for tier in tiers {
        let hits: Vec<&ScriptMeta> = all.iter().filter(|m| tier(m)).collect();
        match hits.as_slice() {
            [] => continue,
            [one] => return store.get(&one.id)?.ok_or_else(|| anyhow!("that script was just deleted")),
            many => {
                let list: Vec<String> = many.iter().map(|m| format!("  {}  {}", short(&m.id), shown(&m.title))).collect();
                bail!("\"{what}\" fits {} scripts. Use an id instead:\n{}", many.len(), list.join("\n"));
            }
        }
    }
    bail!("no script fits \"{what}\". See them with `reko script list`.")
}

/// Script text from a file, or from standard input for `-`. Word, OpenDocument
/// and PDF files are imported the way the app does it.
fn read_text(source: &str, stdin: &mut dyn Read) -> Result<String> {
    let raw = if source == "-" {
        let mut bytes = Vec::new();
        stdin.take(MAX_TEXT + 1).read_to_end(&mut bytes).context("reading standard input")?;
        if bytes.len() as u64 > MAX_TEXT {
            bail!("that is over 5 MB, which is too big for a script");
        }
        String::from_utf8_lossy(&bytes).into_owned()
    } else {
        let path = Path::new(source);
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
        if matches!(ext.as_str(), "docx" | "odt" | "pdf") {
            return Ok(crate::import::import_file(path)?.body);
        }
        let meta = std::fs::metadata(path).with_context(|| format!("can't open {source}"))?;
        if meta.len() > MAX_TEXT {
            bail!("{source} is over 5 MB, which is too big for a script");
        }
        String::from_utf8_lossy(&std::fs::read(path).with_context(|| format!("can't read {source}"))?).into_owned()
    };
    // Files end with a newline and may start with a byte-order mark; the
    // editor wants neither.
    Ok(raw.trim_start_matches('\u{feff}').replace("\r\n", "\n").trim_end().to_string())
}

/// Copy a script's text to the backups folder before it is replaced or
/// deleted. Returns where it went, or None when there was nothing to keep.
fn backup(dir: &Path, s: &Script) -> Result<Option<PathBuf>> {
    if s.body.trim().is_empty() {
        return Ok(None);
    }
    std::fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
    let slug: String = s.title.chars().map(|c| if c.is_alphanumeric() { c } else { '-' }).take(40).collect();
    let slug = slug.split('-').filter(|p| !p.is_empty()).collect::<Vec<_>>().join("-");
    // The time first, zero-padded, so names sort oldest to newest.
    let path = dir.join(format!("{:013}-{}-{}.md", now_ms(), short(&s.id), if slug.is_empty() { "script" } else { &slug }));
    std::fs::write(&path, &s.body).with_context(|| format!("writing {}", path.display()))?;
    let mut old: Vec<PathBuf> = std::fs::read_dir(dir)?.filter_map(|e| e.ok().map(|e| e.path())).filter(|p| p.extension().is_some_and(|e| e == "md")).collect();
    old.sort();
    for p in old.iter().rev().skip(KEEP_BACKUPS) {
        let _ = std::fs::remove_file(p);
    }
    Ok(Some(path))
}

/// Hand a script to the app: the running one if there is one, else a new one.
/// Started on its own so it outlives this command and the terminal.
fn open_in_app(id: &str) -> Result<()> {
    use std::process::{Command, Stdio};
    let mut cmd = Command::new(std::env::current_exe()?);
    cmd.args(["--prompt", id]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut cmd, 0);
    cmd.spawn().context("starting Reko")?;
    Ok(())
}

fn as_json(s: &Script) -> serde_json::Value {
    serde_json::json!({ "id": s.id, "title": s.title, "words": spoken_words(&s.body), "body": s.body, "created": s.created, "updated": s.updated })
}

fn short(id: &str) -> &str {
    id.get(..8).unwrap_or(id)
}

fn shown(title: &str) -> String {
    format!("\"{}\"", if title.trim().is_empty() { "Untitled script" } else { title.trim() })
}

fn now_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

/// How long ago, from milliseconds.
fn age(ms: i64) -> String {
    let s = ms.max(0) / 1000;
    match s {
        0..=59 => "just now".into(),
        60..=3599 => format!("{} min ago", s / 60),
        3600..=86_399 => format!("{} h ago", s / 3600),
        86_400..=1_209_599 => format!("{} d ago", s / 86_400),
        _ => format!("{} wk ago", s / 604_800),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Lib {
        dir: PathBuf,
        store: Store,
    }

    impl Lib {
        fn new() -> Lib {
            let dir = std::env::temp_dir().join(format!("reko-cli-test-{}", uuid::Uuid::new_v4()));
            std::fs::create_dir_all(&dir).unwrap();
            let store = Store::open_at(dir.join("t.db")).unwrap();
            Lib { dir, store }
        }

        /// Run one command; returns (what it printed, its notes, the id to open).
        fn run(&self, args: &[&str], input: &str) -> Result<(String, String, Option<String>)> {
            let args: Vec<String> = args.iter().map(|s| s.to_string()).collect();
            let (mut out, mut note) = (Vec::new(), Vec::new());
            let open = exec(&self.store, &self.dir.join("backups"), &args, &mut input.as_bytes(), &mut out, &mut note)?;
            Ok((String::from_utf8(out).unwrap(), String::from_utf8(note).unwrap(), open))
        }

        fn backups(&self) -> Vec<PathBuf> {
            std::fs::read_dir(self.dir.join("backups")).map(|d| d.filter_map(|e| e.ok().map(|e| e.path())).collect()).unwrap_or_default()
        }
    }

    impl Drop for Lib {
        fn drop(&mut self) {
            std::fs::remove_dir_all(&self.dir).ok();
        }
    }

    #[test]
    fn write_read_change_delete() {
        let lib = Lib::new();
        let (out, ..) = lib.run(&["new", "Launch talk", "-"], "# Opening\r\nHello **everyone** here.\r\n\r\n").unwrap();
        assert!(out.starts_with("Added \"Launch talk\""), "{out}");
        assert!(out.contains("3 words"), "{out}");

        let (out, note, _) = lib.run(&["show", "launch"], "").unwrap();
        assert_eq!(out, "# Opening\nHello **everyone** here.\n", "line endings and trailing blank lines are tidied");
        assert!(note.contains("Launch talk"));

        let file = lib.dir.join("v2.md");
        std::fs::write(&file, "Hello there, everyone, again.\n").unwrap();
        let (out, note, _) = lib.run(&["set", "Launch talk", file.to_str().unwrap(), "--title", "Launch talk v2"], "").unwrap();
        assert!(out.contains("3 → 4 words"), "{out}");
        assert!(note.contains("old text is kept"), "{note}");
        let kept = lib.backups();
        assert_eq!(kept.len(), 1);
        assert_eq!(std::fs::read_to_string(&kept[0]).unwrap(), "# Opening\nHello **everyone** here.");

        let (out, ..) = lib.run(&["show", "--json", "v2"], "").unwrap();
        let v: serde_json::Value = serde_json::from_str(&out).unwrap();
        assert_eq!(v["title"], "Launch talk v2");
        assert_eq!(v["body"], "Hello there, everyone, again.");
        assert_eq!(v["words"], 4);

        let (out, ..) = lib.run(&["list", "--json"], "").unwrap();
        let all: serde_json::Value = serde_json::from_str(&out).unwrap();
        assert_eq!(all.as_array().unwrap().len(), 2, "the new script and the welcome one");
        let (out, ..) = lib.run(&["list"], "").unwrap();
        assert!(out.lines().next().unwrap().starts_with("ID"), "{out}");
        assert!(out.contains("\"Launch talk v2\""), "{out}");

        let id = v["id"].as_str().unwrap();
        let (out, ..) = lib.run(&["rm", &id[..8]], "").unwrap();
        assert!(out.starts_with("Deleted \"Launch talk v2\""), "{out}");
        assert_eq!(lib.backups().len(), 2, "the deleted text is kept too");
        assert!(lib.run(&["show", id], "").is_err());
    }

    #[test]
    fn rename_keeps_the_text() {
        let lib = Lib::new();
        lib.run(&["new", "Draft", "-"], "Some words here.").unwrap();
        let (out, ..) = lib.run(&["set", "Draft", "--title", "Final"], "this input must not be read").unwrap();
        assert!(out.starts_with("Renamed \"Draft\" to \"Final\""), "{out}");
        assert_eq!(lib.run(&["show", "Final"], "").unwrap().0, "Some words here.\n");
        assert!(lib.backups().is_empty(), "nothing replaced, nothing to keep");
    }

    #[test]
    fn empty_text_needs_saying_so() {
        let lib = Lib::new();
        lib.run(&["new", "Keep me", "-"], "Important words.").unwrap();
        let err = lib.run(&["set", "Keep me", "-"], "  \n").unwrap_err();
        assert!(err.to_string().contains("--empty"), "{err}");
        assert_eq!(lib.run(&["show", "Keep me"], "").unwrap().0, "Important words.\n");
        lib.run(&["set", "Keep me", "-", "--empty"], "").unwrap();
        assert_eq!(lib.run(&["show", "Keep me"], "").unwrap().0, "\n");
        assert_eq!(lib.backups().len(), 1);
    }

    #[test]
    fn finding_scripts() {
        let lib = Lib::new();
        lib.run(&["new", "Team update", "-"], "one").unwrap();
        lib.run(&["new", "Team update March", "-"], "two").unwrap();
        // An exact title wins over a longer one that contains it.
        assert_eq!(lib.run(&["show", "team update"], "").unwrap().0, "one\n");
        assert_eq!(lib.run(&["show", "march"], "").unwrap().0, "two\n");
        let err = lib.run(&["show", "team"], "").unwrap_err().to_string();
        assert!(err.contains("fits 2 scripts"), "{err}");
        let err = lib.run(&["show", "nothing like this"], "").unwrap_err().to_string();
        assert!(err.contains("no script fits"), "{err}");
    }

    #[test]
    fn open_and_mistakes() {
        let lib = Lib::new();
        let (_, _, open) = lib.run(&["open", "welcome"], "").unwrap();
        let id = open.expect("an id to open");
        assert_eq!(lib.store.get(&id).unwrap().unwrap().title, "Welcome to Reko");
        for bad in [&["set", "welcome"][..], &["new"], &["frobnicate"], &["list", "--nope"], &["new", "A", "title", "unquoted"]] {
            let err = lib.run(bad, "").unwrap_err();
            assert!(err.downcast_ref::<UsageError>().is_some(), "{bad:?}: {err}");
        }
        assert!(lib.run(&["help"], "").unwrap().0.contains("reko script list"));
        assert_eq!(lib.run(&["takes", "welcome"], "").unwrap().0.trim(), "[]");
    }

    #[test]
    fn ages() {
        assert_eq!(age(5_000), "just now");
        assert_eq!(age(125_000), "2 min ago");
        assert_eq!(age(3 * 3_600_000), "3 h ago");
        assert_eq!(age(2 * 86_400_000), "2 d ago");
        assert_eq!(age(21 * 86_400_000), "3 wk ago");
    }
}
