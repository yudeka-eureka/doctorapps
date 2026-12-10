# KonsultasiDokterAI — Private Health Q&A & Lab Document Analyzer

> **⚠️ PERHATIAN / WATERMARK:** Aplikasi ini **hanyalah untuk referensi, bukan untuk diikuti** sebagai diagnosis, resep, atau instruksi medis. Selalu konsultasikan dengan dokter atau tenaga medis berlisensi.

**KonsultasiDokterAI** is a local-first, encrypted desktop health companion built with **Tauri v2 (Rust)** and **Svelte 5**. It empowers patients and individuals to understand complex medical terminology and laboratory results (`.pdf`, `.png`/`.jpg`, `.docx`), organize safe initial preparation steps (*Tindakan Pertama*), and generate structured **Doctor Visit Briefs** using their own local subscription AI CLIs (**Antigravity**, **Claude Code**, **OpenAI Codex**, and **Gemini CLI**) — with zero cloud storage, zero API key billing, and zero telemetry.

> **Important Medical Disclaimer**: KonsultasiDokterAI is strictly an educational and consultation-preparation tool. It is **not** a licensed medical provider, does **not** diagnose medical conditions, and does **not** prescribe treatments or medications. Always verify any initial actions (*Tindakan Pertama*) with a qualified physician or emergency medical service.

---

## Key Privacy & Clinical Capabilities

- **Zero-Telemetry Encrypted Local Vault**: All conversation titles, chat messages, uploaded document filenames, extracted lab text, and redaction metadata are encrypted at rest using **AES-256-GCM** inside a local SQLite database (`~/.doctorapps/doctorapps.db` with `0600`-permissioned `master.key`).
- **100% Local Document Extraction & OCR**:
  - **PDF**: Multi-page native Rust extraction (`pdf-extract` + `lopdf` stream fallback).
  - **DOCX**: Local XML paragraph & table extraction preserving biomarker rows.
  - **Scanned Lab Images (`.png` / `.jpg`)**: Native macOS Vision framework (`VNRecognizeTextRequest`) OCR out-of-the-box with automatic `tesseract` fallback on Linux/Windows and immediate temp-file cleanup.
- **Pre-Send PII/PHI Scrubbing & Interactive Redaction Preview**:
  - Automatically masks patient names (`[PATIENT_NAME]`), Indonesian NIK / SSN (`[NATIONAL_ID]`), hospital MRN (`[PATIENT_MRN]`), date of birth (`[DOB]`), home address (`[ADDRESS]`), phone numbers (`[PHONE]`), and email addresses (`[EMAIL]`) before external CLI dispatch.
  - Side-by-side raw vs. scrubbed preview modal lets users inspect and manually edit redactions prior to approval.
- **Subscription AI CLI Orchestration (Subprocess-Isolated)**:
  - Connects directly to pre-authenticated local CLIs (`agy`, `claude`, `codex`, `gemini`) via strict argument arrays and `stdin` piping — never invoking a shell (`sh -c` / `cmd /C`).
  - Streams structured 3-part clinical guidance token-by-token:
    1. **Key Findings** (with Markdown biomarker vs. reference range tables)
    2. **Initial Actions (*Tindakan Pertama*)**
    3. **Doctor Preparation List** (interactive checklist for your appointment)
- **Printable Doctor Visit Brief Export**: One-click export of consultation highlights and questions to `.md` or print-ready PDF.

---

## Architecture Overview

```text
doctorapps/
├── src/                        # Svelte 5 + TypeScript frontend
│   ├── App.svelte              # Main layout, state orchestration & modals
│   ├── app.css                 # Clinical slate/teal design system
│   └── lib/
│       ├── ipc.ts              # Dual Tauri v2 IPC + HTTP/SSE browser bridge client
│       ├── types.ts            # Shared camelCase domain interfaces
│       ├── markdown.ts         # XSS-safe GFM table & 3-section clinical card parser
│       ├── export.ts           # Markdown & printable PDF Doctor Visit Brief exporter
│       └── components/         # TermsGateModal, ProviderBar, Sidebar, ChatView,
│                               # Composer, RedactionModal, DisclaimerFooter
└── src-tauri/                  # Tauri v2 + Rust backend (< 15 MB release binary)
    ├── Cargo.toml              # Optimized LTO release profile & dependencies
    ├── tauri.conf.json         # Window, CSP & bundle configuration
    ├── capabilities/           # Least-privilege Tauri v2 capability ACL
    └── src/
        ├── lib.rs              # Shared AppState & 12 Tauri IPC command handlers
        ├── main.rs             # Native Tauri desktop entrypoint (`doctorapps`)
        ├── models.rs           # Shared domain structs & serde camelCase contracts
        ├── crypto.rs           # AES-256-GCM authenticated encryption & master key
        ├── db.rs               # Encrypted SQLite persistence layer
        ├── pii.rs              # Regex PII/PHI detection & redaction engine
        ├── ingest.rs           # Local PDF, DOCX & Vision/Tesseract image OCR
        ├── prompts.rs          # 3-section health prompt & Doctor Brief templates
        ├── providers.rs        # Subprocess-isolated CLI health check & streaming
        └── bin/dev_bridge.rs   # Local HTTP + SSE dev bridge (`127.0.0.1:4321`)
```

---

## Getting Started

### Prerequisites

- **Rust** (`1.80+`) & Cargo
- **Node.js** (`20+`) & npm
- At least one authenticated subscription AI CLI on your `PATH` (e.g., `claude`, `codex`, `gemini`, or `agy`), **or** set `DOCTORAPPS_MOCK_AI=1` for offline deterministic streaming mode.

### 1. Install Dependencies

```bash
npm install
cargo fetch --manifest-path src-tauri/Cargo.toml
```

### 2. Run Native Desktop App (Tauri v2)

```bash
npx tauri dev
```

### 3. Browser Preview Mode (Vite + Local Rust HTTP/SSE Bridge)

You can also run the full Rust encrypted SQLite + OCR + PII engine against Vite in any browser:

```bash
# Terminal 1: Start the Rust HTTP + SSE bridge on http://127.0.0.1:4321
cargo run --manifest-path src-tauri/Cargo.toml --bin dev_bridge

# (Optional offline deterministic streaming mode)
DOCTORAPPS_MOCK_AI=1 cargo run --manifest-path src-tauri/Cargo.toml --bin dev_bridge

# Terminal 2: Start Vite dev server on http://localhost:5173
npm run dev
```

### 4. Run Tests & Production Builds

```bash
# Run full Rust unit & integration test suite (encryption, PII, OCR/ingest, prompts, IPC)
cargo test --manifest-path src-tauri/Cargo.toml

# Build optimized production frontend bundle
npm run build

# Build stripped, LTO-optimized native Rust binary (< 15 MB target)
cargo build --release --manifest-path src-tauri/Cargo.toml --bin doctorapps
```

---

## Environment Variables

| Variable | Default | Description |
| :--- | :--- | :--- |
| `DOCTORAPPS_DATA_DIR` | `~/.doctorapps` | Custom directory for `doctorapps.db` and `master.key` |
| `DOCTORAPPS_PORT` | `4321` | Port for the `dev_bridge` localhost HTTP + SSE server |
| `DOCTORAPPS_MOCK_AI` | unset | Set to `1` to enable deterministic offline 3-part clinical streaming |
