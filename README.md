# ClipVault

A fast, lightweight, and extensible clipboard manager built with **Rust** and **Tauri v2** (React + TypeScript).

## Project Overview & Structure

ClipVault is organized as a Cargo workspace alongside a pnpm frontend workspace:

```text
clipvault/
├── apps/
│   └── desktop/               # Tauri frontend & application shell
│       ├── src/               # React + TypeScript UI
│       └── src-tauri/         # Tauri backend application (Rust)
├── crates/
│   ├── clipboard-core/        # Domain models, deduplication, and monitoring engine
│   ├── clipboard-storage/     # Storage engine (SQLite / history cache)
│   └── platform-linux/        # Linux-specific clipboard provider (Wayland / X11 via arboard)
├── docs/                      # Architecture and roadmap documentation
├── package.json               # Root workspace scripts (pnpm)
└── Cargo.toml                 # Cargo workspace configuration
```

---

## Prerequisites

Before running or building ClipVault, ensure you have installed:

1. **Rust & Cargo** (v1.85+ recommended, 2024 edition support):
   ```bash
   curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
   ```
2. **Node.js** (v18+ or v20+) and **pnpm**:
   ```bash
   corepack enable
   # or: npm install -g pnpm
   ```
3. **Linux System Dependencies** (for Tauri v2 and clipboard access):
   - **Debian / Ubuntu**:
     ```bash
     sudo apt update
     sudo apt install -y libwebkit2gtk-4.1-dev build-essential curl wget file \
       libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev
     ```
   - **Fedora / RHEL**:
     ```bash
     sudo dnf install -y webkit2gtk4.1-devel openssl-devel curl wget \
       libappindicator-gtk3-devel librsvg2-devel
     ```
   - **Arch Linux**:
     ```bash
     sudo pacman -S --needed webkit2gtk-4.1 base-devel curl wget \
       openssl libappindicator-gtk3 librsvg
     ```

---

## Getting Started & Running

### 1. Install Frontend Dependencies

From the repository root:

```bash
pnpm install
```

---

### 2. Running in Development Mode (Recommended)

Run the full Tauri app with hot reloading for both the frontend (Vite) and the backend (Cargo):

```bash
pnpm tauri:dev
```

*Alternatively, run directly with cargo:*
```bash
cargo run -p desktop --bin desktop
```
*(Note: when running `cargo run` directly without a Vite dev server running, make sure you ran `pnpm build` first so `apps/desktop/dist` exists).*

---

### 3. Running Backend Tests & Checks

Run Rust workspace tests and verification across all crates:

```bash
# Check all workspace crates
cargo check --workspace

# Run all test suites
cargo test --workspace
```

---

### 4. Building for Production

Build packages on their native platform. The output is in
`target/release/bundle/`.

#### Ubuntu and Fedora packages

On Ubuntu (or another Debian-based distribution), install the prerequisites
listed above, then run:

```bash
pnpm package:linux
```

This generates a `.deb` for Ubuntu/Debian, an `.rpm` for Fedora/RHEL, and an
`.AppImage` for portable Linux installs. Build on Linux rather than attempting
to cross-compile from Windows.

On Fedora, use the Fedora prerequisites above and install `rpm-build` before
running the same command.

#### Windows installer

Run this from a Windows machine or a Windows CI runner with Rust, Node.js, and
pnpm installed:

```powershell
pnpm install --frozen-lockfile
pnpm package:windows
```

It produces both a per-user NSIS `.exe` installer and a `.msi` installer. The
NSIS installer downloads Microsoft's WebView2 runtime if it is not already
installed. To distribute the installers publicly, sign the generated `.exe`
and `.msi` with your Windows code-signing certificate.

The included GitHub Actions workflow runs these native builds when a `v*` tag
is pushed, or manually from the Actions tab, and uploads the installers as
workflow artifacts.

---

## Available Root Scripts

| Script | Command | Description |
| --- | --- | --- |
| `pnpm dev` | `pnpm --filter desktop dev` | Starts the Vite frontend dev server |
| `pnpm build` | `pnpm --filter desktop build` | Builds the React frontend dist assets |
| `pnpm tauri` | `pnpm --filter desktop tauri` | Runs Tauri CLI commands |
| `pnpm tauri:dev` | `pnpm --filter desktop tauri dev` | Runs the full desktop app in dev mode |
| `pnpm tauri:build` | `pnpm --filter desktop tauri build` | Bundles the desktop app for release |
| `pnpm package:linux` | `pnpm --filter desktop tauri build --bundles deb,rpm,appimage` | Creates Ubuntu/Debian, Fedora/RHEL, and portable Linux packages |
| `pnpm package:windows` | `pnpm --filter desktop tauri build --bundles nsis,msi` | Creates Windows NSIS and MSI installers (run on Windows) |

