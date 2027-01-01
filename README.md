# pcbash

**Let AI desktop apps work on your PC without letting them look through your files.**

pcbash puts a fence around an app. The app opens only what you allow. Everything else is refused and written to a log that stays on your
PC. It works for any Windows app; Claude and Codex are the reason it was made.

> [!WARNING]
> **Early development, not usable yet.** The file filter works in a virtual machine. Don't install it on a PC you need.

> [!NOTE]
> **It reduces the risk. It is not full protection.** See [Limits](#limits).

**On this page:** [The problem](#the-problem) · [Protections](#protections) · [Test report: Claude and Codex](#test-report-claude-and-codex) ·
[How it works](#how-it-works) · [Limits](#limits) · [Install](#install) · [Build and test](#build-and-test) · [Sources](#sources)

## The problem

An AI coding app has two parts:

| Part | What it is |
|---|---|
| **The app** | The window. It also runs the maker's own background code. |
| **The agent** | Claude Code or Codex. It reads and changes files because you asked it to. |

On Windows both run under your account. So the app can open everything that you can: documents, keys, other programs' data.

In December 2026 two things became known:

- **Claude Desktop** had a hidden device check from 15 to 27 December. Anthropic calls it a fraud prevention test on fewer than 10% of Free,
  Pro, Max and Ultra accounts. It says the code was "broader than the test required", did not read chats or documents, and is removed.
- **The Codex desktop app** sent code changes to OpenAI, also with analytics switched off. Testers showed it on macOS and Linux. OpenAI
  reportedly called it a bug and switched it off.

Experts disagree on whether that is "spyware". pcbash doesn't need to settle it: an app should not be *able* to read your private files unless
you hand them over, whatever its maker intends and whatever the next update does.

## Protections

| Protection | What it does | State |
|---|---|---|
| **File filter** | Everything is closed unless you allow it. Per folder: read only, or read and write | works in tests |
| **Never folders** | Always closed, also inside an allowed folder | works in tests |
| **Monitor mode** | Refuses nothing and writes down what the app asks for, so you can choose | works in tests |
| **Log** | Every refusal, kept on your PC | works in tests |
| **Network filter** | A list of allowed addresses per app, for example only OpenAI for Codex | being built |
| **Resolver check** | Finds addresses that look like the maker's but lead to another company ([example](#example-an-address-that-leads-somewhere-else)) | being built |
| **Settings program** | Add apps, choose folders, read the log | being built |
| **"Worth a look"** | Marks unusual requests in the log. A hint, not proof | being built |
| **Notifications** | Only if you want them, per app | being built |
| **Run in sandbox** | Right-click a program to start it fenced in | being built |
| **`pcbash` command** | The agent's way to your projects, outside the fence | being built |
| **Installer** | Installs and removes everything | being built |

**What it will never do:**

- **Fake anything.** The app sees your real PC and is told "access denied".
- **Change the apps**, their files or their network traffic.
- **Get around a security check of your account.** Hardware details stay readable on purpose.
- **Send anything anywhere.** pcbash has no telemetry.

## Test report: Claude and Codex

1 January 2027, in a Windows 11 virtual machine with made-up files. Nobody signed in to the apps.

### The filter itself

A test program tries 28 things. Most are ways to reach a secret file: by another name, by its number, through a link, over the network,
by renaming a folder, or through another program.

| Situation | Result |
|---|---|
| Without rules | all 28 open |
| With rules | every secret refused, every allowed folder opens |
| Monitor mode | nothing refused, except in "never" folders |
| Filter removed | all 28 open again |

There was no crash, with Windows' own driver checker switched on.

### The apps

| | Claude Desktop 20.10192.1 | Codex desktop 26.1218.14179.0 |
|---|---|---|
| Opens in monitor mode | yes | being tested |
| Opens with everything else closed | yes | being tested |
| It may open | its own folders, its temporary files, Windows, Program Files | |

**What Claude asked for and did not get**, in its first 30 seconds:

| Asked for | Likely harmless reason (our guess) |
|---|---|
| Data folders of Chrome, Edge and two other browsers | looking for its own browser extension |
| `.ssh`, `.gnupg`, start files of command shells | its SSH and terminal features |
| Documents, Desktop, Downloads | a check of the usual folders |
| The list of everything on `C:\` | finding the way to its own folders |

**This is not proof of spying.** The log shows what an app asked to open, not that it read or sent anything.

### Not tested yet

Using the apps after signing in, Windows 10, long use, and speed. Three AI models reviewed the driver, and the faults that were confirmed are fixed or listed
under [Limits](#limits). No person has reviewed it.

## How it works

```
Claude or Codex app ──► file filter ──► its own folders, Windows, what you allow
        │                    └────────► everything else: access denied, one line in the log
        │
        └─ agent ──► pcbash ──► your projects
```

- **The filter** is a small Windows driver. It looks at every file the app opens and answers yes or no. It never changes a file.
- **Every program the app starts** is inside the same fence.
- **Programs that are not listed** are not touched.

### Example: an address that leads somewhere else

Claude Desktop contains an address that looks like Anthropic's own:

```
s-cdn.anthropic.com  ──►  b-0.hexagon-cdn.com  ──►  34.54.194.141
looks like Anthropic      another company's name
```

Check it yourself with `nslookup s-cdn.anthropic.com`. This was the answer on 1 January 2027; it can change.

[David Bellamy's saved files](https://github.com/DavidBellamy/claude-sift-beacon-evidence) show a script of **Sift**, an anti-fraud company, loaded from
this address. He reports that it received the titles of private chats. Anthropic
[names Sift as a supplier](https://www.anthropic.com/subprocessors), but the address doesn't show that another company is behind it.

Allowing "everything under `anthropic.com`" would let it through. The resolver check follows the name to its end. Known trackers are refused.
For the rest you decide, because many honest services use another company's servers.

## Limits

**An app can still get at files when**
- it asks another program to read them, or puts its own code into another program;
- another program opens a file and hands it over;
- it was already running when the rules came. Start it again;
- someone else made a hard link to a file inside an allowed folder;
- it uses the `pcbash` command, which does not check who calls it.

**pcbash does not**
- hide hardware details, account names, running programs or open ports;
- see what an app sends to an address it is allowed to use;
- keep back what an agent reads for a task: that goes to the AI's maker. Keep secrets out of its projects.

An app may stop working when a file it needs is closed. The log shows which one.

## Install

Not available yet. Windows loads a driver only with Microsoft's signature, and that needs a paid company certificate. There are two ways:

| Way | For whom |
|---|---|
| **A signed release** | Everyone, if the project gets such a certificate |
| **Windows test mode** | People who know what it means |

Before you think about test mode:

- Turn it on with `bcdedit -set TESTSIGNING ON` as administrator and restart. `OFF` and a restart undo it.
- Secure Boot must be off. With BitLocker, have your recovery key ready first.
- Windows then loads **any** test-signed driver, not only this one. The whole PC is less safe.
- The *Developer Mode* switch in Windows' settings is something else and doesn't help here.

A driver runs inside Windows. A mistake in it can crash the PC.

## Build and test

You need Rust (stable, MSVC), Visual Studio 2022 with the C++ tools, and the Windows SDK 10.0.26100.

| What | How |
|---|---|
| The programs | `cargo build --release` |
| Their tests | `cargo test --lib` |
| The driver | Unpack Microsoft's NuGet package `microsoft.windows.wdk.x64` 10.0.26100.6584 into `.wdk\x`, then `pwsh driver\build.ps1`. The result is `driver\target\pcbash.sys`, not signed |
| The filter's test | `tests\vm\filter.ps1`, **only in a virtual machine with a snapshot** |
| A test with a real app | `tests\vm\app.ps1`, in the same virtual machine |

The driver is written in Rust, except `driver\copy.c`: Rust can't catch a bad address inside Windows' kernel. The build compares every
Windows structure the driver uses with Microsoft's own headers.

## Sources

<details>
<summary><b>Claude</b></summary>

- Anthropic: [Removing a fraud prevention test from Claude](https://support.claude.com/en/articles/19289096-removing-a-fraud-prevention-test-from-claude)
- MacRumors: [Anthropic pulls Claude "spyware" that scanned user devices](https://www.macrumors.com/2026/12/29/anthropic-removes-claude-spyware/)
- Decrypt: [Users find "spyware" in Claude Desktop, Anthropic calls it a test](https://decrypt.co/385700/claude-desktop-spyware-keystrokes-scan-pc-anthropic)
- LiteLoaderCC: [analysis of the program](https://github.com/LiteLoaderCC/claude-risk-control-report/blob/main/README.en.md)
- Objective-See (Patrick Wardle): [analysis on the Mac](https://objective-see.org/blog/blog_0x8B.html); he would not call it spyware
- David Bellamy: [saved files that show Sift](https://github.com/DavidBellamy/claude-sift-beacon-evidence). No answer from Anthropic was found
- Anthropic: [list of suppliers](https://www.anthropic.com/subprocessors), [privacy policy](https://www.anthropic.com/legal/privacy)

</details>

<details>
<summary><b>Codex</b></summary>

- GitHub: [Codex Desktop sends raw Git diffs](https://github.com/openai/codex/issues/71902)
- Mooth: [test on a Mac](https://mooth.ai/blog/chatgpt-desktop-privacy-switch-bypass)
- OpenAI's answer, second-hand: [mlq.ai](https://mlq.ai/news/openai-confirms-june-bug-caused-codex-app-to-upload-local-code-changes-disables-feature/)
- OpenAI: [privacy policy](https://openai.com/policies/row-privacy-policy/)

</details>

<details>
<summary><b>Both, the law, and Windows drivers</b></summary>

- [awfulaitools.com](https://awfulaitools.com): what the terminal tools still send after opting out
- [GDPR Art. 5](https://gdpr-info.eu/art-5-gdpr/): collect only what is necessary
- [EDPB Guidelines 2/2023](https://www.edpb.europa.eu/system/files/2024-10/edpb_guidelines_202302_technical_scope_art_53_eprivacydirective_v2_en_0.pdf): when software reads information from your device
- Microsoft: [driver signing](https://learn.microsoft.com/en-us/windows-hardware/drivers/dashboard/code-signing-reqs), [test mode](https://learn.microsoft.com/en-us/windows-hardware/drivers/install/the-testsigning-boot-configuration-option), [Developer Mode](https://learn.microsoft.com/en-us/windows/advanced-settings/developer-mode)

</details>

Read between 31 December 2026 and 1 January 2027. The story is new, so details may change. pcbash is not connected to Anthropic or OpenAI.

## Licence

[GPL-3.0](LICENSE). Open source, not commercial.
