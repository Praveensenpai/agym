# CODEBASE.md: agym Semantic Digest

> **Notice**: This file is an AI-optimized semantic index. Do not write narrative prose. Keep token density high.

## 1. System Topology & Data Flow
```text
main.rs ──> clap CLI Parser ──┬──> [Save/Switch Account] ──> account::{store, auth, keyring} ──> OS Keyring / ~/.gemini-accounts
                              └──> [Interactive TUI]      ──┬──> ui::run_accounts_tui ──> ui::accounts ──> quota::fetch_quota_cached
                                                            └──> ui::run_sessions_tui ──> ui::sessions ──> session::scan_sessions ──> agy --conversation
```

## 2. Global Constraints & Architecture Patterns
- **Primary Language & Edition**: Rust 2021 edition
- **Architectural Paradigm**: Modular subsystem separation: `account/`, `quota.rs`, `session.rs`, `ui/`
- **Hard Constraints**: <400 lines/file, <60 lines/fn, zero production unwrap(), 0 compiler/clippy warnings.
- **Target Distribution**: Linux x86_64 and macOS arm64/x86_64 standalone binaries via GitHub Actions release (`~/.local/bin/agym`).

## 3. Module & Interface Skeleton

### `src/main.rs` (Role: cli, Lines: 82)
- **Responsibility**: Application entrypoint, CLI argument definition, dispatch to account switching, token saving, self-update, shell completion, or TUI.
- **Imports**: `crate::account::*`, `crate::update`, `anyhow::Result`, `clap::{CommandFactory, Parser, Subcommand}`, `clap_complete::{generate, Shell}`, `crate::ui`
- **Types & Enums**:
  ```rust
  struct Cli { version: Option<bool>, account: Option<String>, command: Option<Commands> }
  enum Commands { Save, Update { yes: bool }, Completions { shell: Shell } }
  ```
- **Public Functions & Signatures**:
  ```rust
  fn main() -> Result<()>
  ```
- **Consumers**: OS process execution.
- **Side Effects**: stdout/stderr output, TUI initialization, process exit.

### `src/account/auth.rs` (Role: domain/infra, Lines: 226)
- **Responsibility**: Google OAuth2 `id_token` JWT decoding, `id_token_email` metadata extraction, base64 payload parsing, tokeninfo network fallback.
- **Imports**: `base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD}`, `reqwest::blocking::Client`, `serde_json::Value`
- **Public Functions & Signatures**:
  ```rust
  pub fn extract_email_from_token_json_offline(token_json: &str) -> Option<String>
  pub fn extract_email_from_token_json(token_json: &str) -> Option<String>
  pub fn extract_email_from_jwt(id_token: &str) -> Option<String>
  pub fn decode_jwt_payload(payload_b64: &str) -> Option<Vec<u8>>
  pub fn fetch_email_from_tokeninfo(access_token: &str) -> Option<String>
  ```
- **Consumers**: `account::store`, `account::mod`
- **Side Effects**: HTTPS GET to `www.googleapis.com/oauth2/v1/tokeninfo` only when offline claims/metadata are absent.

### `src/account/keyring.rs` (Role: infra)
- **Responsibility**: Platform-native credential read/write/clear operations for the active Antigravity token.
- **`keyring.rs`**: Shared service, account, and label constants; dispatches to the target backend.
- **`keyring.rs`**: Also normalizes the `go-keyring-base64:` envelope used by Antigravity's Go keyring implementation.
- **`linux.rs`**: Uses `secret-tool` with stdin/stdout piping through Secret Service.
- **`macos.rs`**: Uses Apple's `Security.framework` API against the `gemini`/`antigravity` Keychain item.
- **Imports**: `security_framework::passwords`, `anyhow::Result`
- **Public Functions & Signatures**:
  ```rust
  pub fn get_current_keyring_token() -> Option<String>
  pub fn write_keyring_token(token_json: &str) -> bool
  pub fn clear_keyring_token() -> Result<()>
  ```
- **Consumers**: `account::store`, `account::mod`
- **Side Effects**: Spawns the platform keyring command with stdin/stdout piping where supported.

### `src/account/store.rs` + `src/account/store_tests.rs` (Role: domain/infra, Lines: 343 + 160)
- **Responsibility**: Account file persistence in `~/.gemini-accounts/`, profile symlink management in `~/.gemini-profiles/`, SQLite sync, and offline/online active account resolution.
- **Imports**: `super::auth`, `super::keyring`, `crate::quota::{clear_quota_cache, fetch_quota_cached, load_quota_cache, AccountQuotaInfo}`, `rusqlite::Connection`
- **Types & Enums**:
  ```rust
  pub struct AccountInfo { pub email: String, pub is_active: bool, pub quota: Option<AccountQuotaInfo>, pub file_path: PathBuf }
  ```
- **Public Functions & Signatures**:
  ```rust
  pub fn get_home() -> PathBuf
  pub fn get_accounts_dir() -> PathBuf
  pub fn get_profiles_dir() -> PathBuf
  pub fn get_db_path() -> PathBuf
  pub fn get_gemini_link() -> PathBuf
  pub fn save_current_account() -> Option<String>
  pub fn update_sqlite_db(email: &str) -> Result<()>
  pub fn update_gemini_profile(email: &str) -> Result<()>
  pub fn current_active_email() -> Option<String>
  pub fn current_active_email_offline() -> Option<String>
  pub fn has_active_keyring_token() -> bool
  pub fn cached_quota_in_map(cache: HashMap<String, AccountQuotaInfo>, account_prefix: &str) -> Option<AccountQuotaInfo>
  pub fn cached_quota_for_account(account_prefix: &str) -> Option<AccountQuotaInfo>
  pub fn list_account_infos_in_dir<F>(acc_dir: &Path, quota_for: F, current_email: Option<&str>) -> Vec<AccountInfo>
  pub fn list_account_infos_with_active<F>(quota_for: F, current_email: Option<&str>) -> Vec<AccountInfo>
  pub fn list_account_infos_with<F>(quota_for: F, detect_active: bool) -> Vec<AccountInfo>
  pub fn list_account_infos(no_cache: bool) -> Vec<AccountInfo>
  pub fn list_account_infos_cached() -> Vec<AccountInfo>
  pub fn email_prefix(email: &str) -> &str
  pub fn set_active_account(target: &str) -> Result<()>
  pub fn remove_account(account_name: &str) -> Result<()>
  ```
- **Consumers**: `main.rs`, `account::mod`, `ui::accounts`, `ui::sessions`, `ui::sessions::confirm`
- **Side Effects**: Filesystem reads/writes, SQLite database updates, symlink replacement.

### `src/quota.rs` + `src/quota/parse.rs` (Role: infra/domain, Lines: 340 + 313)
- **Responsibility**: Live CloudCode quota fetching via `daily-cloudcode-pa.googleapis.com` (`retrieveUserQuotaSummary`, `fetchAvailableModels`), OAuth token auto-refresh, model plan-availability detection (hides Claude pools when all Claude models are `disabled: true`; hides the 5h window when weekly quota is 0%), and local JSON disk caching (5-min TTL; legacy cache entries without `plan_checked` are treated as expired).
- **Imports**: `chrono::{DateTime, Local}`, `reqwest::blocking::Client`, `serde::{Deserialize, Serialize}`, `serde_json::Value`
- **Types & Enums**:
  ```rust
  pub struct AccountQuotaInfo {
      pub plan_type: Option<String>,
      pub gemini_week_percent: Option<u32>,
      pub gemini_window_percent: Option<u32>,
      pub gemini_percent: Option<u32>,
      pub claude_week_percent: Option<u32>,
      pub claude_window_percent: Option<u32>,
      pub claude_percent: Option<u32>,
      pub top_model_name: Option<String>,
      pub top_model_percent: Option<u32>,
      pub fetched_at: u64,
      pub is_fresh: bool,
      pub plan_checked: bool,
  }
  ```
- **Public Functions & Signatures**:
  ```rust
  impl AccountQuotaInfo {
      pub fn display_badge(&self) -> String
      pub fn has_claude_quota(&self) -> bool
      pub fn is_exhausted(&self) -> bool
      pub fn is_expired(&self) -> bool
      pub fn formatted_time(&self) -> String
  }
  pub fn get_cache_file_path() -> Option<PathBuf>
  pub fn load_quota_cache() -> HashMap<String, AccountQuotaInfo>
  pub fn save_quota_cache(cache: &HashMap<String, AccountQuotaInfo>)
  pub fn clear_quota_cache()
  pub fn fetch_quota_cached(account_key: &str, auth_path: &Path, no_cache: bool) -> Result<AccountQuotaInfo>
  ```
- **Internal (`src/quota/parse.rs`)**:
  ```rust
  fn parse_quota_summary(val: &Value, now: u64) -> Option<AccountQuotaInfo>
  fn parse_available_models(val: &Value, plan_type: Option<String>, now: u64) -> Result<AccountQuotaInfo>
  fn apply_plan_availability(info: &mut AccountQuotaInfo, models_val: Option<&Value>)
  fn claude_models_available(val: &Value) -> bool
  ```
- **Consumers**: `account::store`, `ui::accounts`, `ui::widgets`, `ui::widgets::quota`
- **Side Effects**: HTTPS POST to `daily-cloudcode-pa.googleapis.com`, disk read/write to `~/.gemini-accounts/.quota_cache.json`.

### `src/session.rs` + `src/session/import.rs` (Role: domain/infra)
- **Responsibility**: Discovers conversation sessions across brain directories and named profiles, derives owning account from path, dedupes by `(account, cid)`, strips terminal artifacts / executor errors, and sanitizes prompt summaries.
- **Imports**: `chrono::{DateTime, Local}`, `serde_json::Value`, `walkdir::WalkDir`
- **Types & Enums**:
  ```rust
  pub struct SessionInfo {
      pub cid: String,
      pub short_cid: String,
      pub datetime: String,
      pub timestamp: u64,
      pub size_bytes: u64,
      pub line_count: usize,
      pub summary: String,
      pub full_prompt: String,
      pub account: String, // profile prefix, or "default"
  }
  ```
- **Public Functions & Signatures**:
  ```rust
  pub fn format_bytes(bytes: u64) -> String
  pub fn clean_user_text(raw: &str) -> String
  pub fn account_from_path(path: &std::path::Path) -> String
  pub fn sanitize_summary(raw: &str) -> String
  pub fn scan_sessions() -> Vec<SessionInfo>
  ```
- **Consumers**: `ui::sessions`, `ui::widgets`
- **Side Effects**: Recursive directory traversal of `~/.gemini/antigravity-cli/brain`, `~/.antigravity-agent/brain`, and `~/.gemini-profiles/*/{antigravity-cli,gemini/antigravity-cli}/brain`.

### `src/session/import.rs` (Role: domain/infra, Lines: ~270)
- **Responsibility**: Copies a conversation owned by another profile into the active profile under a fresh v4 UUID: trajectory DB, brain transcript dir, annotations, and a cloned `conversation_summaries` row.
- **Public Functions**: `pub fn import_conversation(account: &str, cid: &str) -> Result<String>`
- **Side Effects**: Filesystem copy into `~/.gemini/antigravity-cli/`, SQLite inserts.

### `src/update.rs` + `src/update_tests.rs` (Role: infra/cli, Lines: 354 + 132)
- **Responsibility**: GitHub Releases latest-version lookup, semantic version comparison, 24-hour background check throttling (`.update_state.json`), and atomic binary self-replacement.
- **Imports**: `crate::account::store::get_accounts_dir`, `anyhow::{anyhow, bail, Context, Result}`, `inquire::Confirm`, `reqwest::blocking::Client`, `serde::{Deserialize, Serialize}`
- **Types & Enums**:
  ```rust
  pub struct UpdateState { pub last_checked_at: u64, pub ignored_forever: bool }
  pub struct ReleaseInfo { pub version: String, pub tag_name: String, pub download_url: String }
  ```
- **Public Functions & Signatures**:
  ```rust
  pub fn current_version() -> &'static str
  pub fn parse_semver(raw: &str) -> Option<(u64, u64, u64)>
  pub fn is_newer_version(current: &str, candidate: &str) -> bool
  pub fn fetch_latest_release() -> Result<ReleaseInfo>
  pub fn check_update_if_due() -> Option<ReleaseInfo>
  pub fn mark_ignored_forever() -> Result<()>
  pub fn perform_update(release: &ReleaseInfo) -> Result<()>
  pub fn run_update_cli(auto_yes: bool) -> Result<()>
  ```
- **Consumers**: `main.rs`, `ui::accounts`, `ui::accounts::update_modal`
- **Side Effects**: HTTPS GET to GitHub Releases API/assets, `~/.gemini-accounts/.update_state.json`, `tar` extraction, atomic `rename` over `current_exe()`.

### `src/ui/mod.rs` (Role: tui, Lines: 58)
- **Responsibility**: Crossterm raw terminal guard and TUI lifecycle switching between Accounts and Sessions views.
- **Imports**: `crossterm::{execute, terminal::*}, ratatui::backend::CrosstermBackend, ratatui::Terminal`
- **Types & Enums**:
  ```rust
  pub struct TerminalGuard { terminal: Terminal<CrosstermBackend<Stdout>> }
  ```
- **Public Functions & Signatures**:
  ```rust
  pub fn run_accounts_tui() -> Result<()>
  pub fn run_sessions_tui() -> Result<()>
  ```
- **Consumers**: `main.rs`, `ui::accounts`, `ui::sessions`
- **Side Effects**: Terminal raw mode, alternate screen buffer.

### `src/ui/accounts.rs` + `src/ui/accounts/{table,update_modal}.rs` + `src/ui/accounts_tests.rs` (Role: tui, Lines: 319 + 115 + 153 + 49)
- **Responsibility**: Interactive account switcher table, offline active status detection on cached load, background quota/tokeninfo refresh worker, 24-hour background update check with `Yes`/`No`/`Ignore (Forever)` popup, search filtering, and keybindings.
- **Consumers**: `ui::mod`, `ui::sessions`

### `src/ui/sessions.rs` (Role: tui, Lines: 326)
- **Responsibility**: Interactive session explorer table with Account column, prompt detail pane, in-TUI account-switch confirmation overlay (`confirm.rs` using `cached_quota_for_account`), and `agy --conversation <cid>` execution after `set_active_account` when the session owner differs from the active account.
- **Outcomes**: `Quit`, `SwitchToAccounts`, `ResumeSession(cid)`, `SwitchAndResume { account, cid }`.
- **Consumers**: `ui::mod`, `ui::accounts`

### `src/ui/widgets.rs` + `src/ui/widgets/quota.rs` (Role: tui/presentation, Lines: 339 + 164)
- **Responsibility**: Pure deterministic layout math, circular glyph quota progress meter formatting (omits the Claude block/divider when the account plan has no Claude quota, and omits the 5h window when weekly quota is 0%), styling constants, and unit testable widget logic.
- **Consumers**: `ui::accounts`, `ui::sessions`, `account::mod`

## 4. Execution Lifecycle Trace
1. **Startup**: `main.rs` parses CLI options via `clap`. If an account name is provided, switches account and exits.
2. **Interactive TUI**: Defaults to `ui::run_accounts_tui()`, initializing raw terminal via `TerminalGuard`.
3. **Session Exploration**: Pressing `s` transitions to `ui::run_sessions_tui()`, which scans transcripts via `session::scan_sessions()`.
4. **Resuming Session**: Pressing Enter on a session restores terminal state and executes `agy --conversation <cid>`.
5. **Auto-Retry Layer**: Managed externally via `agy-retry` wrapper binary (`~/.local/bin/agy-retry`), catching network errors and resuming unattended sessions.

## 5. Verification Commands
```bash
# Build
cargo build --release

# Test
cargo test

# Lint & Format
cargo clippy -- -D warnings
cargo fmt --check
```

## 6. Recent Iteration Changes
- **2026-12-22**: Hide the 5h quota window when weekly quota reaches `0%` (`v0.0.15`). `append_model_quota_spans()` and `format_model_badge()` now render only `W: 0%` for blocked models, and `is_exhausted()` treats a zero weekly bucket as exhausted even when the 5h bucket still has capacity.
- **2026-12-22**: Hide Claude quota when not included in the account plan (`v0.0.14`). `fetch_quota_live()` now consults `fetchAvailableModels` and clears Claude quota fields when every Claude model is marked `disabled: true` (e.g. `Paid plan` / `Claude Opus 5.5`, `Claude Sonnet 5.5`). `format_quota_cell_line()` and `display_badge()` omit Claude entirely unless quota data exists; `plan_checked` invalidates legacy caches; quota parsing extracted to `src/quota/parse.rs`.
- **2026-12-16**: Added `agym update` (`-y`/`--yes`) CLI self-updater and 24-hour background TUI update check (`src/update.rs`, `src/ui/accounts/update_modal.rs`) with `Yes` / `No` / `Ignore (Forever)` popup persisted in `~/.gemini-accounts/.update_state.json`. Also fixed all accounts appearing as `INACTIVE` / `Active: None` when the 5-minute quota cache is fresh (`v0.0.13`): `list_account_infos_cached()` now detects active status offline via `current_active_email_offline()` + `id_token_email` metadata, `AccountsApp::new()` triggers fallback refresh if a keyring token is present without a matched active profile, and `sessions/confirm.rs` reads `cached_quota_for_account()` directly. Added CI `fmt`/`clippy`/`test` gates to `.github/workflows/release.yml`.
- **2026-10-05**: Fixed cross-account "Copy & continue" so `agy` actually resumes the imported conversation. Root cause: the cloned `conversation_summaries.raw_summary` protobuf still embedded the source CID, so `agy` followed it into a non-existent conversation and opened an empty shell. `import_conversation` now rewrites three identities to the new CID: `trajectory_meta.cascade_id`, `raw_summary` embedded bytes, and the `jetbox_summaries_proto.pb` record. Verified end-to-end against foreign `ptandel755` conversations (312-step and 33-step), both loading full history.
- **2026-10-05**: Added cross-account "Copy & continue". The Session Explorer resume overlay now offers three colored buttons (`Switch` / `Copy & continue` / `Cancel`); Copy imports the conversation into the active profile under a new CID (`import_conversation`), then resumes it. Split `session.rs`->`session/import.rs`, `ui/sessions.rs`->`ui/sessions/{confirm,table}.rs`, `ui/widgets.rs`->`ui/widgets/quota.rs` to honor the <400-line rule.
- **2026-10-05**: Replaced the typed `[y/N]` switch prompt with colored, keyboard-navigable Yes/No buttons in the Session Explorer overlay. `Yes` (green) is focused by default; `←/→`/`Tab` toggles focus, `Enter` activates the focused button, `y`/`n`/`Esc` remain shortcuts. Added `ConfirmState`, `format_resume_buttons()`, and `BUTTON_YES_LABEL`/`BUTTON_NO_LABEL`.
- **2026-10-05**: Session Explorer now shows the owning account per conversation and warns before resuming a session from a different account. Added `SessionInfo.account`, `account_from_path()`, `(account, cid)` dedupe, an in-TUI `[y/N]` switch overlay with remaining-quota display, and `SessionsOutcome::SwitchAndResume` (auto `set_active_account` before `agy`).
- **2026-09-26**: Updated project description across GitHub metadata, Cargo.toml, README.md, and CLI help to `"Instant multi-account switcher for Antigravity CLI (agy)"` and released `v0.0.7`.
- **2026-09-28**: Added modular Linux/macOS keyring backends (`Security.framework` Keychain & Secret Service), native macOS Apple Silicon and Intel release assets, architecture-aware installer, patched cross-target dead-code guards, and released `v0.0.8`.
- **2026-09-26**: Aligned quota metrics vertical divider (`TARGET_MODEL_BLOCK_WIDTH = 31`) and right-aligned percentage meters (`{:>3}%`) across multi-window and single-window tiers (`v0.0.6`). Re-captured high-resolution showcase screenshot (`assets/agym_dashboard.png`) with continuous Gaussian privacy blur.
- **2026-09-26**: Generated and integrated high-resolution showcase screenshot (`assets/agym_dashboard.png`) into `README.md` with anti-deblur feathered Gaussian privacy blur.
- **2026-09-21**: Resolved inaccurate quota metrics by switching CloudCode PA endpoints from `cloudcode-pa.googleapis.com` to `daily-cloudcode-pa.googleapis.com` matching Antigravity CLI live tracking, and added percentage clamping to prevent out-of-bounds metrics.
- **2026-09-16**: Added `is_noise_line` in `session.rs` to filter `⚠ agent executor error:`, `Error: The stream was interrupted`, and related network error banners from session titles and prompt previews. Added unit tests and created AI-first `CODEBASE.md`.
