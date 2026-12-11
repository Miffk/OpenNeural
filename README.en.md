# OpenNeural

**English** · [Русский](README.md)

A desktop app for Windows and Linux that runs neural networks locally: language models (chat), image and video generation, and speech recognition. Download models from [Hugging Face](https://huggingface.co) inside the app or add your own files. OpenNeural detects your hardware and suggests the model and quantization that fit your computer best.

## Features

- **Hardware detection**: CPU (cores, AVX2/AVX-512), RAM, NVIDIA GPUs (NVML), AMD and Intel GPUs (Vulkan, DXGI on Windows, sysfs on Linux) and free disk space, with live CPU/RAM/VRAM/GPU usage.
- **Recommendations**: for every model and quantization OpenNeural estimates the memory needed (weights, KV cache from GGUF metadata, overhead) and how it will run: 🟢 fully on GPU, 🟡 partial offload, 🟠 CPU only, 🔴 won't fit. It also estimates tokens per second and picks the best variant automatically.
- **Hugging Face**: a curated catalog plus search across the whole hub. GGUF quantizations are listed with metadata read remotely from the first 2 MB of the file. Downloads can be paused and resumed and are checked with SHA256; split models and gated models (with a token) are supported.
- **Engines**: one-click install of official [llama.cpp](https://github.com/ggml-org/llama.cpp), [whisper.cpp](https://github.com/ggml-org/whisper.cpp) and [stable-diffusion.cpp](https://github.com/leejet/stable-diffusion.cpp) builds for your GPU (CUDA, Vulkan, ROCm or CPU). You can also point to your own executable.
- **Chat**: streaming answers, markdown, reasoning blocks, image input for vision models, system prompts, regenerate, speed stats.
- **Images and video**: SD 1.5, SDXL, FLUX, Z-Image and Wan 2.1/2.2, with image-to-image and image-to-video, VRAM-saving modes (`--offload-to-cpu`, VAE tiling) and an animated canvas that assembles the picture from the engine's previews.
- **Speech to text**: Whisper with GPU acceleration, translation to English, export to TXT, SRT and VTT.
- **Model comparison**: one prompt on several models, answers and speed side by side.
- **Library**: import files, scan folders, and reuse models already downloaded by LM Studio, Ollama and the Hugging Face cache. Each model can have its own settings.
- **Sessions**: chats, images, video, speech and comparisons share one Recent list with search (Ctrl+K). A new session (Ctrl+N) opens a screen to pick the mode and model; the prompt box is always at the bottom. Drop an audio file, a start image or a picture for a vision model onto the window to attach it.
- **Self-update** for the app and its engines, see [below](#updates).
- **UI** in 9 languages: English, Russian, Ukrainian, German, French, Spanish, Portuguese, Chinese and Japanese. The system language is used by default. Light, dark and system themes.

## Stack

Tauri 2 (Rust) + Svelte 5 + TypeScript. Models run in llama.cpp, whisper.cpp and stable-diffusion.cpp as separate processes, so an engine crash never takes the app down and engines update independently. Data is stored in SQLite.

## Build

Requires [Rust](https://rustup.rs), Node.js 20+ and the [Tauri prerequisites](https://tauri.app/start/prerequisites/).

```bash
npm install
```

```bash
npm run tauri dev
```

```bash
npm run tauri build
```

Tests:

```bash
cd src-tauri && cargo test
```

Pushing a `v*` tag makes GitHub Actions build the Windows and Linux installers and attach them, together with the updater's `latest.json`, to a draft release. Installed copies see the update once the release is published.

## Updates

OpenNeural checks [GitHub Releases](https://github.com/Miffk/OpenNeural/releases) at start-up and every 6 hours (you can turn this off in Settings → Updates). When a new version is out, an Update button appears at the bottom of the sidebar: the app downloads it, verifies the signature and restarts.

- Windows (NSIS or MSI installer) and the Linux AppImage update themselves.
- `.deb` and `.rpm` packages can't, so they get a link to the release page instead. AppImage is the recommended Linux format.
- Engines (llama.cpp etc.) update separately: Settings → Engines → Check for updates.

Updates are signed with a minisign key. The public key is in `src-tauri/tauri.conf.json` (`plugins.updater.pubkey`); the private key lives only in the repository secrets:

1. Generate a key pair (or use the existing one):
   ```bash
   npx tauri signer generate -w ~/.tauri/openneural.key
   ```
2. In GitHub, open Settings → Secrets and variables → Actions and add `TAURI_SIGNING_PRIVATE_KEY` (the contents of `openneural.key`) and `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` (its password).
3. If the key is new, replace `pubkey` in `tauri.conf.json` with the contents of `openneural.key.pub`.

Don't lose the private key: installs that trust one key won't accept an update signed with another.

Without the `TAURI_SIGNING_PRIVATE_KEY` secret the release is still built, but without update packages and `latest.json`: the installers can be downloaded by hand, and installed copies won't see the release. The build log shows an "Unsigned release" warning.
