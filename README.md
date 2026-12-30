<div align="center">

# agym

**Switch between Antigravity accounts instantly, watch live quotas, and resume past chats from one terminal view.**

[![Download Latest](https://img.shields.io/badge/Download-Latest_Release-89b4fa?style=for-the-badge&logo=github&logoColor=1e1e2e)](https://github.com/Praveensenpai/agym/releases/latest)
[![Quick Start](https://img.shields.io/badge/Quick_Start-Install-a6e3a1?style=for-the-badge&logo=linux&logoColor=1e1e2e)](#quick-start)
[![Usage](https://img.shields.io/badge/Usage-Commands-cba6f7?style=for-the-badge&logo=gnubash&logoColor=1e1e2e)](#usage)
[![Report Issue](https://img.shields.io/badge/Support-Issues-f38ba8?style=for-the-badge&logo=github&logoColor=1e1e2e)](https://github.com/Praveensenpai/agym/issues)

![Release](https://img.shields.io/github/v/release/Praveensenpai/agym?style=flat-square&color=cba6f7)
![Platform](https://img.shields.io/badge/Platform-Linux%20%7C%20macOS-FCC624?style=flat-square&logo=linux&logoColor=black)
![License](https://img.shields.io/badge/License-MIT-89b4fa?style=flat-square)

</div>

---

## <img src="https://api.iconify.design/lucide/layout-dashboard.svg?color=%23cba6f7" width="18" height="18" align="absmiddle" /> Showcase

| Account Dashboard | Session Explorer |
| :---: | :---: |
| <img src="assets/agym_dashboard.png" alt="Account dashboard" width="420" /> | <img src="assets/agym_sessions.png" alt="Session explorer" width="420" /> |

| Session Preview | Cross-Account Switch |
| :---: | :---: |
| <img src="assets/agym_session_preview.png" alt="Session preview" width="420" /> | <img src="assets/agym_session_confirm.png" alt="Cross-account switch modal" width="420" /> |

---

## <img src="https://api.iconify.design/lucide/sparkles.svg?color=%23cba6f7" width="18" height="18" align="absmiddle" /> Features

| | Feature | What it does |
| :---: | :--- | :--- |
| <img src="https://api.iconify.design/lucide/repeat.svg?color=%2389b4fa" width="16" height="16" /> | **Instant Switching** | Change accounts in milliseconds without logging out. |
| <img src="https://api.iconify.design/lucide/gauge.svg?color=%23a6e3a1" width="16" height="16" /> | **Live Quota View** | Shows 5-hour and weekly limits plus the soonest reset across accounts. |
| <img src="https://api.iconify.design/lucide/message-square.svg?color=%23cba6f7" width="16" height="16" /> | **Chat Explorer** | Search and jump straight back into past conversations on any account. |
| <img src="https://api.iconify.design/lucide/lock.svg?color=%23f9e2af" width="16" height="16" /> | **Encrypted Sync** | Export, import, or sync accounts directly over SSH safely. |

---

## <img src="https://api.iconify.design/lucide/download.svg?color=%2389b4fa" width="18" height="18" align="absmiddle" /> Quick Start

```bash
curl -fsSL https://raw.githubusercontent.com/Praveensenpai/agym/main/install.sh | bash
```

Update anytime:

```bash
agym update
```

<details>
<summary>Build from source</summary>

```bash
git clone https://github.com/Praveensenpai/agym.git
cd agym && ./install.sh
```

</details>

---

## <img src="https://api.iconify.design/lucide/terminal.svg?color=%23a6e3a1" width="18" height="18" align="absmiddle" /> Usage

```bash
agym                         # Open interactive dashboard
agym user@gmail.com          # Switch directly to an account
agym auto                    # Pick the account resetting soonest
agym save                    # Save the active login
agym push user@host          # Sync accounts over SSH
agym quota --json            # Print quotas as JSON
```

Keys: `j/k` move, `Enter` switch/resume, `s` or `Tab` sessions, `Space` preview, `/` search, `r` refresh, `q` quit.

---

## License

MIT License · [Praveensenpai](https://github.com/Praveensenpai)
