# Onen - AI Coding Assistant

**Onen** (Acholi for "unity/oneness") - A privacy-first AI assistant that learns from your coding patterns, workflows, and preferences to provide proactive, personalized assistance.

## Features

### 🎯 Coding-First Assistant
- **Multi-language support**: Rust, Python, TypeScript, Go, C++ (via LSP)
- **Code operations**: Read, write, search, edit, refactor
- **Git integration**: Status, diff, log, commit, push, branch management
- **Test runner**: Cargo, pytest, go test, npm test
- **Build system**: Auto-detect Cargo, npm, pip, CMake, Make
- **Debug adapter**: DAP support for multiple languages

### 🏠 Smart Home & System Control
- **Home Assistant**: Lights, climate, sensors, scripts, automations
- **System**: Volume, brightness, app launching, clipboard, power management
- **Cross-platform**: Windows (primary), Linux, macOS support

### 🧠 Adaptive Learning (Privacy-First)
- **Passive observation**: LSP edits, shell commands, git history
- **Pattern extraction**: Code style, workflows, conventions
- **Proactive suggestions**: Based on your personal patterns
- **Local-only storage**: SQLCipher encrypted, no cloud

### 🔄 Hybrid LLM Architecture
- **Local**: Ollama (CodeLlama, DeepSeek-Coder) for simple tasks
- **Cloud**: OpenAI GPT-4o-mini for complex reasoning
- **Smart routing**: Automatic complexity-based routing

## Architecture

```
┌─────────────────────────────────────────────────────────────┐
│                    RUST CORE (Tauri v2)                     │
│  ┌──────────┐  ┌──────────┐  ┌──────────┐  ┌────────────┐  │
│  │ Audio I/O│  │Wake Word │  │   LSP    │  │   Git      │  │
│  │ (cpal)   │  │Porcupine │  │(rust-analyzer,│ │  (libgit2) │  │
│  └──────────┘  └──────────┘  │ pyright, etc.)│ └────────────┘  │
└─────────────────────────────────────────────────────────────┘
                              │ gRPC/JSON-RPC
                              ▼
┌─────────────────────────────────────────────────────────────┐
│                  PYTHON SERVICES (FastAPI)                  │
│  ┌──────────┐  ┌──────────┐  ┌──────────┐  ┌────────────┐  │
│  │   STT    │  │   LLM    │  │   TTS    │  │  Skills    │  │
│  │faster-   │  │Router:   │  │ElevenLabs│  │  Registry  │  │
│  │ whisper  │  │Local+    │  │  Flash   │  │            │  │
│  └──────────┘  │Cloud     │  └──────────┘  └────────────┘  │
│                └──────────┘                                 │
└─────────────────────────────────────────────────────────────┘
```

## Quick Start

### Prerequisites
- **Rust** 1.75+ (`rustup install stable`)
- **Python** 3.11+
- **Node.js** 18+ (for Tauri)
- **Ollama** (for local LLM): `curl -fsSL https://ollama.ai/install.sh | sh`
- **Porcupine keyword**: Generate "Hey Onen" from [Picovoice Console](https://console.picovoice.ai/)

### Development Setup

```bash
# Clone and enter
cd onen

# Start local services (Ollama + ChromaDB)
docker-compose up -d

# Pull local models
docker-compose exec ollama ollama pull deepseek-coder:6b
docker-compose exec ollama ollama pull codellama:7b-instruct

# Build Rust core
cd rust-core
cargo tauri dev

# In another terminal, start Python services
cd python-services
pip install -e .
python server.py
```

### Configuration

1. Copy `config.toml` to `~/.onen/config.toml`
2. Add API keys:
   - `OPENAI_API_KEY` for cloud LLM
   - `ELEVENLABS_API_KEY` for TTS
   - `DEEPGRAM_API_KEY` (optional, for cloud STT)
   - `HA_TOKEN` for Home Assistant

3. Generate wake word keyword:
   - Go to [Picovoice Console](https://console.picovoice.ai/)
   - Create custom keyword "Hey Onen"
   - Download `.ppn` file
   - Place at `~/.onen/keywords/hey_onen.ppn`

### Building

```bash
# Build Rust release
cd rust-core
cargo tauri build

# Build Python services
cd python-services
docker build -t onen-python .
```

## Project Structure

```
onen/
├── rust-core/                 # Tauri v2 application
│   ├── src/
│   │   ├── audio/             # Capture, playback, VAD, wake word
│   │   ├── ipc/               # gRPC client
│   │   ├── system/            # Windows system control
│   │   ├── coding/            # LSP, Git, Project, Symbols, DAP
│   │   ├── learning/          # Observer, Extractor, Store, Profile, Suggest
│   │   ├── config/            # Figment config
│   │   └── tray/              # System tray
│   └── Cargo.toml
├── python-services/           # FastAPI + gRPC
│   ├── services/
│   │   ├── stt/               # faster-whisper, Deepgram
│   │   ├── llm/               # Router, OpenAI, Ollama
│   │   ├── tts/               # ElevenLabs, Piper
│   │   ├── skills/            # Coding, System, Smart Home
│   │   ├── learning/          # Pattern Extractor
│   │   └── memory/            # ChromaDB vector store
│   └── server.py
├── skills/                    # JSON tool schemas
├── docker-compose.yml         # Local dev stack
├── config.toml                # Configuration template
└── README.md
```

## Learning Module

The learning module passively observes and extracts patterns:

| Source | Captures | Use Case |
|--------|----------|----------|
| **LSP** | Edits, completions, navigation, diagnostics | Code style, common patterns |
| **Shell** | Commands, args (sanitized), exit codes, duration | Workflow optimization |
| **Git** | Commits, messages, branches, checkouts | Conventions, branching strategy |
| **Filesystem** | Project structure, config changes | Project context |

### Privacy Controls
- All data encrypted with SQLCipher (AES-256)
- Local-only storage (`~/.onen/learning.db`)
- 30-day rolling observation log
- User-inspectable, exportable, deletable
- Per-source opt-in/out

## Wake Word

Generate custom "Hey Onen" keyword:
1. Sign up at [Picovoice Console](https://console.picovoice.ai/)
2. Create keyword → "Hey Onen"
3. Download `.ppn` for Windows
4. Place at `~/.onen/keywords/hey_onen.ppn`

Free tier: 3 custom keywords.

## Configuration Reference

See `config.toml` for all options. Key sections:

```toml
[audio]
sample_rate = 16000          # STT input
wake_word_sensitivity = 0.7  # 0.0-1.0

[stt]
provider = "faster-whisper"  # or "deepgram"
model = "base"               # tiny, base, small, medium, large

[llm]
cloud_model = "gpt-4o-mini"
local_model = "deepseek-coder:6b"
router_threshold = 0.7       # Complexity threshold for cloud

[tts]
provider = "elevenlabs"      # or "piper"
voice_id = "21m00Tcm4TlvDq8ikWAM"

[learning]
enabled = true
storage_path = "~/.onen/learning.db"

[learning.suggestions]
proactive = true
min_confidence = 0.7
show_reasoning = true
```

## Hotkeys

| Shortcut | Action |
|----------|--------|
| `Ctrl+Alt+O` | Toggle Onen window |
| `Ctrl+Alt+Space` | Push-to-talk (30s) |
| `Hey Onen` | Wake word |

## License

MIT OR Apache-2.0