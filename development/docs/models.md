# Models & TinyASR Integration

Vocalize is powered by [`TelegramMessenger/TinyASR`](https://huggingface.co/TelegramMessenger/TinyASR) using the [`tinyasr`](https://github.com/dkaraush/tinyasr) Rust crate. All models are hosted under:

```text
https://huggingface.co/TelegramMessenger/TinyASR/resolve/main/models/<remote_filename>
```

(`HF_MODELS_BASE_URL` in `src/types.rs`).

## Artifact Kinds (`ModelKind`)

| Kind | File Extension | Purpose | Required? |
| --- | --- | --- | --- |
| `AsrPack` | `.tzf.gz` -> `.tzf` | Quantized INT4 Zipformer acoustic + language model (~28–38 MiB compressed) covering 1–5 related languages per pack (38 packs, 75 languages total) | Yes (at least one active pack) |
| `Vad` | `silero_vad.onnx.gz` -> `silero_vad.onnx` | Silero Voice Activity Detection for speech segmentation and endpointing | Recommended / bundled in workflow |
| `Lid` | `tinylid.bin.gz` -> `tinylid.bin` | TinyLID spoken language identification for automatic language selection (`auto_detect_language`) | Optional |
| `Paragraph` | `tinypar.tpar.gz` -> `tinypar.tpar` | TinyPar punctuation and paragraph formatting post-processor | Optional |

## Language Packs (38 Packs, 75 Languages)

TinyASR groups 75 languages into 38 compact INT4 Zipformer packs (`~28–38 MiB` each), such as:

- `en-es-it-pt` (default active pack: English, Spanish, Italian, Portuguese)
- `de-fr-nl` (German, French, Dutch)
- `ru-uk-be` (Russian, Ukrainian, Belarusian)
- `zh-yue` / `ja-ko` / `ar-fa-ur` / `hi-bn-mr` and 30+ additional regional packs defined in `src/models.rs`.

Each `ModelInfo` entry records:
- `id`: Unique pack identifier (e.g., `"en-es-it-pt"`, `"silero_vad"`)
- `name`: Human-readable label
- `remote_filename`: Compressed filename on Hugging Face (e.g., `"en-es-it-pt.tzf.gz"`)
- `local_filename`: Decompressed filename in `~/.local/share/vocalize/models/` (e.g., `"en-es-it-pt.tzf"`)
- `compressed_bytes`: Approximate download size for UI display and progress estimation
- `languages`: Supported ISO language codes (empty for `Vad`, `Lid`, `Paragraph`)
- `kind`: `ModelKind`

## Download & Decompression Pipeline

1. **Request**: `src/models.rs` spawns a background download using `reqwest::blocking::Client` (with `rustls-tls`).
2. **Progress Events**: Emits `DownloadEvent::Started`, periodic `DownloadEvent::Progress { downloaded_bytes, total_bytes }`, and `DownloadEvent::Decompressing`.
3. **Streaming Gzip Decompression**: Reads the `.gz` stream through `flate2::read::GzDecoder` into a temporary `.part` file inside `~/.local/share/vocalize/models/`.
4. **Atomic Activation**: Renames the `.part` file to `local_filename` upon completion and emits `DownloadEvent::Completed { model_id, path }`.
5. **Cleanup**: Deleting a model removes `local_filename` from `~/.local/share/vocalize/models/`.

## Inference Tuning

Configured in `AppConfig` (`src/config.rs`):
- `threads` (`usize`, default `0` = auto): CPU threads allocated to TinyASR inference.
- `beam_width` (`usize`, default `4`, `1` = greedy): Second-pass decoding beam width.
- `language` (`String`, default `"en"`): Target language code within the active pack, or `"auto"` when `auto_detect_language` is enabled with `tinylid.bin`.
