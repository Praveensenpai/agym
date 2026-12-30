# agym (Antigravity Manager)

> **Instant multi-account switcher for Antigravity CLI (agy)**

`agym` allows you to switch between multiple Antigravity accounts instantly without logging out, track real-time Gemini quotas (and Claude when included in your plan) across all accounts, and jump directly into previous chat sessions.

---

## 📸 Visual Showcase

<div align="center">

### ⚡ Interactive Account & Model Quota Dashboard
*Live multi-window quota tracking (weekly & 5-hour rolling limits) with instant account switching.*

![Interactive TUI Dashboard](assets/agym_dashboard.png)

### 💬 Interactive Session Explorer
*Browse Antigravity conversation history across all saved profiles (`[s]` or `[Tab]`), filter in real time (`[/]`), and jump straight back into any session.*

![Session Explorer](assets/agym_sessions.png)

### 🔍 Session Detail Preview (`[Space]` / `[v]`)
*Toggle the split-screen preview pane to inspect the full conversation ID, owning account, metadata, and prompt body before resuming.*

![Session Detail Preview](assets/agym_session_preview.png)

### 🔀 Cross-Account Switch & Copy Modal
*Resuming another account's conversation prompts with remaining quota and lets you switch profiles or copy & continue in your active profile.*

![Cross-Account Resume Confirmation Modal](assets/agym_session_confirm.png)

</div>

---

## ⚡ Features

* 🖥️ **Interactive Ratatui TUI Dashboard**: High-performance full-screen TUI dashboard.
* 🚀 **Instant Account Switching**: Switch Antigravity accounts in <10ms without logging out.
* 💬 **Embedded Session Explorer**: Press `[s]` or `[Tab]` inside the TUI dashboard to browse and jump directly into previous Antigravity sessions (`agy --conversation <CID>`). History opens instantly with the newest 50 sessions and lazily loads 50 more as you scroll; `[/]` searches across IDs, accounts, prompt summaries, and full conversation transcripts (including continuation segments split across profiles, ranked ID match first, then metadata, user messages, and assistant/tool content), `[o]` cycles sorting (`Date`, `ID`, `Account`, `Size`, `Lines`), and cached pages refresh silently after 30 seconds.
* 📊 **Plan-Aware Quota Display**: Tracks Gemini and Claude model quota pools, hides Claude entirely when your plan does not include Claude models, and collapses the display to weekly-only when weekly quota hits `0%` (`[Gemini: X%]`, `[Gemini: 0%(W)]`, or `[Gemini: X% | Claude: Y%]`).
* ⏳ **Next Reset Countdown**: Shows both 5h and weekly reset countdowns for each visible quota pool (`Gemini 5h: 4h 20m · W: 4d 19h`, or `Gemini W: 4d 19h` when weekly hits `0%`) directly in the dashboard, marking the soonest-expiring eligible account with `★`.
* 🎯 **Auto-Select Soonest Quota**: Run `agym auto` (with `--dry-run`, `--pool gemini|claude|any`, `--min-week`, `--min-5h`, `--refresh`, or `--json`) to switch to the account whose weekly quota resets soonest with strictly `> 1%` left in both windows. In the TUI, press `[a]` to jump to it and `[o]` to toggle sorting by soonest weekly reset.
* 🤖 **Scriptable Quota CLI**: Run `agym quota --json` (with `--active`, `--account <query>`, `--refresh`, or `--cached-only`) to inspect quota limits from scripts or AI agents.
* ⚡ **Non-Blocking Background Refresh**: Press `[r]` inside TUI to fetch fresh live quota metrics asynchronously with 15s debouncing.
* ➕ **Seamless New Session Flow**: Press `[n]` inside TUI to back up your active session and log into a new account.
* 🗑️ **In-Menu Account Deletion**: Safely delete unused account profiles directly from the interactive TUI menu (`[d]`).
* 🛠️ **CLI Subcommands**: Streamlined CLI support for direct account switching (`agym <email>`), saving sessions (`agym save`), password-encrypted backup/restore (`agym export` / `agym import`), zero-password SSH sync (`agym push` / `agym pull`), Linux keyring diagnostics/repair (`agym doctor --fix`), and self-updating (`agym update`).
* 🔔 **Automatic Update Check**: Checks GitHub Releases once every 24 hours in the background with a TUI `Yes` / `No` / `Ignore (Forever)` prompt.
* 🐚 **Shell Autocompletions**: Native autocompletion support for `bash`, `zsh`, and `fish`.
* 📦 **Single Standalone Binary**: Zero runtime dependencies.
* 🍎 **Native macOS Support**: Uses the macOS Keychain and ships Apple Silicon and Intel builds.

---

## 📥 Installation

### Quick One-Liner (Pre-compiled Binary)

```bash
curl -sSL -H "Accept: application/vnd.github.v3.raw" https://api.github.com/repos/Praveensenpai/agym/contents/install.sh | bash
```

### Build from Source

```bash
git clone https://github.com/Praveensenpai/agym.git
cd agym
chmod +x install.sh
./install.sh
```

The installer selects the matching Linux x86_64, macOS Apple Silicon, or macOS Intel release asset. If a compatible asset is unavailable, it falls back to a local source build.

---

## ⚡ Shell Autocompletions Setup

`install.sh` automatically installs completions for `bash`, `zsh`, and `fish`.

If installing manually from source or via `cargo install`, generate completions for your shell:

### Bash
```bash
mkdir -p ~/.local/share/bash-completion/completions
agym completions bash > ~/.local/share/bash-completion/completions/agym
```

### Zsh
```bash
mkdir -p ~/.zsh/completion
agym completions zsh > ~/.zsh/completion/_agym
```

### Fish
```bash
mkdir -p ~/.config/fish/completions
agym completions fish > ~/.config/fish/completions/agym.fish
```

---

## 🚀 Usage

### 1. Interactive Ratatui TUI (Default)
Run `agym` with no arguments to launch the full-screen Ratatui TUI dashboard:

```bash
agym
```

#### TUI Dashboard Keybindings:
- **`j` / `k` or `↓` / `↑`**: Navigate through accounts/sessions
- **`Enter`**: Switch account / Resume session
- **`s` / `Tab`**: Switch between Accounts View and Sessions Explorer
- **`Space` / `v`**: Toggle session detail preview panel
- **`e` / `i`**: Open Export/Push or Import/Pull modal (`user@host` for zero-password SSH sync, or a file path for encrypted bundles)
- **`n`**: Log into a new account
- **`d`**: Delete selected account
- **`r`**: Refresh live quota metrics (background thread, 15s debouncing)
- **`/`**: Live search & filter (matches IDs, accounts, summaries, and full conversation transcripts; `Esc` clears active filter)
- **`o`**: Cycle sort order (Accounts: reset mode; Sessions: Date / ID / Account / Size / Lines)
- **`q` or `Esc`**: Quit TUI

### 2. Direct Account Switch
Switch to a saved account directly by name or email:

```bash
agym user@gmail.com
```

### 3. Save Current Account Session
Save your currently active Antigravity login session:

```bash
agym save
```

### 4. Export & Import Accounts (Encrypted)
Export saved account credentials into a password-encrypted bundle (Argon2id + ChaCha20-Poly1305) with `0600` permissions, excluding cache files and conversation history:

```bash
# Interactive masked password prompt (with confirmation)
agym export -o accounts.agym

# Preview without prompting or writing
agym export -o accounts.agym --dry-run

# Export a subset or overwrite an existing bundle
agym export -o alice.agym --account alice --force
```

Import an encrypted bundle on the same or another machine (idempotent by default; existing accounts with different tokens are skipped unless `--overwrite` is passed):

```bash
# Interactive masked password prompt
agym import accounts.agym

# Preview decrypted actions without writing
agym import accounts.agym --dry-run

# Replace differing existing accounts
agym import accounts.agym --overwrite
```

For scripts or SSH pipes, pass the password via `AGYM_PASSWORD`, `--password-env <VAR>`, or `--password-stdin` (passwords are never accepted as CLI arguments). Both commands also support `--json` for secret-free summaries:

```bash
AGYM_PASSWORD="secret" agym export -o - | ssh host 'AGYM_PASSWORD="secret" agym import -'
```

### 5. Zero-Password Direct SSH Sync (`push` / `pull`)
Sync accounts straight between machines using your existing SSH keys (encrypted in transit with a random ephemeral passphrase kept only in memory, zero leftover files):

```bash
# Push all saved accounts to a remote host
agym push user@host

# Pull accounts from a remote host
agym pull user@host

# Preview or overwrite differing tokens
agym push user@host --dry-run
agym pull user@host --overwrite
```

### 6. Headless Linux Keyring Health (`agym doctor`)
`agym` automatically resolves `XDG_RUNTIME_DIR`/`DBUS_SESSION_BUS_ADDRESS` and safely repairs missing or broken plaintext GNOME keyrings on Linux. Inspect or repair manually with:

```bash
agym doctor
agym doctor --fix
```

### 7. Update `agym`
Check GitHub Releases and upgrade to the latest release in place:

```bash
agym update
```

---

## 👥 Contributors

Special thanks to the open-source contributors helping improve `agym`:

* [@whereareiam](https://github.com/whereareiam) — Native macOS Keychain backend & multi-architecture release builds.

---

## 📜 License

MIT © [Praveensenpai](https://github.com/Praveensenpai)
