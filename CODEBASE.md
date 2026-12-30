# CODEBASE.md: agym Semantic Digest

> **Notice**: AI-optimized semantic index. Do not write narrative prose. Keep token density high.

## 1. System Topology & Data Flow
```text
Entrypoint ──> CLI/Parser ──> Domain Logic ──> Infra/IO
```

## 2. Global Constraints & Architecture Patterns
- **Primary Language**: Rust 2021 edition
- **Architectural Paradigm**: Role-based (domain/, infra/, api/cli/, tui/)
- **Hard Constraints**: <400 lines/file, <60 lines/fn, zero production unwrap(), 0 warnings.
- **Target Distribution**: Linux x86_64 standalone binary

## 3. Module & Interface Skeleton

### `src/account/auth.rs` (Role: general, Lines: 226)
- **Responsibility**: Core general logic in src/account/auth.rs
- **Imports**: use base64 :: engine :: general_purpose :: { STANDARD , URL_SAFE_NO_PAD } , use base64 :: Engine , use std :: time :: Duration 
- **Public Functions & Signatures**:
  ```rust
  fn extract_email_from_token_json_offline (token_json : & str) -> Option < String >
  fn extract_email_from_token_json (token_json : & str) -> Option < String >
  fn extract_email_from_jwt (id_token : & str) -> Option < String >
  fn decode_jwt_payload (payload_b64 : & str) -> Option < Vec < u8 > >
  fn fetch_email_from_tokeninfo (access_token : & str) -> Option < String >
  ```

### `src/account/keyring/linux.rs` (Role: general, Lines: 278)
- **Responsibility**: Core general logic in src/account/keyring/linux.rs
- **Imports**: use super :: { normalize_keyring_secret , KEYRING_SERVICE_KEY , KEYRING_SERVICE_VAL , KEYRING_USER_KEY , KEYRING_USER_VAL , } , use anyhow :: { bail , Result } , use std :: io :: Write , use std :: path :: Path , use std :: process :: { Command , Stdio } , use zeroize :: Zeroizing , pub use doctor :: { run_doctor_cli , DoctorArgs } 
- **Public Functions & Signatures**:
  ```rust
  fn get_current_keyring_token () -> Option < String >
  fn write_keyring_token (token_json : & str) -> bool
  fn clear_keyring_token () -> Result < () >
  ```

### `src/account/keyring/linux_doctor.rs` (Role: general, Lines: 352)
- **Responsibility**: Core general logic in src/account/keyring/linux_doctor.rs
- **Imports**: pub use super :: probe :: is_missing_login_collection_error , use super :: probe :: { configured_keyring_name , default_keyring_path , has_persistent_collection , inspect_keyring_file , keyrings_dir , KeyringFileStatus , } , use super :: { apply_resolved_dbus_env , current_uid , resolve_dbus_env_for , KEYRING_TOOL_BIN } , use crate :: account :: store :: get_home , use anyhow :: { bail , Context , Result } , use clap :: Args , use colored :: Colorize , use serde :: Serialize , use std :: fs :: { self , OpenOptions } , use std :: io :: Write , use std :: os :: unix :: fs :: { OpenOptionsExt , PermissionsExt } , use std :: path :: { Path , PathBuf } , use std :: process :: Command , use std :: time :: { Duration , SystemTime , UNIX_EPOCH } 
- **Types & Enums**:
  ```rust
  pub struct DoctorArgs
  pub struct DoctorCheck
  pub struct DoctorReport
  ```
- **Public Functions & Signatures**:
  ```rust
  fn run_doctor (fix : bool) -> DoctorReport
  fn run_doctor_cli (args : & DoctorArgs) -> Result < () >
  ```

### `src/account/keyring/linux_doctor_tests.rs` (Role: general, Lines: 50)
- **Responsibility**: Core general logic in src/account/keyring/linux_doctor_tests.rs
- **Imports**: use super :: super :: probe :: { inspect_keyring_bytes , KeyringFileStatus } , use super :: * 

### `src/account/keyring/linux_probe.rs` (Role: general, Lines: 92)
- **Responsibility**: Core general logic in src/account/keyring/linux_probe.rs
- **Imports**: use crate :: account :: store :: get_home , use std :: fs , use std :: path :: PathBuf 
- **Types & Enums**:
  ```rust
  pub enum KeyringFileStatus
  ```
- **Public Functions & Signatures**:
  ```rust
  fn is_missing_login_collection_error (stderr : & str) -> bool
  fn has_persistent_collection (tree_output : & str) -> bool
  fn inspect_keyring_bytes (bytes : & [u8]) -> KeyringFileStatus
  ```

### `src/account/keyring/macos.rs` (Role: general, Lines: 87)
- **Responsibility**: Core general logic in src/account/keyring/macos.rs
- **Imports**: use super :: { encode_keyring_secret , normalize_keyring_secret , KEYRING_LABEL , KEYRING_SERVICE_VAL , KEYRING_USER_VAL , } , use anyhow :: Result , use clap :: Args , use security_framework :: passwords :: { generic_password , set_generic_password_options , PasswordOptions , } 
- **Types & Enums**:
  ```rust
  pub struct DoctorArgs
  ```
- **Public Functions & Signatures**:
  ```rust
  fn run_doctor_cli (args : & DoctorArgs) -> Result < () >
  fn get_current_keyring_token () -> Option < String >
  fn write_keyring_token (token_json : & str) -> bool
  fn clear_keyring_token () -> Result < () >
  ```

### `src/account/keyring.rs` (Role: general, Lines: 91)
- **Responsibility**: Core general logic in src/account/keyring.rs
- **Imports**: use base64 :: engine :: general_purpose :: STANDARD , use base64 :: Engine , # [cfg (target_os = "macos")] pub use macos :: * , # [cfg (target_os = "linux")] pub use linux :: * 

### `src/account/select.rs` (Role: general, Lines: 345)
- **Responsibility**: Core general logic in src/account/select.rs
- **Imports**: use super :: { list_account_infos , list_account_infos_cached , set_active_account , AccountInfo } , use crate :: quota :: { format_reset_countdown , AccountQuotaInfo } , use anyhow :: { bail , Result } , use chrono :: { DateTime , Utc } , use clap :: { Args , ValueEnum } , use colored :: Colorize , use serde :: Serialize 
- **Types & Enums**:
  ```rust
  pub enum PoolSelector
  pub struct SelectCriteria
  pub struct AutoArgs
  pub struct SelectedAccount
  pub enum SortMode
  ```
- **Public Functions & Signatures**:
  ```rust
  fn toggle (self) -> Self
  fn label (self) -> & 'static str
  fn rank_eligible_accounts (accounts : & [AccountInfo] , criteria : & SelectCriteria , now : DateTime < Utc > ,) -> Vec < SelectedAccount >
  fn select_best_account (accounts : & [AccountInfo] , criteria : & SelectCriteria , now : DateTime < Utc > ,) -> Option < SelectedAccount >
  fn sort_accounts (accounts : & mut [AccountInfo] , mode : SortMode)
  fn run_auto_cli (args : & AutoArgs) -> Result < () >
  ```

### `src/account/select_tests.rs` (Role: general, Lines: 148)
- **Responsibility**: Core general logic in src/account/select_tests.rs
- **Imports**: use super :: * , use std :: path :: PathBuf 

### `src/account/store.rs` (Role: general, Lines: 339)
- **Responsibility**: Core general logic in src/account/store.rs
- **Imports**: use super :: auth :: { extract_email_from_token_json , extract_email_from_token_json_offline } , use super :: keyring :: { get_current_keyring_token , write_keyring_token } , use crate :: quota :: { clear_quota_cache , fetch_quota_cached , load_quota_cache , AccountQuotaInfo } , use anyhow :: { anyhow , bail , Result } , use colored :: Colorize , use rusqlite :: Connection , use std :: collections :: HashMap , use std :: fs :: { self , File } , use std :: io :: Write , use std :: os :: unix :: fs as unix_fs , use std :: path :: { Path , PathBuf } 
- **Types & Enums**:
  ```rust
  pub struct AccountInfo
  ```
- **Public Functions & Signatures**:
  ```rust
  fn get_home () -> PathBuf
  fn get_accounts_dir () -> PathBuf
  fn get_profiles_dir () -> PathBuf
  fn get_db_path () -> PathBuf
  fn get_gemini_link () -> PathBuf
  fn current_active_email () -> Option < String >
  fn current_active_email_offline () -> Option < String >
  fn has_active_keyring_token () -> bool
  fn cached_quota_in_map (cache : HashMap < String , AccountQuotaInfo > , account_prefix : & str ,) -> Option < AccountQuotaInfo >
  fn cached_quota_for_account (account_prefix : & str) -> Option < AccountQuotaInfo >
  fn email_prefix (email : & str) -> & str
  fn save_current_account () -> Option < String >
  fn update_sqlite_db (email : & str) -> Result < () >
  fn update_gemini_profile (email : & str) -> Result < () >
  fn list_account_infos_in_dir < F > (acc_dir : & Path , mut quota_for : F , current_email : Option < & str > ,) -> Vec < AccountInfo > where F : FnMut (& str , & PathBuf) -> Option < AccountQuotaInfo > ,
  fn list_account_infos_with_active < F > (quota_for : F , current_email : Option < & str > ,) -> Vec < AccountInfo > where F : FnMut (& str , & PathBuf) -> Option < AccountQuotaInfo > ,
  fn list_account_infos_with < F > (quota_for : F , detect_active : bool) -> Vec < AccountInfo > where F : FnMut (& str , & PathBuf) -> Option < AccountQuotaInfo > ,
  fn list_account_infos (no_cache : bool) -> Vec < AccountInfo >
  fn list_account_infos_cached () -> Vec < AccountInfo >
  fn set_active_account (target : & str) -> Result < () >
  fn remove_account (account_name : & str) -> Result < () >
  ```

### `src/account/store_tests.rs` (Role: general, Lines: 141)
- **Responsibility**: Core general logic in src/account/store_tests.rs
- **Imports**: use super :: * , use std :: time :: { SystemTime , UNIX_EPOCH } 

### `src/account/transfer/cli.rs` (Role: cli, Lines: 262)
- **Responsibility**: Core cli logic in src/account/transfer/cli.rs
- **Imports**: use super :: crypto :: { decrypt_payload , encrypt_payload , resolve_password } , use super :: { apply_import_bundle , atomic_write_private , collect_accounts_for_export , AccountBundle , ExportFilter , ImportAccountOutcome , ImportCounts , BUNDLE_VERSION , } , use crate :: account :: store :: { current_active_email , current_active_email_offline , get_accounts_dir , save_current_account , } , use crate :: quota :: clear_quota_cache , use anyhow :: { bail , Context , Result } , use chrono :: Utc , use clap :: Args , use colored :: Colorize , use serde :: Serialize , use std :: fs , use std :: io :: { self , Read } , use std :: path :: Path , use zeroize :: Zeroizing 
- **Types & Enums**:
  ```rust
  pub struct ExportArgs
  pub struct ImportArgs
  pub struct ImportReport
  pub struct ExportReport
  ```
- **Public Functions & Signatures**:
  ```rust
  fn run_export_cli (args : & ExportArgs) -> Result < () >
  fn run_import_cli (args : & ImportArgs) -> Result < () >
  ```

### `src/account/transfer/crypto.rs` (Role: general, Lines: 359)
- **Responsibility**: Core general logic in src/account/transfer/crypto.rs
- **Imports**: use anyhow :: { anyhow , bail , Context , Result } , use argon2 :: { Algorithm , Argon2 , Params , Version } , use base64 :: engine :: general_purpose :: STANDARD , use base64 :: Engine , use chacha20poly1305 :: aead :: { Aead , KeyInit , Payload } , use chacha20poly1305 :: { ChaCha20Poly1305 , Nonce } , use inquire :: { Password , PasswordDisplayMode } , use serde :: { Deserialize , Serialize } , use std :: io :: { self , IsTerminal , Read } , use zeroize :: Zeroizing 
- **Types & Enums**:
  ```rust
  pub struct KdfConfig
  pub struct EncryptedEnvelope
  ```
- **Public Functions & Signatures**:
  ```rust
  fn encrypt_payload (plaintext : & [u8] , password : & str) -> Result < String >
  fn encrypt_payload_with_config (plaintext : & [u8] , password : & str , cfg : KdfConfig ,) -> Result < String >
  fn decrypt_payload (envelope_json : & str , password : & str) -> Result < Zeroizing < Vec < u8 > > >
  fn resolve_password (password_env : Option < & str > , password_stdin : bool , confirm : bool ,) -> Result < Zeroizing < String > >
  ```

### `src/account/transfer/sync.rs` (Role: general, Lines: 345)
- **Responsibility**: Core general logic in src/account/transfer/sync.rs
- **Imports**: use super :: cli :: { print_import_human , resolve_active_email_for_export , ExportReport , ImportReport } , use super :: crypto :: { decrypt_payload , encrypt_payload , random_bytes } , use super :: { apply_import_bundle , collect_accounts_for_export , AccountBundle , ExportFilter , BUNDLE_VERSION , } , use crate :: account :: store :: get_accounts_dir , use crate :: quota :: clear_quota_cache , use anyhow :: { anyhow , bail , Context , Result } , use base64 :: engine :: general_purpose :: STANDARD , use base64 :: Engine , use chrono :: Utc , use clap :: Args , use colored :: Colorize , use std :: io :: Write , use std :: process :: { Command , Output , Stdio } , use zeroize :: Zeroizing 
- **Types & Enums**:
  ```rust
  pub struct SyncArgs
  ```
- **Public Functions & Signatures**:
  ```rust
  fn simple (target : String) -> Self
  fn validate_ssh_target (target : & str) -> Result < () >
  fn validate_remote_bin (bin : & str) -> Result < () >
  fn run_push (args : & SyncArgs) -> Result < String >
  fn run_pull (args : & SyncArgs) -> Result < String >
  fn run_push_cli (args : & SyncArgs) -> Result < () >
  fn run_pull_cli (args : & SyncArgs) -> Result < () >
  ```

### `src/account/transfer/sync_tests.rs` (Role: general, Lines: 57)
- **Responsibility**: Core general logic in src/account/transfer/sync_tests.rs
- **Imports**: use super :: * 

### `src/account/transfer/tests.rs` (Role: general, Lines: 236)
- **Responsibility**: Core general logic in src/account/transfer/tests.rs
- **Imports**: use super :: crypto :: { decrypt_payload , encrypt_payload_with_config , KdfConfig , CIPHER_ALGORITHM , ENCRYPTED_FORMAT , ENCRYPTED_VERSION , KDF_ALGORITHM , } , use super :: * , use serde_json :: json , use std :: os :: unix :: fs :: PermissionsExt , use std :: path :: PathBuf , use std :: time :: { SystemTime , UNIX_EPOCH } 

### `src/account/transfer.rs` (Role: general, Lines: 281)
- **Responsibility**: Core general logic in src/account/transfer.rs
- **Imports**: pub use cli :: { run_export_cli , run_import_cli , ExportArgs , ImportArgs } , pub use sync :: { run_pull , run_pull_cli , run_push , run_push_cli , SyncArgs } , use super :: store :: JSON_EXTENSION , use anyhow :: { bail , Context , Result } , use crypto :: random_bytes , use serde :: { Deserialize , Serialize } , use serde_json :: Value , use std :: collections :: HashSet , use std :: fs :: { self , OpenOptions } , use std :: io :: Write , use std :: os :: unix :: fs :: OpenOptionsExt , use std :: path :: Path , use zeroize :: Zeroizing 
- **Types & Enums**:
  ```rust
  pub struct ExportedAccount
  pub struct AccountBundle
  pub enum ImportAction
  pub struct ImportAccountOutcome
  pub struct ImportCounts
  pub struct ExportFilter
  ```
- **Public Functions & Signatures**:
  ```rust
  fn validate_account_email (email : & str) -> Result < () >
  fn collect_accounts_for_export (acc_dir : & Path , filter : & ExportFilter < '_ > ,) -> Result < Vec < ExportedAccount > >
  fn validate_bundle (bundle : & AccountBundle) -> Result < () >
  fn atomic_write_private (target : & Path , bytes : & [u8]) -> Result < () >
  fn apply_import_bundle (bundle : & AccountBundle , acc_dir : & Path , overwrite : bool , dry_run : bool ,) -> Result < (ImportCounts , Vec < ImportAccountOutcome >) >
  ```

### `src/account.rs` (Role: general, Lines: 153)
- **Responsibility**: Core general logic in src/account.rs
- **Imports**: pub use keyring :: clear_keyring_token , pub use store :: { cached_quota_for_account , current_active_email , email_prefix , has_active_keyring_token , list_account_infos , list_account_infos_cached , remove_account , save_current_account , set_active_account , AccountInfo , } , use anyhow :: Result , use colored :: Colorize , use inquire :: Select 
- **Public Functions & Signatures**:
  ```rust
  fn list_all_accounts (no_cache : bool) -> Result < () >
  fn interactive_remove_account () -> Result < () >
  fn prepare_new_session () -> Result < () >
  ```

### `src/main.rs` (Role: general, Lines: 103)
- **Responsibility**: Core general logic in src/main.rs
- **Imports**: use account :: * , use anyhow :: Result , use clap :: { CommandFactory , Parser , Subcommand } , use clap_complete :: { generate , Shell } , use colored :: Colorize , use std :: io 

### `src/quota/cli.rs` (Role: cli, Lines: 276)
- **Responsibility**: Core cli logic in src/quota/cli.rs
- **Imports**: use super :: AccountQuotaInfo , use crate :: account :: { list_account_infos , list_account_infos_cached , AccountInfo } , use anyhow :: { bail , Result } , use clap :: Args , use serde :: Serialize 
- **Types & Enums**:
  ```rust
  pub struct QuotaArgs
  pub struct PoolQuotaReport
  pub struct AccountQuotaReport
  ```
- **Public Functions & Signatures**:
  ```rust
  fn build_quota_report (acc : & AccountInfo) -> AccountQuotaReport
  fn filter_accounts (accounts : Vec < AccountInfo > , account_query : Option < & str > , active_only : bool ,) -> Result < Vec < AccountInfo > >
  fn run_quota_cli (args : & QuotaArgs) -> Result < () >
  ```

### `src/quota/client.rs` (Role: cli, Lines: 165)
- **Responsibility**: Core cli logic in src/quota/client.rs
- **Imports**: use super :: parse :: { apply_plan_availability , parse_available_models , parse_quota_summary } , use super :: AccountQuotaInfo , use anyhow :: { anyhow , Result } , use reqwest :: blocking :: Client , use serde_json :: Value , use std :: fs , use std :: path :: Path , use std :: time :: { Duration , SystemTime , UNIX_EPOCH } 

### `src/quota/parse.rs` (Role: general, Lines: 370)
- **Responsibility**: Core general logic in src/quota/parse.rs
- **Imports**: use super :: AccountQuotaInfo , use anyhow :: { anyhow , Result } , use serde_json :: Value 

### `src/quota.rs` (Role: general, Lines: 320)
- **Responsibility**: Core general logic in src/quota.rs
- **Imports**: use anyhow :: Result , use chrono :: { DateTime , Local } , use serde :: { Deserialize , Serialize } , use std :: collections :: HashMap , use std :: fs , use std :: path :: { Path , PathBuf } , use std :: time :: { SystemTime , UNIX_EPOCH } , use client :: fetch_quota_live 
- **Types & Enums**:
  ```rust
  pub struct AccountQuotaInfo
  ```
- **Public Functions & Signatures**:
  ```rust
  fn format_reset_countdown (reset_iso : & str) -> String
  fn gemini_reset_countdown (& self) -> Option < (String , & 'static str) >
  fn claude_reset_countdown (& self) -> Option < (String , & 'static str) >
  fn format_next_reset (quota : Option < & AccountQuotaInfo >) -> String
  fn display_badge (& self) -> String
  fn has_claude_quota (& self) -> bool
  fn is_exhausted (& self) -> bool
  fn is_expired (& self) -> bool
  fn formatted_time (& self) -> String
  fn get_cache_file_path () -> Option < PathBuf >
  fn load_quota_cache () -> HashMap < String , AccountQuotaInfo >
  fn save_quota_cache (cache : & HashMap < String , AccountQuotaInfo >)
  fn clear_quota_cache ()
  fn fetch_quota_cached (account_key : & str , auth_path : & Path , no_cache : bool ,) -> Result < AccountQuotaInfo >
  ```

### `src/quota_tests.rs` (Role: general, Lines: 84)
- **Responsibility**: Core general logic in src/quota_tests.rs
- **Imports**: use super :: * 

### `src/session/import.rs` (Role: general, Lines: 317)
- **Responsibility**: Core general logic in src/session/import.rs
- **Imports**: use anyhow :: { Context , Result } , use rusqlite :: Connection , use std :: fs , use std :: path :: { Path , PathBuf } 
- **Public Functions & Signatures**:
  ```rust
  fn import_conversation (account : & str , cid : & str) -> Result < String >
  ```

### `src/session/import_tests.rs` (Role: general, Lines: 238)
- **Responsibility**: Core general logic in src/session/import_tests.rs
- **Imports**: use super :: * , use rusqlite :: Connection , # [cfg (unix)] use std :: os :: unix :: net :: UnixListener 

### `src/session/scan.rs` (Role: general, Lines: 396)
- **Responsibility**: Core general logic in src/session/scan.rs
- **Imports**: use super :: search :: { search_entries , MatchTier } , use super :: { account_from_path , clean_user_text , sanitize_summary , SessionInfo } , use chrono :: { DateTime , Local } , use serde_json :: Value , use std :: collections :: HashMap , use std :: fs , use std :: io :: { BufRead , BufReader } , use std :: os :: unix :: fs :: MetadataExt , use std :: path :: { Path , PathBuf } , use std :: sync :: atomic :: AtomicU64 , use std :: time :: UNIX_EPOCH 
- **Types & Enums**:
  ```rust
  pub struct SessionIndex
  ```
- **Public Functions & Signatures**:
  ```rust
  fn len (& self) -> usize
  fn load_range (& self , start : usize , count : usize) -> (usize , Vec < SessionInfo >)
  fn search_transcripts (& self , query : & str , cancel_gen : & AtomicU64 , generation : u64 ,) -> HashMap < String , MatchTier >
  fn discover_sessions () -> SessionIndex
  ```

### `src/session/scan_tests.rs` (Role: general, Lines: 209)
- **Responsibility**: Core general logic in src/session/scan_tests.rs
- **Imports**: use super :: * 

### `src/session/search.rs` (Role: general, Lines: 394)
- **Responsibility**: Core general logic in src/session/search.rs
- **Imports**: use super :: scan :: { worker_count , TranscriptEntry } , use super :: SessionInfo , use serde_json :: Value , use std :: cmp :: Ordering , use std :: collections :: HashMap , use std :: fs :: File , use std :: io :: { BufRead , BufReader } , use std :: path :: Path , use std :: sync :: atomic :: { AtomicU64 , Ordering as AtomicOrdering } 
- **Types & Enums**:
  ```rust
  pub enum MatchTier
  pub enum SessionSortMode
  pub struct RankInput
  ```
- **Public Functions & Signatures**:
  ```rust
  fn next (self) -> Self
  fn label (self) -> & 'static str
  fn compare (self , a : & SessionInfo , b : & SessionInfo) -> Ordering
  fn rank_session_indices (sessions : & [SessionInfo] , input : & RankInput < '_ >) -> Vec < usize >
  ```

### `src/session/search_tests.rs` (Role: general, Lines: 194)
- **Responsibility**: Core general logic in src/session/search_tests.rs
- **Imports**: use super :: * , use std :: fs , use std :: path :: PathBuf , use std :: time :: { SystemTime , UNIX_EPOCH } 

### `src/session/store.rs` (Role: general, Lines: 227)
- **Responsibility**: Core general logic in src/session/store.rs
- **Imports**: use super :: scan :: SessionIndex , use super :: search :: MatchTier , use super :: SessionInfo , use std :: collections :: HashMap , use std :: sync :: atomic :: AtomicU64 , use std :: sync :: Arc , use std :: time :: { Duration , Instant } 
- **Types & Enums**:
  ```rust
  pub struct SessionStore
  pub struct PageRequest
  pub struct PageResult
  pub struct SearchRequest
  pub struct SearchResult
  ```
- **Public Functions & Signatures**:
  ```rust
  fn load_with_limit (min_entries : usize) -> Self
  fn loaded_entry_count (& self) -> usize
  fn sessions (& self) -> & [SessionInfo]
  fn has_more (& self) -> bool
  fn is_stale (& self) -> bool
  fn next_page_request (& self) -> Option < PageRequest >
  fn load_all_request (& self) -> Option < PageRequest >
  fn search_request (& self , query : & str , generation : u64 , cancel_gen : Arc < AtomicU64 > ,) -> SearchRequest
  fn apply_page (& mut self , result : PageResult)
  fn load (self) -> PageResult
  fn run (self) -> SearchResult
  ```

### `src/session.rs` (Role: general, Lines: 174)
- **Responsibility**: Core general logic in src/session.rs
- **Imports**: pub use import :: import_conversation , pub use search :: { rank_session_indices , MatchTier , RankInput , SessionSortMode } , pub use store :: { PageRequest , PageResult , SearchResult , SessionStore } 
- **Types & Enums**:
  ```rust
  pub struct SessionInfo
  ```
- **Public Functions & Signatures**:
  ```rust
  fn format_bytes (bytes : u64) -> String
  fn clean_user_text (raw : & str) -> String
  fn account_from_path (path : & std :: path :: Path) -> String
  fn sanitize_summary (raw : & str) -> String
  ```

### `src/ui/accounts/runner.rs` (Role: tui, Lines: 41)
- **Responsibility**: Core tui logic in src/ui/accounts/runner.rs
- **Imports**: use super :: { AccountsApp , AccountsOutcome } , use crate :: ui :: widgets :: { filter_account_indices , EVENT_POLL_TIMEOUT } , use crate :: ui :: TerminalGuard , use anyhow :: Result , use crossterm :: event :: { self , Event } 

### `src/ui/accounts/table.rs` (Role: tui, Lines: 147)
- **Responsibility**: Core tui logic in src/ui/accounts/table.rs
- **Imports**: use super :: transfer_modal :: HELP_ACCOUNTS_TRANSFER , use super :: AccountsApp , use crate :: ui :: widgets :: { account_status_label , format_accounts_header , format_quota_cell_line , style_dimmed , style_header , style_selected , style_warning , HELP_ACCOUNTS_DEFAULT , HELP_ACCOUNTS_REFRESHING , HELP_ACCOUNTS_UPDATE , } , use ratatui :: { layout :: { Constraint , Direction , Layout } , widgets :: { Block , Borders , Cell , Paragraph , Row , Table } , Frame , } , use std :: time :: Instant 
- **Public Functions & Signatures**:
  ```rust
  fn render_accounts_layout (app : & mut AccountsApp , frame : & mut Frame , filtered_indices : & [usize] ,)
  ```

### `src/ui/accounts/transfer_modal.rs` (Role: tui, Lines: 236)
- **Responsibility**: Core tui logic in src/ui/accounts/transfer_modal.rs
- **Imports**: use super :: AccountsOutcome , use crate :: ui :: widgets :: { centered_rect , style_dimmed , style_header , style_warning } , use crossterm :: event :: { KeyCode , KeyEvent , KeyModifiers } , use ratatui :: { layout :: { Constraint , Direction , Layout } , widgets :: { Block , Borders , Clear , Paragraph , Wrap } , Frame , } 
- **Types & Enums**:
  ```rust
  pub enum TransferMode
  pub struct TransferModalState
  pub enum TransferModalAction
  ```
- **Public Functions & Signatures**:
  ```rust
  fn title (self) -> & 'static str
  fn new (mode : TransferMode) -> Self
  fn parse_ssh_target (raw : & str) -> Option < & str >
  fn handle_transfer_key (modal : & mut TransferModalState , key : KeyEvent ,) -> Option < TransferModalAction >
  fn render_transfer_overlay (frame : & mut Frame , modal : & TransferModalState)
  ```

### `src/ui/accounts/update_modal.rs` (Role: tui, Lines: 177)
- **Responsibility**: Core tui logic in src/ui/accounts/update_modal.rs
- **Imports**: use super :: AccountsOutcome , use crate :: ui :: widgets :: { centered_rect , cycle_button_focus , format_three_button_bar , style_warning , } , use crate :: update :: { current_version , mark_ignored_forever , ReleaseInfo } , use crossterm :: event :: { KeyCode , KeyEvent } , use ratatui :: { layout :: { Alignment , Constraint , Direction , Layout } , style :: Color , widgets :: { Block , Borders , Clear , Paragraph , Wrap } , Frame , } 
- **Types & Enums**:
  ```rust
  pub struct UpdateModalState
  pub enum UpdateModalAction
  ```
- **Public Functions & Signatures**:
  ```rust
  fn handle_update_key (modal : & mut UpdateModalState , key : KeyEvent) -> Option < UpdateModalAction >
  fn render_update_overlay (frame : & mut Frame , modal : & UpdateModalState)
  ```

### `src/ui/accounts.rs` (Role: tui, Lines: 375)
- **Responsibility**: Core tui logic in src/ui/accounts.rs
- **Imports**: use crate :: account :: select :: { select_best_account , sort_accounts , SelectCriteria , SortMode } , use crate :: account :: { has_active_keyring_token , list_account_infos , list_account_infos_cached , AccountInfo , } , use crate :: ui :: widgets :: { format_refresh_cooldown , next_index , prev_index , COOLDOWN_DISPLAY_DURATION , HELP_ACCOUNTS_ALREADY_RUNNING , REFRESH_COOLDOWN , REFRESH_COOLDOWN_SECS , } , use crate :: update :: { check_update_if_due , ReleaseInfo } , use crossterm :: event :: { KeyCode , KeyEvent , KeyModifiers } , use ratatui :: { widgets :: TableState , Frame } , pub (super) use runner :: run_accounts_tui , use std :: sync :: mpsc :: { channel , Receiver , Sender } , use std :: time :: { Duration , Instant } , use table :: render_accounts_layout , pub (super) use transfer_modal :: parse_ssh_target , use transfer_modal :: { render_transfer_overlay , resolve_transfer_outcome , TransferModalState , TransferMode , } , use update_modal :: { render_update_overlay , resolve_update_outcome , UpdateModalState } 
- **Types & Enums**:
  ```rust
  pub enum AccountsOutcome
  pub struct AccountsApp
  ```
- **Public Functions & Signatures**:
  ```rust
  fn new () -> Self
  fn set_status_msg (& mut self , msg : String)
  fn reload_cached (& mut self)
  fn poll_updates (& mut self)
  fn request_refresh (& mut self)
  fn handle_key (& mut self , key : KeyEvent , filtered_indices : & [usize] ,) -> Option < AccountsOutcome >
  fn render (& mut self , frame : & mut Frame , filtered_indices : & [usize])
  ```

### `src/ui/accounts_tests.rs` (Role: tui, Lines: 54)
- **Responsibility**: Core tui logic in src/ui/accounts_tests.rs
- **Imports**: use super :: should_refresh_accounts , use crate :: account :: AccountInfo , use crate :: quota :: AccountQuotaInfo , use std :: path :: PathBuf , use std :: time :: { SystemTime , UNIX_EPOCH } 

### `src/ui/run.rs` (Role: tui, Lines: 154)
- **Responsibility**: Core tui logic in src/ui/run.rs
- **Imports**: use super :: accounts :: { parse_ssh_target , run_accounts_tui , AccountsApp , AccountsOutcome } , use super :: sessions :: { copy_and_resume , launch_agy_conversation , run_sessions_tui , SessionsApp , SessionsOutcome , } , use crate :: account :: store :: get_home , use crate :: account :: transfer :: { run_export_cli , run_import_cli , run_pull , run_push , ExportArgs , ImportArgs , SyncArgs , } , use crate :: account :: { interactive_remove_account , prepare_new_session , set_active_account } , use crate :: update :: perform_update , use anyhow :: Result 
- **Public Functions & Signatures**:
  ```rust
  fn run_tui () -> Result < () >
  ```

### `src/ui/sessions/confirm.rs` (Role: tui, Lines: 111)
- **Responsibility**: Core tui logic in src/ui/sessions/confirm.rs
- **Imports**: use super :: { ConfirmState , SessionsApp , SessionsOutcome } , use crate :: account :: cached_quota_for_account , use crate :: session :: SessionInfo , use crate :: ui :: widgets :: { centered_rect , cycle_button_focus , format_resume_buttons , format_resume_prompt , style_warning , RESUME_BUTTON_COUNT , TITLE_SESSION_CONFIRM , } , use crossterm :: event :: { KeyCode , KeyEvent } , use ratatui :: { layout :: { Alignment , Constraint , Direction , Layout } , widgets :: { Block , Borders , Clear , Paragraph , Wrap } , Frame , } 
- **Public Functions & Signatures**:
  ```rust
  fn render_confirm_overlay (frame : & mut Frame , session : & SessionInfo , active_account : & str , state : & ConfirmState ,)
  ```

### `src/ui/sessions/launch.rs` (Role: tui, Lines: 30)
- **Responsibility**: Core tui logic in src/ui/sessions/launch.rs
- **Imports**: use crate :: session :: import_conversation , use anyhow :: { Context , Result } 

### `src/ui/sessions/loader.rs` (Role: tui, Lines: 227)
- **Responsibility**: Core tui logic in src/ui/sessions/loader.rs
- **Imports**: use crate :: session :: { PageRequest , PageResult , SessionStore } , use std :: sync :: mpsc :: { channel , Receiver , TryRecvError } 
- **Types & Enums**:
  ```rust
  pub enum LoadUpdate
  pub struct SessionLoader
  ```
- **Public Functions & Signatures**:
  ```rust
  fn new () -> Self
  fn is_initial (& self) -> bool
  fn is_refreshing (& self) -> bool
  fn is_loading_page (& self) -> bool
  fn is_loading_all (& self) -> bool
  fn refresh_if_stale (& mut self , store : & Option < SessionStore > , load_all : bool)
  fn request_next_page (& mut self , store : & Option < SessionStore >) -> bool
  fn cancel_waiting_all (& mut self)
  fn request_load_all (& mut self , store : & Option < SessionStore >)
  fn poll (& mut self , store : & mut Option < SessionStore >) -> LoadUpdate
  ```

### `src/ui/sessions/search_worker.rs` (Role: tui, Lines: 186)
- **Responsibility**: Core tui logic in src/ui/sessions/search_worker.rs
- **Imports**: use crate :: session :: { MatchTier , SearchResult , SessionStore } , use std :: collections :: HashMap , use std :: sync :: atomic :: { AtomicU64 , Ordering } , use std :: sync :: mpsc :: { channel , Receiver , TryRecvError } , use std :: sync :: Arc , use std :: time :: { Duration , Instant } 
- **Types & Enums**:
  ```rust
  pub struct SessionSearchWorker
  ```
- **Public Functions & Signatures**:
  ```rust
  fn new () -> Self
  fn schedule (& mut self , query : & str)
  fn trigger_now (& mut self , query : & str , store : & Option < SessionStore >)
  fn clear (& mut self)
  fn is_searching (& self) -> bool
  fn needs_query (& self , query : & str) -> bool
  fn hits_for (& self , query : & str) -> Option < & HashMap < String , MatchTier > >
  fn poll (& mut self , store : & Option < SessionStore >)
  fn on_store_replaced (& mut self , query : & str , store : & Option < SessionStore >)
  ```

### `src/ui/sessions/table.rs` (Role: tui, Lines: 212)
- **Responsibility**: Core tui logic in src/ui/sessions/table.rs
- **Imports**: use super :: SessionsApp , use crate :: session :: SessionInfo , use crate :: ui :: widgets :: { format_bytes , format_session_detail , format_sessions_header , style_dimmed , style_header , style_selected , style_warning , HELP_SESSIONS_CONFIRM , HELP_SESSIONS_DEFAULT , HELP_SESSIONS_LOADING_ALL , HELP_SESSIONS_LOADING_MORE , HELP_SESSIONS_REFRESHING , HELP_SESSIONS_SCANNING , HELP_SESSIONS_SEARCHING , TITLE_SESSION_DETAIL , } , use ratatui :: { layout :: { Constraint , Direction , Layout } , widgets :: { Block , Borders , Paragraph , Row , Table , Wrap } , Frame , } 
- **Public Functions & Signatures**:
  ```rust
  fn render_table (app : & mut SessionsApp , frame : & mut Frame , chunks : & [ratatui :: layout :: Rect] , filtered_indices : & [usize] ,)
  fn render_detail_pane (app : & SessionsApp , frame : & mut Frame , chunks : & [ratatui :: layout :: Rect] , filtered_indices : & [usize] ,) -> usize
  fn layout_chunks (frame : & Frame , show_detail : bool) -> std :: rc :: Rc < [ratatui :: layout :: Rect] >
  fn render_footer (app : & SessionsApp , frame : & mut Frame , area : ratatui :: layout :: Rect)
  ```

### `src/ui/sessions.rs` (Role: tui, Lines: 382)
- **Responsibility**: Core tui logic in src/ui/sessions.rs
- **Imports**: pub (super) use launch :: { copy_and_resume , launch_agy_conversation } , use loader :: { LoadUpdate , SessionLoader } , use search_worker :: SessionSearchWorker , use crate :: account :: { current_active_email , email_prefix } , use crate :: session :: { rank_session_indices , RankInput , SessionInfo , SessionSortMode , SessionStore } , use crate :: ui :: widgets :: { filter_session_indices , next_index , prev_index , EVENT_POLL_TIMEOUT } , use crate :: ui :: TerminalGuard , use anyhow :: Result , use crossterm :: event :: { self , Event , KeyCode , KeyEvent , KeyModifiers } , use ratatui :: { widgets :: TableState , Frame } 
- **Types & Enums**:
  ```rust
  pub enum SessionsOutcome
  pub struct ConfirmState
  pub struct SessionsApp
  ```
- **Public Functions & Signatures**:
  ```rust
  fn new () -> Self
  fn on_enter (& mut self)
  fn sessions (& self) -> & [SessionInfo]
  fn filtered_indices (& self) -> Vec < usize >
  fn poll_background (& mut self)
  fn normalize_selection (& mut self , total : usize)
  fn is_initial_loading (& self) -> bool
  fn is_refreshing (& self) -> bool
  fn is_loading_more (& self) -> bool
  fn is_loading_all (& self) -> bool
  fn is_searching_transcripts (& self) -> bool
  fn active_account () -> String
  fn handle_key (& mut self , key : KeyEvent , filtered_indices : & [usize] ,) -> Option < SessionsOutcome >
  fn render (& mut self , frame : & mut Frame , filtered_indices : & [usize])
  ```

### `src/ui/widgets/quota.rs` (Role: tui, Lines: 169)
- **Responsibility**: Core tui logic in src/ui/widgets/quota.rs
- **Imports**: use super :: style_dimmed , use crate :: quota :: AccountQuotaInfo , use ratatui :: style :: { Color , Modifier , Style } , use ratatui :: text :: { Line , Span } 
- **Types & Enums**:
  ```rust
  pub struct ModelQuotaRenderConfig
  ```
- **Public Functions & Signatures**:
  ```rust
  fn quota_color (percent : u32) -> Color
  fn quota_circle_glyph (percent : u32) -> & 'static str
  fn quota_progress_color (percent : u32) -> Color
  fn append_model_quota_spans < 'a > (spans : & mut Vec < Span < 'a > > , cfg : ModelQuotaRenderConfig < 'a >)
  fn format_quota_cell_line < 'a > (quota : Option < & AccountQuotaInfo > , is_selected : bool) -> Line < 'a >
  fn format_quota_badge (quota : Option < & AccountQuotaInfo >) -> String
  ```

### `src/ui/widgets.rs` (Role: tui, Lines: 356)
- **Responsibility**: Core tui logic in src/ui/widgets.rs
- **Imports**: use crate :: account :: AccountInfo , use crate :: quota :: AccountQuotaInfo , use crate :: session :: SessionInfo , use ratatui :: style :: { Color , Modifier , Style } , use ratatui :: text :: { Line , Span } , use std :: time :: Duration , pub use quota :: { format_quota_badge , format_quota_cell_line } , pub use crate :: session :: format_bytes 
- **Public Functions & Signatures**:
  ```rust
  fn style_header () -> Style
  fn style_selected () -> Style
  fn style_dimmed () -> Style
  fn style_warning () -> Style
  fn next_index (current : Option < usize > , total : usize) -> usize
  fn prev_index (current : Option < usize > , total : usize) -> usize
  fn matches_filter (query : & str , target : & str) -> bool
  fn filter_account_indices (accounts : & [AccountInfo] , query : & str) -> Vec < usize >
  fn filter_session_indices (sessions : & [SessionInfo] , query : & str) -> Vec < usize >
  fn account_status_label (is_active : bool) -> & 'static str
  fn format_accounts_header (total : usize , active_email : & str , is_refreshing : bool) -> String
  fn format_sessions_header (total : usize , filter : & str) -> String
  fn format_session_detail (session : Option < & SessionInfo >) -> String
  fn format_resume_prompt (session : & SessionInfo , active_account : & str , quota : Option < & AccountQuotaInfo > ,) -> String
  fn format_three_button_bar (buttons : [(& 'static str , Color) ; 3] , focused : usize ,) -> Line < 'static >
  fn format_resume_buttons (focused : usize) -> Line < 'static >
  fn cycle_button_focus (current : usize , forward : bool) -> usize
  fn centered_rect (percent_x : u16 , percent_y : u16 , area : ratatui :: layout :: Rect ,) -> ratatui :: layout :: Rect
  fn format_refresh_cooldown (remaining_secs : u64) -> String
  ```

### `src/ui/widgets_tests.rs` (Role: tui, Lines: 327)
- **Responsibility**: Core tui logic in src/ui/widgets_tests.rs
- **Imports**: use super :: quota :: { quota_circle_glyph , quota_color , quota_progress_color } , use super :: * , use crate :: account :: AccountInfo , use crate :: quota :: AccountQuotaInfo , use crate :: session :: SessionInfo , use std :: path :: PathBuf 

### `src/ui.rs` (Role: tui, Lines: 58)
- **Responsibility**: Core tui logic in src/ui.rs
- **Imports**: pub use run :: run_tui , use anyhow :: Result , use crossterm :: { cursor :: Show , execute , terminal :: { disable_raw_mode , enable_raw_mode , EnterAlternateScreen , LeaveAlternateScreen } , } , use ratatui :: { backend :: CrosstermBackend , Terminal } , use std :: io :: { self , Stdout } 
- **Types & Enums**:
  ```rust
  pub struct TerminalGuard
  ```
- **Public Functions & Signatures**:
  ```rust
  fn new () -> Result < Self >
  fn terminal_mut (& mut self) -> & mut TuiTerminal
  fn restore ()
  ```

### `src/update.rs` (Role: general, Lines: 354)
- **Responsibility**: Core general logic in src/update.rs
- **Imports**: use crate :: account :: store :: get_accounts_dir , use anyhow :: { anyhow , bail , Context , Result } , use colored :: Colorize , use inquire :: Confirm , use reqwest :: blocking :: Client , use serde :: { Deserialize , Serialize } , use serde_json :: Value , use std :: fs , use std :: io :: Write , use std :: os :: unix :: fs :: PermissionsExt , use std :: path :: { Path , PathBuf } , use std :: process :: Command , use std :: time :: { Duration , SystemTime , UNIX_EPOCH } 
- **Types & Enums**:
  ```rust
  pub struct UpdateState
  pub struct ReleaseInfo
  ```
- **Public Functions & Signatures**:
  ```rust
  fn current_version () -> & 'static str
  fn parse_semver (raw : & str) -> Option < (u64 , u64 , u64) >
  fn is_newer_version (current : & str , candidate : & str) -> bool
  fn platform_asset_name_for (os : & str , arch : & str) -> Result < & 'static str >
  fn get_update_state_path () -> PathBuf
  fn load_update_state_from (path : & Path) -> UpdateState
  fn save_update_state_to (path : & Path , state : & UpdateState) -> Result < () >
  fn should_check_for_update (state : & UpdateState , now : u64) -> bool
  fn mark_ignored_forever () -> Result < () >
  fn parse_release_json (val : & Value , asset_name : & str) -> Result < ReleaseInfo >
  fn fetch_latest_release () -> Result < ReleaseInfo >
  fn check_update_if_due () -> Option < ReleaseInfo >
  fn install_release_to (release : & ReleaseInfo , target_exe : & Path) -> Result < () >
  fn perform_update (release : & ReleaseInfo) -> Result < () >
  fn run_update_cli (auto_yes : bool) -> Result < () >
  ```

### `src/update_tests.rs` (Role: general, Lines: 132)
- **Responsibility**: Core general logic in src/update_tests.rs
- **Imports**: use super :: * , use serde_json :: json 

## 4. Execution Lifecycle Trace
1. **Startup**: Entrypoint parses CLI flags & dispatches command.
2. **Execution**: Core domain logic processes inputs and evaluates rules.
3. **Persistence / I/O**: Domain logic calls infra for disk/terminal I/O.
4. **Exit**: Graceful termination with standard exit codes.

## 5. Build, Test & Lint Gates (Not Runtime Verification)
```bash
cargo build --release --target x86_64-unknown-linux-gnu
cargo test --all-targets
cargo clippy --all-targets -- -D warnings && cargo fmt --check
# Gates only; verify changed behavior by running the app/binary/UI.
```
