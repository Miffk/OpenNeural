# OpenNeural

**English** · [Русский](README.md)

A desktop app for Windows and Linux that runs neural networks locally: language models (chat), image and video generation, and speech recognition. Download models from [Hugging Face](https://huggingface.co) inside the app or add your own files. OpenNeural detects your hardware and suggests the model and quantization that fit your computer best.

## Features

- **Hardware detection**: CPU (cores, AVX2/AVX-512), RAM, NVIDIA GPUs (NVML), AMD and Intel GPUs (Vulkan, DXGI on Windows, sysfs on Linux) and free disk space, with live CPU/RAM/VRAM/GPU usage.
- **Recommendations**: for every model and quantization OpenNeural estimates the memory needed (weights, KV cache from GGUF metadata, overhead) and how it will run: 🟢 fully on GPU, 🟡 partial offload, 🟠 CPU only, 🔴 won't fit. It also estimates tokens per second and picks the best variant automatically.
- **Hugging Face**: a curated catalog plus search across the whole hub. GGUF quantizations are listed with metadata read remotely from the first 2 MB of the file. Downloads can be paused and resumed and are checked with SHA256; split models and gated models (with a token) are supported.
- **Engines**: one-click install of official [llama.cpp](https://github.com/ggml-org/llama.cpp), [whisper.cpp](https://github.com/ggml-org/whisper.cpp) and [stable-diffusion.cpp](https://github.com/leejet/stable-diffusion.cpp) builds for your GPU (CUDA, Vulkan, ROCm or CPU). You can also point to your own executable.
- **Chat**: streaming answers, markdown, reasoning blocks, image input for vision models, system prompts, regenerate, speed stats.
- **Images and video**: SD 1.5, SDXL, FLUX, Z-Image and Wan 2.1/2.2, with image-to-image and image-to-video, VRAM-saving modes (`--offload-to-cpu`, VAE tiling) and a history gallery.
- **Speech to text**: Whisper with GPU acceleration, translation to English, export to TXT, SRT and VTT.
- **Model comparison**: one prompt on several models, answers and speed side by side.
- **Library**: import files, scan folders, and reuse models already downloaded by LM Studio, Ollama and the Hugging Face cache. Each model can have its own settings.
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

Pushing a `v*` tag makes GitHub Actions build the Windows and Linux installers and attach them to a draft release.
