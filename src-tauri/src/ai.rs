//! Script help from Claude, using the user's own Anthropic API key.
//!
//! The key lives in the system keychain (Keychain on macOS, Credential
//! Manager on Windows, Secret Service / GNOME Keyring on Linux), with a
//! private file as a fallback where no keychain is running. It never goes
//! to the web view. Script text is sent to Anthropic only when the user asks
//! for a rewrite.

use anyhow::{anyhow, Result};
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::io::{BufRead, BufReader};
use std::sync::OnceLock;
use std::time::Duration;
use tauri::{AppHandle, Emitter};

const SERVICE: &str = "app.reko.prompter";
const ACCOUNT: &str = "anthropic-api-key";
const API_VERSION: &str = "2026-10-21";

pub const MODELS: &[(&str, &str, &str)] = &[
    ("claude-opus-5-5", "Claude Opus 5.5", "Best writing"),
    ("claude-sonnet-5-5", "Claude Sonnet 5.5", "Faster, about half the price"),
    ("claude-haiku-5-5", "Claude Haiku 5.5", "Fastest and cheapest"),
];
pub const DEFAULT_MODEL: &str = "claude-opus-5-5";

fn endpoint() -> String {
    // Override only for testing against a local mock server.
    std::env::var("REKO_ANTHROPIC_URL").unwrap_or_else(|_| "https://api.anthropic.com".into()) + "/v1/messages"
}

// ---- key storage --------------------------------------------------------------

fn key_file() -> std::path::PathBuf {
    crate::store::data_dir().join("anthropic-key")
}

fn entry() -> Option<keyring::Entry> {
    keyring::Entry::new(SERVICE, ACCOUNT).ok()
}

/// Where the key is kept, for the settings panel.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KeyStatus {
    pub set: bool,
    /// Last four characters, so the user can tell which key it is.
    pub hint: Option<String>,
    /// "keychain" or "file".
    pub storage: Option<&'static str>,
}

fn read_key() -> Option<(String, &'static str)> {
    if let Some(k) = entry().and_then(|e| e.get_password().ok()).filter(|k| !k.is_empty()) {
        return Some((k, "keychain"));
    }
    std::fs::read_to_string(key_file()).ok().map(|k| k.trim().to_string()).filter(|k| !k.is_empty()).map(|k| (k, "file"))
}

pub fn key_status() -> KeyStatus {
    match read_key() {
        Some((k, storage)) => KeyStatus {
            set: true,
            hint: Some(k.chars().rev().take(4).collect::<Vec<_>>().into_iter().rev().collect()),
            storage: Some(storage),
        },
        None => KeyStatus { set: false, hint: None, storage: None },
    }
}

pub fn set_key(key: &str) -> Result<KeyStatus> {
    let key = key.trim();
    if key.is_empty() {
        clear_key();
        return Ok(key_status());
    }
    if !key.starts_with("sk-ant-") || key.len() < 20 || key.chars().any(char::is_whitespace) {
        return Err(anyhow!("that doesn't look like an Anthropic API key (they start with sk-ant-)"));
    }
    let _ = std::fs::remove_file(key_file());
    let saved = entry().map(|e| e.set_password(key).is_ok()).unwrap_or(false)
        // Some keychains accept the write but can't be read back (locked or missing).
        && entry().and_then(|e| e.get_password().ok()).as_deref() == Some(key);
    if !saved {
        write_private(&key_file(), key)?;
    }
    Ok(key_status())
}

pub fn clear_key() {
    if let Some(e) = entry() {
        let _ = e.delete_credential();
    }
    let _ = std::fs::remove_file(key_file());
}

fn write_private(path: &std::path::Path, text: &str) -> Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    #[cfg(unix)]
    {
        use std::io::Write;
        use std::os::unix::fs::OpenOptionsExt;
        let mut f = std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(path)?;
        f.write_all(text.as_bytes())?;
    }
    #[cfg(not(unix))]
    std::fs::write(path, text)?;
    Ok(())
}

// ---- tasks ------------------------------------------------------------------

#[derive(Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Request {
    pub id: String,
    /// spoken, shorten, fit, simplify, fix, mark, draft, custom
    pub task: String,
    /// The text to work on (the selection, or the whole script).
    pub text: String,
    /// The whole script, for context when `text` is only a part of it.
    pub context: Option<String>,
    pub instruction: Option<String>,
    /// For "fit": the target length in words.
    pub target_words: Option<usize>,
    pub model: Option<String>,
}

const SYSTEM: &str = "You are an editor helping someone prepare a script they will read aloud from a teleprompter.

The script uses this markup, which the teleprompter understands:
- A line starting with `# ` is a section heading. It is shown small and is not read aloud.
- `**words**` marks words to stress.
- `[text in brackets]` is a note to the speaker (for example [smile] or [slow down]). It is not read aloud.
- A line with only `[pause]` stops the scroll until the speaker continues.
- A line with only `---` is a divider.

Keep any existing markup unless the task says otherwise. Write for the ear: it will be heard, not read.

Reply with only the resulting script text. Don't add a preamble, explanations, quotation marks around it, or a code block.";

fn task_prompt(r: &Request) -> Result<String> {
    let words = crate::store::spoken_words(&r.text);
    let task = match r.task.as_str() {
        "spoken" => "Rewrite this so it sounds natural spoken aloud: shorter sentences, everyday words, contractions where a person would use them, and a rhythm that's easy to read from a prompter. Keep the meaning, the facts, and the speaker's voice. Keep it about the same length.".to_string(),
        "shorten" => format!("Tighten this. Cut repetition, filler, and weak phrases so it's about a third shorter (around {} words), without losing any point the speaker makes.", (words as f64 * 0.67).round() as usize),
        "fit" => {
            let target = r.target_words.unwrap_or(words).max(10);
            let verb = if target < words { "Shorten" } else { "Expand" };
            format!("{verb} this to about {target} words (it is {words} now), so it fits the speaker's time slot. Keep every key point. {}", if target > words { "Add substance, such as an example or a clearer explanation, not padding." } else { "Cut the least important material first." })
        }
        "simplify" => "Make this easier to say and to follow: plain words, one idea per sentence, no jargon unless it's essential. Keep the meaning and roughly the same length.".to_string(),
        "fix" => "Fix spelling, grammar, and punctuation only. Change as little as possible, and don't reword anything that is already correct.".to_string(),
        "mark" => "Add teleprompter markup to help delivery: `# ` section headings where the topic changes, `**bold**` on the few words that should be stressed (no more than one or two per paragraph), and `[pause]` on its own line at natural beats. Don't change the words themselves.".to_string(),
        "draft" => "These are notes or an outline. Write them up as a script the speaker can read aloud, in a natural, conversational voice. Use `# ` headings for sections. Don't invent facts, figures, or quotes that aren't in the notes.".to_string(),
        "custom" => {
            let ins = r.instruction.as_deref().map(str::trim).filter(|s| !s.is_empty()).ok_or_else(|| anyhow!("write what you'd like changed"))?;
            format!("Edit the script as follows: {ins}")
        }
        other => return Err(anyhow!("unknown task {other}")),
    };
    let mut prompt = String::new();
    if let Some(ctx) = r.context.as_deref().filter(|c| c.trim() != r.text.trim() && !c.trim().is_empty()) {
        prompt.push_str("Here is the whole script, for context only:\n<script>\n");
        prompt.push_str(ctx);
        prompt.push_str("\n</script>\n\nWork only on this part of it, and reply with just the new version of this part:\n<part>\n");
        prompt.push_str(&r.text);
        prompt.push_str("\n</part>\n\n");
    } else {
        prompt.push_str("<script>\n");
        prompt.push_str(&r.text);
        prompt.push_str("\n</script>\n\n");
    }
    prompt.push_str(&task);
    Ok(prompt)
}

// ---- running ----------------------------------------------------------------

fn cancelled() -> &'static Mutex<HashSet<String>> {
    static C: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();
    C.get_or_init(Default::default)
}

pub fn cancel(id: &str) {
    cancelled().lock().insert(id.to_string());
}

fn is_cancelled(id: &str) -> bool {
    cancelled().lock().contains(id)
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct Delta<'a> {
    id: &'a str,
    text: &'a str,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Done {
    pub id: String,
    /// end_turn, max_tokens, refusal, cancelled
    pub stop_reason: String,
    pub model: String,
    pub input_tokens: u64,
    pub output_tokens: u64,
}

fn body(r: &Request, model: &str) -> Result<serde_json::Value> {
    let mut b = serde_json::json!({
        "model": model,
        "max_tokens": 64000,
        "stream": true,
        "system": SYSTEM,
        "messages": [{ "role": "user", "content": task_prompt(r)? }],
    });
    // Light edits run at low effort to stay quick; writing and reshaping get
    // more thought. Haiku runs at its default.
    if model != "claude-haiku-5-5" {
        let effort = if matches!(r.task.as_str(), "draft" | "fit" | "spoken" | "custom") { "medium" } else { "low" };
        b["output_config"] = serde_json::json!({ "effort": effort });
        // If a safety check declines the request, let the API retry it on a
        // suitable model instead of failing.
        b["fallbacks"] = "default".into();
    }
    Ok(b)
}

fn friendly_error(status: u16, body: &str) -> String {
    let detail = serde_json::from_str::<serde_json::Value>(body)
        .ok()
        .and_then(|v| v["error"]["message"].as_str().map(str::to_string))
        .unwrap_or_default();
    match status {
        401 => "Anthropic rejected the API key. Check it in AI settings.".into(),
        402 => "Your Anthropic account is out of credit. Add credit in the Claude Console.".into(),
        403 => format!("This API key isn't allowed to do that. {detail}"),
        404 => format!("That model isn't available to this API key. Try another model in AI settings. {detail}"),
        413 => "That script is too long to send in one go.".into(),
        429 => "Rate limit reached. Wait a moment and try again.".into(),
        529 => "Claude is busy right now. Try again in a minute.".into(),
        500..=599 => "Anthropic had a problem. Try again in a minute.".into(),
        _ => format!("Request failed ({status}). {detail}"),
    }
}

/// Run one request, streaming text to the window as `reko:ai-delta`.
/// Blocking; call from a background thread.
pub fn run(app: &AppHandle, r: Request) -> Result<Done> {
    let (key, _) = read_key().ok_or_else(|| anyhow!("Add your Anthropic API key in AI settings first."))?;
    let id = r.id.clone();
    run_with(&key, r, &|t| {
        let _ = app.emit("reko:ai-delta", Delta { id: &id, text: t });
    })
}

/// The request itself, with the key passed in and text handed to `on_text`.
pub fn run_with(key: &str, r: Request, on_text: &dyn Fn(&str)) -> Result<Done> {
    cancelled().lock().remove(&r.id);
    let model = r.model.clone().filter(|m| MODELS.iter().any(|(id, ..)| id == m)).unwrap_or_else(|| DEFAULT_MODEL.into());
    let payload = body(&r, &model)?.to_string();

    let agent: ureq::Agent = ureq::Agent::config_builder()
        .tls_config(crate::tls())
        .timeout_connect(Some(Duration::from_secs(15)))
        // Long enough for a slow first token; the body streams after that.
        .timeout_recv_response(Some(Duration::from_secs(180)))
        .http_status_as_error(false)
        .build()
        .into();

    // Retry busy or rate-limited responses a couple of times before giving up.
    let mut attempt = 0;
    let resp = loop {
        let mut req = agent
            .post(&endpoint())
            .header("x-api-key", key)
            .header("anthropic-version", API_VERSION)
            .header("content-type", "application/json");
        if model != "claude-haiku-5-5" {
            req = req.header("anthropic-beta", "server-side-fallback-2026-07-01");
        }
        let resp = req.send(&payload).map_err(|e| anyhow!("Couldn't reach Anthropic. Check your internet connection. ({e})"))?;
        let status = resp.status().as_u16();
        if status == 200 {
            break resp;
        }
        let retry_after = resp.headers().get("retry-after").and_then(|v| v.to_str().ok()).and_then(|v| v.parse::<u64>().ok());
        let text = resp.into_body().read_to_string().unwrap_or_default();
        let retryable = matches!(status, 429 | 500 | 502 | 503 | 504 | 529);
        if retryable && attempt < 2 && !is_cancelled(&r.id) {
            attempt += 1;
            std::thread::sleep(Duration::from_secs(retry_after.unwrap_or(2u64.pow(attempt)).min(20)));
            continue;
        }
        return Err(anyhow!(friendly_error(status, &text)));
    };

    let reader = BufReader::new(resp.into_body().into_reader());
    let mut done = Done { id: r.id.clone(), stop_reason: "end_turn".into(), model: model.clone(), input_tokens: 0, output_tokens: 0 };
    let mut event = String::new();
    for line in reader.lines() {
        if is_cancelled(&r.id) {
            done.stop_reason = "cancelled".into();
            break;
        }
        let line = line.map_err(|e| anyhow!("The connection dropped. ({e})"))?;
        if let Some(name) = line.strip_prefix("event:") {
            event = name.trim().to_string();
            continue;
        }
        let Some(data) = line.strip_prefix("data:") else { continue };
        let Ok(v) = serde_json::from_str::<serde_json::Value>(data.trim()) else { continue };
        let kind = v["type"].as_str().unwrap_or(&event).to_string();
        match kind.as_str() {
            "message_start" => {
                if let Some(m) = v["message"]["model"].as_str() {
                    done.model = m.to_string();
                }
                done.input_tokens = v["message"]["usage"]["input_tokens"].as_u64().unwrap_or(0);
            }
            "content_block_delta" => {
                if v["delta"]["type"] == "text_delta" {
                    if let Some(t) = v["delta"]["text"].as_str() {
                        on_text(t);
                    }
                }
            }
            "message_delta" => {
                if let Some(s) = v["delta"]["stop_reason"].as_str() {
                    done.stop_reason = s.to_string();
                }
                if let Some(n) = v["usage"]["output_tokens"].as_u64() {
                    done.output_tokens = n;
                }
            }
            "error" => {
                let ty = v["error"]["type"].as_str().unwrap_or("");
                let msg = v["error"]["message"].as_str().unwrap_or("unknown error");
                return Err(anyhow!(if ty == "overloaded_error" { "Claude is busy right now. Try again in a minute.".to_string() } else { format!("Claude stopped with an error: {msg}") }));
            }
            "message_stop" => break,
            _ => {}
        }
    }
    cancelled().lock().remove(&r.id);
    Ok(done)
}

/// A tiny request to check that the key works.
pub fn test_key(model: Option<String>) -> Result<String> {
    let (key, _) = read_key().ok_or_else(|| anyhow!("No API key saved."))?;
    let model = model.filter(|m| MODELS.iter().any(|(id, ..)| id == m)).unwrap_or_else(|| DEFAULT_MODEL.into());
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .tls_config(crate::tls())
        .timeout_global(Some(Duration::from_secs(60)))
        .http_status_as_error(false)
        .build()
        .into();
    let mut body = serde_json::json!({
        "model": model,
        "max_tokens": 16,
        "messages": [{ "role": "user", "content": "Reply with the word OK." }],
    });
    if model != "claude-haiku-5-5" {
        body["output_config"] = serde_json::json!({ "effort": "low" });
    }
    let resp = agent
        .post(&endpoint())
        .header("x-api-key", &key)
        .header("anthropic-version", API_VERSION)
        .header("content-type", "application/json")
        .send(&body.to_string())
        .map_err(|e| anyhow!("Couldn't reach Anthropic. Check your internet connection. ({e})"))?;
    let status = resp.status().as_u16();
    let text = resp.into_body().read_to_string().unwrap_or_default();
    if status != 200 {
        return Err(anyhow!(friendly_error(status, &text)));
    }
    Ok(format!("Connected to {}", MODELS.iter().find(|(id, ..)| *id == model).map(|m| m.1).unwrap_or(&model)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn req(task: &str, text: &str) -> Request {
        Request { id: "t".into(), task: task.into(), text: text.into(), context: None, instruction: None, target_words: Some(50), model: None }
    }

    #[test]
    fn prompts_build() {
        for t in ["spoken", "shorten", "fit", "simplify", "fix", "mark", "draft"] {
            let p = task_prompt(&req(t, "Hello there everyone.")).unwrap();
            assert!(p.contains("<script>\nHello there everyone.\n</script>"), "{t}");
        }
        assert!(task_prompt(&req("custom", "x")).is_err());
        assert!(task_prompt(&req("nope", "x")).is_err());
        let mut r = req("fit", "one two three");
        r.target_words = Some(100);
        assert!(task_prompt(&r).unwrap().contains("Expand this to about 100 words"));
    }

    #[test]
    fn selection_sends_context() {
        let mut r = req("simplify", "Second part.");
        r.context = Some("First part. Second part.".into());
        let p = task_prompt(&r).unwrap();
        assert!(p.contains("<part>\nSecond part.\n</part>"));
        assert!(p.contains("<script>\nFirst part. Second part.\n</script>"));
    }

    #[test]
    fn body_options_per_model() {
        let b = body(&req("fix", "x"), "claude-opus-5-5").unwrap();
        assert_eq!(b["fallbacks"], "default");
        assert_eq!(b["stream"], true);
        let h = body(&req("fix", "x"), "claude-haiku-5-5").unwrap();
        assert!(h.get("fallbacks").is_none());
    }
}

#[cfg(test)]
mod keychain_tests {
    /// Touches the real system keychain, so it only runs when asked:
    /// `cargo test -- --ignored keychain`
    #[test]
    #[ignore]
    fn keychain_roundtrip() {
        assert!(!super::key_status().set, "a key is already saved; not touching it");
        let s = super::set_key("sk-ant-api03-reko-keychain-test-1234").unwrap();
        assert!(s.set);
        assert_eq!(s.hint.as_deref(), Some("1234"));
        eprintln!("stored in: {:?}", s.storage);
        assert!(super::set_key("not a key").is_err());
        super::clear_key();
        assert!(!super::key_status().set);
    }
}
