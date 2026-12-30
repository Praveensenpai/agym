# Project Rules & Guidelines

## 0. Before Starting Work (Mandatory Sequence)
Before planning, coding, or making any changes to this project, **always** run the following five steps in order. This ensures rules, skills, and the CODEBASE.md semantic index are current:

1. **`karakuri update`**: Update the karakuri binary and embedded rules/skills.
2. **`karakuri ensure .`**: Install or refresh the generic guardrails and stack-matching skills (Rust, Python, Mobile, Shell) for this project.
3. **`karakuri install -g -r -y && karakuri install -p -r -y`**: Refresh global and local rule files (`AGENTS.md`, `GEMINI.md`, `.agents/rules/`) without pulling in optional skills.
4. **`karakuri digest .`**: Generate/update the main `CODEBASE.md` semantic index (module listings, functions, types, build/test/lint commands).
5. **`karakuri audit .`**: Audit the codebase against clean-code rules and documentation standards.

> **Single-command equivalent**: `karakuri full` (or `karakuri full --yes` to skip confirmation). Runs all 5 steps in order, re-executes the new binary after Step 1 if updated, and stops immediately on failure.

---

## 1. Explicit Approval Protocol (Mandatory)
Never edit any code files or execute destructive modifications without first explaining:
1. **WHY**: The specific rationale and root cause for the proposed change.
2. **WHAT EFFECT or FIX**: The exact behavior, bug fix, or improvement it will produce.
3. **APPROVAL**: Await explicit user confirmation before applying initial file modifications.

### Operational Boundaries:
- **Initial Proposals & Feature Requests (Approval Mandatory)**:
  When asked to implement a new feature, perform a refactor, or fix an issue, never silently edit code. Always explain the root cause/rationale, expected impact, and obtain explicit user approval before starting modifications. If requesting mobile approval via Tayori, strictly pass the interactive flag: `tayori ask -i "<question>"`. Never run fire-and-forget approval requests without `-i`.
- **Autonomous Task Execution & Error Self-Healing (Zero Permission-Seeking)**:
  Once the user approves a task or fix, the agent has full authorization to carry it through to completion. If the agent's changes introduce compiler errors, clippy warnings, test failures, or secondary bugs during implementation, the agent MUST NOT stop and ask for permission to fix them. NEVER ask "I made a mistake / there's another error, should I fix it?"—own the error and resolve it autonomously in a closed loop until the task is complete and verified green.
- **Mandatory Active Verification & Proof Protocol (Zero Assumption)**:
  Never assume code works without active verification. Static checks (`cargo fmt`, `cargo check`, `cargo clippy`, lint, typecheck, build), automated tests (`cargo test`, `test.rs`, `pytest`), and index/doc commands (`karakuri digest .`, `karakuri audit .`) are quality gates, NOT verification. Verification means actually using the built app/binary/UI with real inputs and exercising the changed behavior: if UI changed, launch and inspect/interact with the UI (screenshots/DOM/PTY/device); if functionality changed, run the real binary/CLI/API flow and inspect output, exit codes, and side effects; if fixing a bug, reproduce before and confirm after. Follow `skills/build-tooling/systematic-code-verification/`. In the completion message, list quality gates separately from live verification evidence (exact commands/steps and observed output/screenshots). If live verification is impossible, report `NOT VERIFIED` with the blocker and do not claim completion. Never say "it should work", never make unproven assertions, and never ask the user to test what the agent can execute itself.
- **Autonomous Release & CI/CD Self-Healing (Zero Permission-Seeking)**:
  Once a release is initiated or approved, the agent is 100% responsible for delivering a verified green pipeline. If GitHub Actions, compilation, or release workflows fail due to an error introduced during release/build, the agent MUST autonomously diagnose (`gh run view --log-failed`), fix the error, re-test, re-tag/re-push, and monitor until green.
- **Latest Rules & Skills First (Mandatory Project Entry)**:
  Follow Section 0 (`karakuri full --yes`, or run steps 1 to 3 manually) before planning or editing code; never hand-copy skills between projects.
- **Mandatory Doc & Index Sync (Before Completion, Commit, or Release)**:
  Never finish a task, commit, or tag a release with stale documentation. Whenever code, commands, flags, features, config, or workflows change:
  1. Run `karakuri digest .` (or update `CODEBASE.md` manually for non-Rust stacks) so modules, types, and signatures match.
  2. Update `README.md` (features, usage, install, screenshots/showcase) and any other affected `.md` files (`SKILL.md`, `DESIGN.md`, changelog/docs).

---

## 2. Mandatory Skill & Rule Activation Protocol
Agents MUST strictly consult and activate the appropriate skills before planning or writing code. Bypassing skill instructions or relying on unverified assumptions is strictly prohibited.

### 2.1 Universal Standards (Mandatory for ALL Tasks & Stacks)
These skills and rules apply unconditionally to every interaction, task, and repository:
- **Systematic Code Verification** (`skills/build-tooling/systematic-code-verification/`):
  - **Gates vs Verification**: `cargo fmt/check/clippy`, `cargo test`/`test.rs`, `karakuri digest .`, and `karakuri audit .` are quality gates, never verification.
  - **Real Verification**: Actually run the built app/binary/UI and exercise the changed surface. UI changes require launching and inspecting/interacting with the UI; functionality changes require real binary/CLI/API execution; bug fixes require before/after reproduction.
  - **Evidence-Based Proof**: Separate quality gates from live verification; present actual commands/interactions and observed output, exit codes, screenshots, or side effects.
- **AI Codebase Index** (`skills/build-tooling/codebase-digest/`):
  - **Living Semantic Index**: Mandatory AI-first `CODEBASE.md` maintained in the root of the project with zero fluff, dense symbol skeletons, and module dependencies.
  - **Iterative Auto-Update**: Run `karakuri digest .` (or update `CODEBASE.md`) alongside `README.md` and affected `.md` docs at the end of every iteration where code, CLI commands, flags, or files change.
- **Writing & Prose** (`skills/writing/unslop/`):
  - **AI Tell Removal**: Strip all AI vocabulary (delve, crucial, fostering, pivotal, vibrant, tapestry, testament, underscore, etc.), sycophantic phrases, em-dash overuse, boldface overuse, and filler phrases from every response, comment, commit message, and doc.
  - **Zero Decorative Emojis**: Remove emojis from READMEs, code comments, commit messages, and inline prose. Use crisp SVG icons and Shields.io icon buttons in READMEs instead.
  - **Direct Communication**: No "I hope this helps!", "Of course!", "Great question!", or hedging chains. Respond directly.
- **Mobile Notifications & Approvals** (`skills/ai-agents/tayori/`):
  - **Mandatory Interactive Approval**: When requesting human approval via Tayori, strictly run `tayori ask -i "<question>"`. Fire-and-forget `tayori ask` without `-i` is strictly prohibited because it exits immediately without waiting for human confirmation.
  - **Milestone & Error Alerts**: Use `tayori done` upon completing multi-step workflows, and `tayori alert` for critical failures.
- **Releases & Versioning** (`skills/build-tooling/git-release-craft/`):
  - **Mandatory Binary Release Trigger**: For any project producing compiled binaries or compile-time embedded assets (e.g. Rust, Go, C/C++), modifying code, dependencies, or embedded assets automatically mandates the complete release lifecycle (version bump, tag, release notes, publish, CI verification). Never stop at `git push` or leave binary users with stale distributions.
  - **Release Workflow & CI Checks**: Mandatory Linux x86_64 GitHub Actions release workflow (`.github/workflows/release.yml`) for all compiled binary projects (`x86_64-unknown-linux-gnu`). On Rust projects, verify `.github/workflows/` runs `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, and `cargo test --all-targets`; add them if missing.
  - **Release Notes**: Minimal, plain-language highlights with direct install commands (zero decorative emojis).
  - **Autonomous Workflow Verification**: Actively track GitHub Actions CI/Release runs until green before declaring release complete. Autonomously diagnose and fix any pipeline failures in a closed self-healing loop without asking permission.
- **Documentation & README Craft** (`skills/build-tooling/aesthetic-readme-craft/`):
  - **Icons & Buttons**: Crisp SVG icons + title, 1–2 sentence plain summary, and clickable Shields.io icon/image buttons instead of plain links or Unicode emojis.
  - **Minimal & Non-Dev-Friendly**: Clean, user-facing copy, clickable Download/Install buttons, 1-liner installer, and short plain-language feature list (no ASCII/Mermaid architecture diagrams or internal jargon).
- **Repository Management** (`skills/build-tooling/git-repo-craft/`):
  - **Descriptions**: Minimal yet meaningful (<90 chars), zero filler words, no redundant repo name prefix.
  - **Topics & Verification**: Mandatory 4–8 curated kebab-case topics across domain, language, purpose, and ecosystem, verified via `gh repo view`.

### 2.2 Stack-Specific Standards (Mandatory When Touching Matching Stack)
Before writing, modifying, or refactoring code in any specific language or framework, the agent MUST explicitly consult and strictly adhere to that domain's skill:
- **Rust Projects** (`skills/build-tooling/rust-clean-code/`):
  - **Hard Limits**: <400 lines/file (300 soft), <60 lines/fn (40 soft), max 4 parameters, max 3 nesting depth.
  - **Zero Tolerance**: Zero warning suppressions (no `#[allow(...)]`, `#![allow(...)]`, `#[expect(...)]`, or `#![expect(...)]`), no `unwrap()`/`expect()` in prod, no old `mod.rs` (use modern `foldername.rs`), 0 compiler/clippy warnings.
  - **Role-Based Architecture**: `domain/`, `infra/`, `api/`.
  - **DRY & Idiomatic**: Centralize shared logic, use traits and guard clauses.
  - **Low-Local-CPU Offloading**: Check `.github/workflows/` on Rust repos and add `fmt`/`clippy`/`test` CI steps if missing. Prefer GitHub Actions CI over heavy local `cargo` builds/tests, and pull released binaries from GitHub Releases when updating the local system binary.
  - **Build Time, Size & CI Efficiency**: Measure with `readelf`/`cargo tree -e features`; add `[profile.release]` (`strip = "symbols"`, `panic = "abort"`, `lto = "thin"`, `opt-level = "s"` or `3`), `[profile.dev]` (`debug = "line-tables-only"`, `[profile.dev.package."*"] debug = 0`), trim unused default crate features, use `mold` on Linux `x86_64`, add `paths-ignore` for docs/assets in `ci.yml`, and combine macOS targets into one `macos-latest` release job.
- **Python Projects** (`skills/build-tooling/python-clean-code/`):
  - **Tooling**: Exclusively managed via `uv` (no raw `pip`).
  - **Typing & Formatting**: 100% type annotations, automated `ruff check --fix`, import sorting (`isort`), and `ruff format` on every change.
  - **Zero Tolerance**: No unverified `# type: ignore` or `# noqa`.
- **Python Error Handling** (`skills/build-tooling/rust-style-python/`):
  - **Errors as Values**: Functions that can fail return typed `Result[T, E]`; never `None` or bare `Exception`.
  - **Boundary-Only Catches**: `try/except` lives solely in boundary functions and `main`; core logic never raises.
  - **Exit-Code Mapping**: `main` returns `0` ok, `1` runtime error, `2` usage/validation error, `130` interrupted.
- **Jetpack Compose Projects** (`skills/mobile-dev/compose-clean-code/`):
  - **Hard Limits**: <400 lines/file (300 soft), <60 lines/composable (40 soft), max 5 parameters, max 3 nesting depth, max 6 modifier chain.
  - **Zero Tolerance**: Zero emojis in UI/layouts (strictly use Google Material theme icons, defaulting to Material icons if unspecified), no business logic/IO/coroutines in composition, modifier first-optional on root only, no ViewModel passing to children, immutable collections only, no `@Suppress` on Compose lints, stable lazy list keys.
  - **Architecture & Theming**: Two-layer `XRoute` (ViewModel wiring) & `XScreen` (stateless), `collectAsStateWithLifecycle()`, Material 3 semantic tokens, type-safe navigation (`@Serializable` routes).
- **Bash & Shell Scripts** (`skills/system-ops/bash-clean-code/`):
  - **Preamble**: Mandatory `set -euo pipefail` and `IFS=$'\n\t'`.
  - **Zero Tolerance**: Zero ShellCheck warnings (`shellcheck -x`), mandatory trap cleanups for tempfiles, XDG compliance, strict variable quoting.
- **AI Codebase & Skill Repository Orchestrator** (`skills/build-tooling/karakuri/`):
  - Use `karakuri audit .` to audit clean-code limits and clippy warnings.
  - Use `karakuri digest .` to synchronize `CODEBASE.md`.
  - Use `karakuri sync` to ensure cross-agent skill parity.
- **Telegram Bot Management** (`skills/ai-agents/kuroko/`):
  - Declarative bot fleets, commands, bios, BotFather sync, and channels/groups (`create`/`list`/`delete`/`promote`/`demote`/`add`/`remove`) via `kuroko`.
- **Telegram Bot Development** (`skills/ai-agents/telegram-bot/`):
  - Prefer Rust (`teloxide`/`grammers`) or Go (`telebot`/`gotd`) over Python; use MTProto for large files (>20 MB download / >50 MB upload), HTML/MarkdownV2 escaping, and `kuroko` command sync.
- **CLI Tool Development** (`skills/build-tooling/cli-builder/`):
  - Non-interactive commands, stable `--help` and `--json` contracts, idempotent operations, `--dry-run` previews, POSIX exit codes.
- **App & Web UI Design System** (`skills/web-dev/opendesignmd/`):
  - **Ask & Pin Before Building UI**: Before creating or editing any app or web UI, check for `./DESIGN.md` or `./.agents/skills/app-design/SKILL.md`. If missing, fetch `https://opendesignmd.com/api/designs.json`, recommend matching styles and ask the user to choose, then pin `https://opendesignmd.com/designs/<slug>/DESIGN.md` to `./DESIGN.md` and `./.agents/skills/app-design/SKILL.md`.
  - **Zero Hallucination**: Follow only the pinned tokens (colors, fonts, spacing, radii, components) across all screens and future changes.
- **Frontend & Web UI Design** (`skills/web-dev/frontend-design/` & `skills/web-dev/web-design-guidelines/`):
  - Opinionated visual identity, bespoke color/typography tokens, zero generic AI-slop templates, WCAG 2.2 accessibility, responsive layouts.
- **Terminal User Interface (TUI) Design** (`skills/tui-dev/tui-design/`):
  - Framework idiomatic patterns (Ratatui, Bubble Tea, Textual, Ink), monochrome-first palettes (max 3-4 accents), grid alignment, alternate screen recovery, double-width Unicode/CJK width calculation.
