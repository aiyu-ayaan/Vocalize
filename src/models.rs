use crate::types::{DownloadEvent, ModelInfo, ModelKind};
use anyhow::{Context, Result, bail};
use crossbeam_channel::Sender;
use flate2::read::GzDecoder;
use std::fs::{self, File};
use std::io::{BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

fn asr_pack(id: &str, name: &str, compressed_bytes: u64, languages: &[&str]) -> ModelInfo {
    ModelInfo {
        id: id.to_string(),
        name: name.to_string(),
        remote_filename: format!("{id}.tzf.gz"),
        local_filename: format!("{id}.tzf"),
        compressed_bytes,
        languages: languages.iter().map(|s| (*s).to_string()).collect(),
        kind: ModelKind::AsrPack,
    }
}

/// Complete catalog of downloadable models from `TelegramMessenger/TinyASR`:
/// all 38 ASR language packs plus Silero VAD, TinyLID, and TinyPar.
pub fn catalog() -> Vec<ModelInfo> {
    vec![
        // 38 ASR packs
        asr_pack(
            "en-es-it-pt",
            "English, Spanish, Italian, Portuguese",
            32_201_841,
            &["en", "es", "it", "pt"],
        ),
        asr_pack(
            "en-ru-uk",
            "English, Russian, Ukrainian",
            33_400_935,
            &["en", "ru", "uk"],
        ),
        asr_pack("fr-de", "French, German", 32_274_593, &["fr", "de"]),
        asr_pack(
            "hi-mr-ur",
            "Hindi, Marathi, Urdu",
            31_845_582,
            &["hi", "mr", "ur"],
        ),
        asr_pack("zh", "Chinese (Mandarin)", 37_248_428, &["zh"]),
        asr_pack("ja", "Japanese", 38_764_152, &["ja"]),
        asr_pack("ko", "Korean", 37_771_646, &["ko"]),
        asr_pack("ar", "Arabic", 31_288_180, &["ar"]),
        asr_pack(
            "pl-cs-sk",
            "Polish, Czech, Slovak",
            31_813_763,
            &["pl", "cs", "sk"],
        ),
        asr_pack(
            "nl-sv-no-da-is-af",
            "Dutch, Swedish, Norwegian, Danish, Icelandic, Afrikaans",
            38_278_216,
            &["nl", "sv", "no", "da", "is", "af"],
        ),
        asr_pack("tr-az", "Turkish, Azerbaijani", 31_313_496, &["tr", "az"]),
        asr_pack("vi", "Vietnamese", 36_794_068, &["vi"]),
        asr_pack("id-ms", "Indonesian, Malay", 31_307_736, &["id", "ms"]),
        asr_pack(
            "ta-te-kn-ml",
            "Tamil, Telugu, Kannada, Malayalam",
            38_749_394,
            &["ta", "te", "kn", "ml"],
        ),
        asr_pack(
            "gu-bn-pa-si-or-as",
            "Gujarati, Bengali, Punjabi, Sinhala, Odia, Assamese",
            38_290_793,
            &["gu", "bn", "pa", "si", "or", "as"],
        ),
        asr_pack("bn", "Bengali", 35_834_382, &["bn"]),
        asr_pack(
            "bg-sr-hr-bs-sl-mk",
            "Bulgarian, Serbian, Croatian, Bosnian, Slovenian, Macedonian",
            36_792_910,
            &["bg", "sr", "hr", "bs", "sl", "mk"],
        ),
        asr_pack(
            "hu-fi-et",
            "Hungarian, Finnish, Estonian",
            37_774_766,
            &["hu", "fi", "et"],
        ),
        asr_pack("ro-sq", "Romanian, Albanian", 36_809_390, &["ro", "sq"]),
        asr_pack("el", "Greek", 35_845_004, &["el"]),
        asr_pack("he", "Hebrew", 37_799_563, &["he"]),
        asr_pack("fa", "Persian", 35_815_690, &["fa"]),
        asr_pack("en-fa", "English, Persian", 30_111_631, &["en", "fa"]),
        asr_pack("en-km", "English, Khmer", 30_127_841, &["en", "km"]),
        asr_pack("th-lo", "Thai, Lao", 36_804_870, &["th", "lo"]),
        asr_pack("yue", "Cantonese", 39_728_127, &["yue"]),
        asr_pack("am", "Amharic", 36_730_123, &["am"]),
        asr_pack("be", "Belarusian", 36_771_925, &["be"]),
        asr_pack("ka-hy", "Georgian, Armenian", 36_813_389, &["ka", "hy"]),
        asr_pack("kk-ky", "Kazakh, Kyrgyz", 37_766_858, &["kk", "ky"]),
        asr_pack("ku", "Kurdish", 36_787_158, &["ku"]),
        asr_pack("lt-lv", "Lithuanian, Latvian", 36_807_639, &["lt", "lv"]),
        asr_pack("mn", "Mongolian", 36_715_471, &["mn"]),
        asr_pack("my", "Burmese", 35_838_550, &["my"]),
        asr_pack("tg", "Tajik", 36_742_394, &["tg"]),
        asr_pack("tk", "Turkmen", 36_778_359, &["tk"]),
        asr_pack("tt-ba", "Tatar, Bashkir", 37_754_681, &["tt", "ba"]),
        asr_pack("uz", "Uzbek", 34_192_838, &["uz"]),
        // Auxiliary models
        ModelInfo {
            id: "silero_vad".to_string(),
            name: "Silero VAD (Voice Activity Detection)".to_string(),
            remote_filename: "silero_vad.onnx.gz".to_string(),
            local_filename: "silero_vad.onnx".to_string(),
            compressed_bytes: 1_936_861,
            languages: Vec::new(),
            kind: ModelKind::Vad,
        },
        ModelInfo {
            id: "tinylid".to_string(),
            name: "TinyLID (Language Auto-Detection)".to_string(),
            remote_filename: "tinylid.bin.gz".to_string(),
            local_filename: "tinylid.bin".to_string(),
            compressed_bytes: 3_877_996,
            languages: Vec::new(),
            kind: ModelKind::Lid,
        },
        ModelInfo {
            id: "tinypar".to_string(),
            name: "TinyPar (Paragraph Formatting)".to_string(),
            remote_filename: "tinypar.tpar.gz".to_string(),
            local_filename: "tinypar.tpar".to_string(),
            compressed_bytes: 714_826,
            languages: Vec::new(),
            kind: ModelKind::Paragraph,
        },
    ]
}

/// Manages local model files, installation status, and asynchronous Hugging Face downloads.
#[derive(Debug, Clone)]
pub struct ModelManager {
    models_dir: PathBuf,
}

impl ModelManager {
    pub fn new(models_dir: PathBuf) -> Self {
        Self { models_dir }
    }

    pub fn models_dir(&self) -> &Path {
        &self.models_dir
    }

    pub fn model_path(&self, info: &ModelInfo) -> PathBuf {
        self.models_dir.join(&info.local_filename)
    }

    pub fn is_installed(&self, info: &ModelInfo) -> bool {
        self.installed_size_bytes(info)
            .is_some_and(|size| size > 0)
    }

    pub fn vad_info() -> ModelInfo {
        Self::find_by_id("silero_vad").expect("silero_vad is always in catalog")
    }

    pub fn is_vad_installed(&self) -> bool {
        self.is_installed(&Self::vad_info())
    }

    pub fn vad_path(&self) -> PathBuf {
        self.model_path(&Self::vad_info())
    }

    pub fn lid_path(&self) -> PathBuf {
        let lid = Self::find_by_id("tinylid").expect("tinylid is always in catalog");
        self.model_path(&lid)
    }

    pub fn find_by_id(id: &str) -> Option<ModelInfo> {
        catalog().into_iter().find(|m| m.id == id)
    }

    pub fn installed_size_bytes(&self, info: &ModelInfo) -> Option<u64> {
        let path = self.model_path(info);
        let meta = fs::metadata(path).ok()?;
        if meta.is_file() {
            Some(meta.len())
        } else {
            None
        }
    }

    pub fn delete_model(&self, info: &ModelInfo) -> Result<()> {
        let path = self.model_path(info);
        if path.exists() {
            fs::remove_file(&path)
                .with_context(|| format!("failed to remove model file {}", path.display()))?;
        }
        Ok(())
    }

    /// Spawns a background thread to download, gunzip, and atomically install `info`.
    pub fn download_model_async(
        &self,
        info: ModelInfo,
        tx: Sender<DownloadEvent>,
        cancel: Arc<AtomicBool>,
    ) {
        let models_dir = self.models_dir.clone();
        let final_path = self.model_path(&info);
        let model_id = info.id.clone();

        let _ = std::thread::Builder::new()
            .name(format!("dl-{}", info.id))
            .spawn(move || {
                match download_and_install(&models_dir, &info, &final_path, &tx, &cancel) {
                    Ok(()) => {
                        let _ = tx.send(DownloadEvent::Completed {
                            model_id,
                            path: final_path,
                        });
                    }
                    Err(err) => {
                        let _ = tx.send(DownloadEvent::Failed {
                            model_id,
                            error: err.to_string(),
                        });
                    }
                }
            });
    }
}

fn download_and_install(
    models_dir: &Path,
    info: &ModelInfo,
    final_path: &Path,
    tx: &Sender<DownloadEvent>,
    cancel: &AtomicBool,
) -> Result<()> {
    fs::create_dir_all(models_dir)
        .with_context(|| format!("failed to create models directory {}", models_dir.display()))?;

    let gz_tmp = models_dir.join(format!("{}.gz.tmp", info.local_filename));
    let out_tmp = models_dir.join(format!("{}.tmp", info.local_filename));

    let cleanup = || {
        let _ = fs::remove_file(&gz_tmp);
        let _ = fs::remove_file(&out_tmp);
    };

    if cancel.load(Ordering::Relaxed) {
        cleanup();
        bail!("download cancelled");
    }

    let client = reqwest::blocking::Client::builder()
        .user_agent("Vocalize/0.1 (TinyASR Desktop)")
        .connect_timeout(Duration::from_secs(30))
        .build()
        .context("failed to build HTTP client")?;

    let url = info.download_url();
    let mut response = client
        .get(&url)
        .send()
        .with_context(|| format!("request failed for {url}"))?
        .error_for_status()
        .with_context(|| format!("HTTP error downloading {url}"))?;

    let total_bytes = response.content_length().or(Some(info.compressed_bytes));
    let _ = tx.send(DownloadEvent::Started {
        model_id: info.id.clone(),
        total_bytes,
    });

    // Stream compressed payload to temporary .gz.tmp file
    {
        let file = File::create(&gz_tmp)
            .with_context(|| format!("failed to create {}", gz_tmp.display()))?;
        let mut writer = BufWriter::new(file);
        let mut buf = [0u8; 64 * 1024];
        let mut downloaded: u64 = 0;
        let mut last_emit = Instant::now();

        loop {
            if cancel.load(Ordering::Relaxed) {
                drop(writer);
                cleanup();
                bail!("download cancelled");
            }

            let n = match response.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => n,
                Err(e) => {
                    drop(writer);
                    cleanup();
                    return Err(e).context("network read error during download");
                }
            };

            if let Err(e) = writer.write_all(&buf[..n]) {
                drop(writer);
                cleanup();
                return Err(e).context("failed to write downloaded chunk");
            }

            downloaded += n as u64;
            if last_emit.elapsed() >= Duration::from_millis(50) {
                let _ = tx.send(DownloadEvent::Progress {
                    model_id: info.id.clone(),
                    downloaded_bytes: downloaded,
                    total_bytes,
                });
                last_emit = Instant::now();
            }
        }

        if let Err(e) = writer.flush() {
            drop(writer);
            cleanup();
            return Err(e).context("failed to flush downloaded file");
        }

        let _ = tx.send(DownloadEvent::Progress {
            model_id: info.id.clone(),
            downloaded_bytes: downloaded,
            total_bytes,
        });
    }

    let _ = tx.send(DownloadEvent::Decompressing {
        model_id: info.id.clone(),
    });

    if let Err(err) = decompress_gzip_file(&gz_tmp, &out_tmp, cancel) {
        cleanup();
        return Err(err);
    }

    let _ = fs::remove_file(&gz_tmp);

    if let Err(e) = fs::rename(&out_tmp, final_path) {
        cleanup();
        return Err(e).with_context(|| {
            format!(
                "failed to rename {} to {}",
                out_tmp.display(),
                final_path.display()
            )
        });
    }

    Ok(())
}

/// Decompresses a `.gz` file into `dst` while honouring `cancel`.
pub(crate) fn decompress_gzip_file(src: &Path, dst: &Path, cancel: &AtomicBool) -> Result<()> {
    let input = File::open(src).with_context(|| format!("failed to open {}", src.display()))?;
    let mut decoder = GzDecoder::new(BufReader::new(input));
    let output = File::create(dst).with_context(|| format!("failed to create {}", dst.display()))?;
    let mut writer = BufWriter::new(output);
    let mut buf = [0u8; 64 * 1024];

    loop {
        if cancel.load(Ordering::Relaxed) {
            bail!("decompression cancelled");
        }
        let n = decoder
            .read(&mut buf)
            .context("gzip decompression failed")?;
        if n == 0 {
            break;
        }
        writer
            .write_all(&buf[..n])
            .context("failed to write decompressed bytes")?;
    }

    writer
        .flush()
        .context("failed to flush decompressed file")?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::Compression;
    use flate2::write::GzEncoder;
    use std::collections::HashSet;

    fn temp_models_dir(tag: &str) -> PathBuf {
        std::env::temp_dir().join(format!(
            "vocalize_models_test_{}_{}",
            tag,
            std::process::id()
        ))
    }

    #[test]
    fn catalog_contains_all_38_asr_packs_and_3_aux_models() {
        let items = catalog();
        assert_eq!(items.len(), 41);

        let asr_count = items.iter().filter(|m| m.kind == ModelKind::AsrPack).count();
        let vad_count = items.iter().filter(|m| m.kind == ModelKind::Vad).count();
        let lid_count = items.iter().filter(|m| m.kind == ModelKind::Lid).count();
        let par_count = items
            .iter()
            .filter(|m| m.kind == ModelKind::Paragraph)
            .count();

        assert_eq!(asr_count, 38);
        assert_eq!(vad_count, 1);
        assert_eq!(lid_count, 1);
        assert_eq!(par_count, 1);

        // Unique IDs and valid filenames/URLs
        let mut ids = HashSet::new();
        for item in &items {
            assert!(ids.insert(item.id.clone()), "duplicate id {}", item.id);
            assert!(item.remote_filename.ends_with(".gz"));
            assert!(!item.local_filename.ends_with(".gz"));
            assert!(item.download_url().starts_with(
                "https://huggingface.co/TelegramMessenger/TinyASR/resolve/main/models/"
            ));
            if item.kind == ModelKind::AsrPack {
                assert!(!item.languages.is_empty());
                assert_eq!(item.remote_filename, format!("{}.tzf.gz", item.id));
                assert_eq!(item.local_filename, format!("{}.tzf", item.id));
            }
        }
    }

    #[test]
    fn lookup_and_paths_work() {
        let dir = temp_models_dir("paths");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let mgr = ModelManager::new(dir.clone());
        assert_eq!(mgr.models_dir(), dir.as_path());

        let vad = ModelManager::vad_info();
        assert_eq!(vad.id, "silero_vad");
        assert_eq!(vad.compressed_bytes, 1_936_861);
        assert_eq!(mgr.vad_path(), dir.join("silero_vad.onnx"));
        assert_eq!(mgr.lid_path(), dir.join("tinylid.bin"));
        assert!(!mgr.is_vad_installed());

        let en = ModelManager::find_by_id("en-es-it-pt").expect("en-es-it-pt exists");
        assert_eq!(en.compressed_bytes, 32_201_841);
        assert!(!mgr.is_installed(&en));
        assert_eq!(mgr.installed_size_bytes(&en), None);

        fs::write(mgr.model_path(&en), b"fake-tzf-data").unwrap();
        assert!(mgr.is_installed(&en));
        assert_eq!(mgr.installed_size_bytes(&en), Some(13));

        mgr.delete_model(&en).unwrap();
        assert!(!mgr.is_installed(&en));
        assert_eq!(mgr.installed_size_bytes(&en), None);

        assert!(ModelManager::find_by_id("nonexistent").is_none());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn decompress_gzip_and_cancel() {
        let dir = temp_models_dir("gzip");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let gz_path = dir.join("sample.tzf.gz");
        let out_path = dir.join("sample.tzf");
        let payload = b"TinyASR test payload 0123456789".repeat(512);

        {
            let f = File::create(&gz_path).unwrap();
            let mut enc = GzEncoder::new(f, Compression::fast());
            enc.write_all(&payload).unwrap();
            enc.finish().unwrap();
        }

        let cancel = AtomicBool::new(false);
        decompress_gzip_file(&gz_path, &out_path, &cancel).unwrap();
        assert_eq!(fs::read(&out_path).unwrap(), payload);

        let cancelled = AtomicBool::new(true);
        let out_cancelled = dir.join("cancelled.tzf");
        let err = decompress_gzip_file(&gz_path, &out_cancelled, &cancelled).unwrap_err();
        assert!(err.to_string().contains("cancelled"));

        let _ = fs::remove_dir_all(&dir);
    }
}
