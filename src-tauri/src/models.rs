//! Speech models: a small catalog, downloads with progress, and lookup of
//! the files a recogniser needs.

use anyhow::{bail, Context, Result};
use serde::Serialize;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::{AppHandle, Emitter};

const BASE: &str = "https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models";

pub struct ModelDef {
    pub id: &'static str,
    pub label: &'static str,
    /// BCP-47-ish code; "en" also turns on number spelling.
    pub lang: &'static str,
    pub archive: &'static str,
    pub size_mb: u32,
    pub credit: &'static str,
}

pub const CATALOG: &[ModelDef] = &[
    ModelDef {
        id: "en-zipformer",
        label: "English",
        lang: "en",
        archive: "sherpa-onnx-streaming-zipformer-en-20M-2023-02-17",
        size_mb: 121,
        credit: "k2-fsa Zipformer, Apache-2.0",
    },
    ModelDef {
        id: "en-nemo",
        label: "English · most accurate (fast CPU)",
        lang: "en",
        archive: "sherpa-onnx-nemo-streaming-fast-conformer-transducer-en-80ms-int8",
        size_mb: 98,
        credit: "NVIDIA NeMo FastConformer, CC-BY-4.0",
    },
    ModelDef {
        id: "es-kroko",
        label: "Español",
        lang: "es",
        archive: "sherpa-onnx-streaming-zipformer-es-kroko-2025-08-06",
        size_mb: 118,
        credit: "Kroko ASR by Banafo, CC-BY-SA",
    },
    ModelDef {
        id: "fr-kroko",
        label: "Français",
        lang: "fr",
        archive: "sherpa-onnx-streaming-zipformer-fr-kroko-2025-08-06",
        size_mb: 54,
        credit: "Kroko ASR by Banafo, CC-BY-SA",
    },
    ModelDef {
        id: "de-kroko",
        label: "Deutsch",
        lang: "de",
        archive: "sherpa-onnx-streaming-zipformer-de-kroko-2025-08-06",
        size_mb: 54,
        credit: "Kroko ASR by Banafo, CC-BY-SA",
    },
    ModelDef {
        id: "ru-vosk",
        label: "Русский",
        lang: "ru",
        archive: "sherpa-onnx-streaming-zipformer-small-ru-vosk-int8-2025-08-16",
        size_mb: 22,
        credit: "Vosk by Alpha Cephei, Apache-2.0",
    },
    ModelDef {
        id: "zh-14m",
        label: "中文",
        lang: "zh",
        archive: "sherpa-onnx-streaming-zipformer-zh-14M-2023-02-23",
        size_mb: 70,
        credit: "k2-fsa Zipformer, Apache-2.0",
    },
    ModelDef {
        id: "ko",
        label: "한국어",
        lang: "ko",
        archive: "sherpa-onnx-streaming-zipformer-korean-2024-06-16",
        size_mb: 398,
        credit: "k2-fsa Zipformer, Apache-2.0",
    },
    ModelDef {
        id: "bn-vosk",
        label: "বাংলা",
        lang: "bn",
        archive: "sherpa-onnx-streaming-zipformer-bn-vosk-2026-02-09",
        size_mb: 83,
        credit: "Vosk by Alpha Cephei, Apache-2.0",
    },
    ModelDef {
        id: "multi-8",
        label: "Arabic, Indonesian, Japanese, Russian, Thai, Vietnamese, Chinese + English",
        lang: "multi",
        archive: "sherpa-onnx-streaming-zipformer-ar_en_id_ja_ru_th_vi_zh-2025-02-10",
        size_mb: 247,
        credit: "k2-fsa Zipformer, Apache-2.0",
    },
];

pub const VAD_FILE: &str = "silero_vad.onnx";

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct ModelInfo {
    pub id: String,
    pub label: String,
    pub lang: String,
    pub size_mb: u32,
    pub credit: String,
    pub installed: bool,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct ProgressEvent<'a> {
    id: &'a str,
    received: u64,
    total: u64,
    stage: &'a str,
}

pub fn models_dir() -> PathBuf {
    crate::store::data_dir().join("models")
}

pub fn find(id: &str) -> Option<&'static ModelDef> {
    CATALOG.iter().find(|m| m.id == id)
}

pub struct AsrFiles {
    pub encoder: PathBuf,
    pub decoder: PathBuf,
    pub joiner: PathBuf,
    pub tokens: PathBuf,
}

/// Locate a transducer model's files, preferring int8 weights (faster on CPU).
pub fn asr_files(dir: &Path) -> Option<AsrFiles> {
    let files: Vec<PathBuf> = std::fs::read_dir(dir).ok()?.flatten().map(|e| e.path()).collect();
    let pick = |part: &str| -> Option<PathBuf> {
        let mut c: Vec<&PathBuf> = files
            .iter()
            .filter(|p| {
                let n = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
                n.contains(part) && n.ends_with(".onnx")
            })
            .collect();
        // int8 encoder/joiner are faster; the float decoder is tiny and more reliable.
        let want_int8 = part != "decoder";
        c.sort_by_key(|p| p.to_string_lossy().contains("int8") != want_int8);
        c.first().map(|p| (*p).clone())
    };
    let tokens = dir.join("tokens.txt");
    Some(AsrFiles { encoder: pick("encoder")?, decoder: pick("decoder")?, joiner: pick("joiner")?, tokens: tokens.exists().then_some(tokens)? })
}

pub fn installed(id: &str) -> bool {
    asr_files(&models_dir().join(id)).is_some()
}

pub fn list() -> Vec<ModelInfo> {
    CATALOG
        .iter()
        .map(|m| ModelInfo {
            id: m.id.into(),
            label: m.label.into(),
            lang: m.lang.into(),
            size_mb: m.size_mb,
            credit: m.credit.into(),
            installed: installed(m.id),
        })
        .collect()
}

pub fn vad_path() -> PathBuf {
    models_dir().join(VAD_FILE)
}

static CANCEL: AtomicBool = AtomicBool::new(false);

pub fn cancel() {
    CANCEL.store(true, Ordering::SeqCst);
}

fn download(progress: &dyn Fn(u64, u64, &str), url: &str, dest: &Path) -> Result<()> {
    let agent: ureq::Agent = ureq::Agent::config_builder().tls_config(crate::tls()).build().into();
    let resp = agent.get(url).call().with_context(|| format!("downloading {url}"))?;
    let total: u64 = resp
        .headers()
        .get("content-length")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    let mut body = resp.into_body();
    let mut reader = body.as_reader();
    let tmp = dest.with_extension("part");
    let mut file = std::fs::File::create(&tmp)?;
    let mut buf = vec![0u8; 256 * 1024];
    let mut received = 0u64;
    let mut last_emit = std::time::Instant::now();
    loop {
        if CANCEL.load(Ordering::SeqCst) {
            drop(file);
            let _ = std::fs::remove_file(&tmp);
            bail!("cancelled");
        }
        let n = reader.read(&mut buf)?;
        if n == 0 {
            break;
        }
        file.write_all(&buf[..n])?;
        received += n as u64;
        if last_emit.elapsed().as_millis() > 120 {
            last_emit = std::time::Instant::now();
            progress(received, total, "download");
        }
    }
    file.flush()?;
    drop(file);
    if total > 0 && received != total {
        let _ = std::fs::remove_file(&tmp);
        bail!("download ended early ({received} of {total} bytes)");
    }
    std::fs::rename(&tmp, dest)?;
    Ok(())
}

/// Download and unpack a model, plus the voice-activity model if missing.
pub fn install(app: &AppHandle, id: &str) -> Result<()> {
    let app = app.clone();
    let owned = id.to_string();
    install_with(id, &move |received, total, stage| {
        let _ = app.emit("reko:model-progress", ProgressEvent { id: &owned, received, total, stage });
    })
}

pub fn install_with(id: &str, progress: &dyn Fn(u64, u64, &str)) -> Result<()> {
    CANCEL.store(false, Ordering::SeqCst);
    let def = find(id).context("unknown model")?;
    let root = models_dir();
    std::fs::create_dir_all(&root)?;

    if !vad_path().exists() {
        download(progress, &format!("{BASE}/{VAD_FILE}"), &vad_path())?;
    }
    if installed(id) {
        return Ok(());
    }

    let archive = root.join(format!("{id}.tar.bz2"));
    download(progress, &format!("{BASE}/{}.tar.bz2", def.archive), &archive)?;
    progress(1, 1, "unpack");

    let staging = root.join(format!(".{id}-unpack"));
    let _ = std::fs::remove_dir_all(&staging);
    std::fs::create_dir_all(&staging)?;
    let res = (|| -> Result<()> {
        let file = std::fs::File::open(&archive)?;
        let mut tar = tar::Archive::new(bzip2::read::BzDecoder::new(std::io::BufReader::new(file)));
        for entry in tar.entries()? {
            let mut entry = entry?;
            let path = entry.path()?.into_owned();
            // Keep only the model files; skip test audio and docs.
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("").to_string();
            if path.components().any(|c| c.as_os_str() == "test_wavs") {
                continue;
            }
            if name.ends_with(".onnx") || name == "tokens.txt" || name == "bpe.model" {
                // Skip the full-precision copy when an int8 one exists next to it.
                entry.unpack(staging.join(&name))?;
            }
        }
        Ok(())
    })();
    let _ = std::fs::remove_file(&archive);
    res?;
    // Drop float weights where an int8 twin exists, to save disk space.
    if let Ok(rd) = std::fs::read_dir(&staging) {
        let names: Vec<String> = rd.flatten().filter_map(|e| e.file_name().to_str().map(String::from)).collect();
        for n in &names {
            if n.ends_with(".onnx") && !n.contains("int8") {
                let twin = n.replace(".onnx", ".int8.onnx");
                if names.contains(&twin) && !n.contains("decoder") {
                    let _ = std::fs::remove_file(staging.join(n));
                }
            }
        }
    }
    anyhow::ensure!(asr_files(&staging).is_some(), "the downloaded model is missing files");
    let dest = root.join(id);
    let _ = std::fs::remove_dir_all(&dest);
    std::fs::rename(&staging, &dest)?;
    Ok(())
}

/// Fetch only the voice-activity model (for sound mode).
pub fn ensure_vad() -> Result<()> {
    if vad_path().exists() {
        return Ok(());
    }
    std::fs::create_dir_all(models_dir())?;
    download(&|_, _, _| {}, &format!("{BASE}/{VAD_FILE}"), &vad_path())
}

pub fn remove(id: &str) -> Result<()> {
    find(id).context("unknown model")?;
    let dir = models_dir().join(id);
    if dir.exists() {
        std::fs::remove_dir_all(dir)?;
    }
    Ok(())
}
