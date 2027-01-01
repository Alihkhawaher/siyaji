# pcbash

**Let AI desktop apps work on your PC without letting them look through your files.**

> **Status: early development, not usable yet.** The file filter passes its first tests in a virtual machine. Don't install it
> on a PC you need.

> **It reduces the risk; it is not full protection.** It stops an app from opening your files by itself. It can't stop everything: see
> [Limits](#limits).

## What it is

AI coding apps such as Claude and Codex have two parts:

- **the app**: the window, which also runs the maker's own background code
- **the agent**: Claude Code or Codex, which reads and changes files because you asked it to

On Windows both run under your account, so the app can open everything that the agent can, and everything that you can. pcbash
separates them:

| Part | What it does |
|---|---|
| **File filter** (a Windows driver) | The app sees only what it needs to run: its own folders, the Windows files it loads, and one folder you share with it. Everything else is closed, also drives you add later. |
| **`pcbash`** (a command) | The agent's way to your projects. |
| **Log** | What the filter refused, and when. It stays on your PC. |

The filter works for any Windows app you add. Claude and Codex are only the reason it was made.

## Protections

| Protection | What it does | State |
|---|---|---|
| **File filter** | Closed by default. Per app and folder: read only, or read and write | in testing |
| **Never folders** | Always closed, also inside an allowed folder: passwords, keys, private documents | in testing |
| **Monitor mode** | Blocks nothing and writes down what the app opens, so you can choose what to allow | in testing |
| **Log** | Every refusal, kept on your PC | in testing |
| **Network filter** | An allow list per app: for example, Codex may connect only to OpenAI. Anything else is refused and logged | planned |
| **Resolver check** | Finds names that look like the maker's but lead to another company. Known trackers are blocked, others are shown to you | planned |
| **"Worth a look"** | A view of the log with unusual behaviour: personal folders, other drives, saved passwords, new places after an update. A hint, not proof | planned |
| **Notifications** | If you want them, per app | planned |
| **Run in sandbox** | Right-click any program: it starts with only its own folder and the Windows files | planned |
| **Installer and settings program** | Add apps and choose what each may open | planned |

### Example: what the resolver check is for

Claude Desktop contains an address that looks like Anthropic's own. Its name leads somewhere else:

```
s-cdn.anthropic.com  ──►  b-0.hexagon-cdn.com  ──►  34.54.194.141
looks like Anthropic      another company's name
```

You can check it: `nslookup s-cdn.anthropic.com`. This was the answer of two public name servers (1.1.1.1 and 8.8.8.8) on 1 January 2027;
it can change.

[David Bellamy's saved files](https://github.com/DavidBellamy/claude-sift-beacon-evidence) show a script of **Sift**, an anti-fraud company, loaded from
this address. He reports that it received the titles of private chats. Anthropic
[names Sift as a supplier](https://www.anthropic.com/subprocessors) for fraud and abuse detection, but the address itself doesn't show that
another company is behind it.

- **An allow list alone can miss this.** "Everything under `anthropic.com`" would let it through.
- **The resolver check follows the name to its end**, sees another company, and blocks it or shows it to you.
- **Another company is not always a tracker.** Many honest services run on outside hosts such as Cloudflare. So only known trackers are
  blocked, and you decide about the rest.

## Why

In December 2026 two things became known within days:

- **Claude Desktop** had carried a hidden device check from 15 to 27 December. Anthropic calls it a fraud prevention test on fewer
  than 10% of Free, Pro, Max and Ultra accounts. It says that the code was "broader than the test required", that it did not
  read chats, documents or anything typed, and that it has been removed.
- **The Codex desktop app** sent uncommitted code changes to OpenAI, also with analytics switched off. Independent testers showed it
  on macOS and Linux. OpenAI reportedly called it a bug and switched the feature off.

Experts disagree on the word "spyware", and this project doesn't need to settle it. The point is simpler: an app should not be
*able* to read your private files unless you hand them over, whatever its maker intends, and whatever the next update does.

## What it will never do

- **Fake anything.** No false serial numbers, names or hardware. The app sees your real PC. It is told "access denied", openly.
- **Change the apps**, their files or their network traffic.
- **Get around a security check of your account.** Hardware details stay readable on purpose.
- **Send anything anywhere.** pcbash has no telemetry and opens no network port.

## How it works

```
 Claude / Codex app  ──►  file filter  ──►  its own folders, Windows files, the shared folder
        │                     └──────────►  your files: access denied, written to the log
        └─ agent ──►  pcbash  ──►  runs the command on your projects
```

- The filter applies to the app and to every program it starts.
- The agent asks for a file through `pcbash`, which runs outside the filter.

## Limits

- It protects against an app opening your files by itself. A hostile program could still ask another program to read a file for it, or put its
  own code into another program of yours.
- An app that already runs when the rules arrive is not fenced in until it is started again.
- A file that another program has opened and handed over stays open to the app.
- A hard link that someone else made inside an allowed folder opens the file it stands for.
- `pcbash` does not check who calls it. The app itself, or any other program of yours, could use it too. The filter stops an app that
  looks at files directly; it does not stop one that is written to go through `pcbash`.
- Whatever an agent reads for a task goes to the AI's maker. Keep secrets out of what you let it read.
- The network filter will see where an app connects, not what it sends. It can't stop something sent to an address the app needs.
- It does not hide hardware details, account names, running programs or open ports.
- Apps may stop working when a file they need is closed. The log shows which one.

## Installing (not available yet)

Windows 10 and 11 load a driver only when it is signed through Microsoft, which needs a paid company certificate (EV). There are two
ways:

1. **A signed release**, if the project gets such a certificate.
2. **Windows test mode**, free, for people who know what it means:
   - `bcdedit -set TESTSIGNING ON` as administrator, then restart. `OFF` and a restart undo it.
   - Secure Boot must be off. BitLocker can get in the way: have your recovery key ready first.
   - Windows then accepts **any** test-signed driver, not only this one. That makes the whole PC less safe. The desktop shows
     "Test Mode".
   - Windows' *Developer Mode* setting is something else: Microsoft describes it for building and testing apps, not for drivers.

A driver runs inside Windows itself. A mistake in it can crash the PC.

## Building

You need Rust (stable, MSVC), Visual Studio 2022 with the C++ tools and the Windows SDK 10.0.26100.

- **The programs:** `cargo build --release`, tests with `cargo test --lib`.
- **The driver:** unpack Microsoft's NuGet package `microsoft.windows.wdk.x64` 10.0.26100.6584 into `.wdk\x`, then
  `pwsh driver\build.ps1`. It makes `driver\target\pcbash.sys`, not signed. The driver is Rust, except `copy.c`: Rust can't catch a bad
  address inside the kernel. Every Windows structure it uses is compared with Microsoft's headers in the build.

## Testing

Only in a virtual machine with a snapshot: `tests\vm\filter.ps1`. A probe program tries 28 things, most of them ways to reach a made-up
secret file: directly, by volume name, short name or file number, through a junction, a network share, a hard link or another program. It
runs once without the filter's rules and once with them.

1 January 2027, Windows 11, with Windows' Driver Verifier on: without the rules all 28 open; with them every secret is refused and every
allowed folder opens; after unloading, all 28 open again. Claude Desktop 20.10192.1 opens its window with everything closed except its
own folders, Windows and Program Files; nobody signed in. Three AI models reviewed the driver, and what they found and was confirmed is
fixed. No person has reviewed it. Not tested yet: using Claude after signing in, the Codex app, Windows 10, long use, and speed.

## Sources

**Claude**
- Anthropic: [Removing a fraud prevention test from Claude](https://support.claude.com/en/articles/19289096-removing-a-fraud-prevention-test-from-claude)
- MacRumors: [Anthropic pulls Claude "spyware" that scanned user devices](https://www.macrumors.com/2026/12/29/anthropic-removes-claude-spyware/)
- Decrypt: [Users find "spyware" in Claude Desktop, Anthropic calls it a test](https://decrypt.co/385700/claude-desktop-spyware-keystrokes-scan-pc-anthropic)
- LiteLoaderCC: [the analysis of the program](https://github.com/LiteLoaderCC/claude-risk-control-report/blob/main/README.en.md)
- Objective-See (Patrick Wardle): [an analysis on the Mac](https://objective-see.org/blog/blog_0x8B.html), which would not call it spyware
- David Bellamy: [claims that chat titles went to Sift, a fraud checker](https://github.com/DavidBellamy/claude-sift-beacon-evidence),
  from saved files of a Mac. No answer from Anthropic was found. Sift is on
  [Anthropic's list of suppliers](https://www.anthropic.com/subprocessors).

**Codex**
- Issue on GitHub: [Codex Desktop sends raw Git diffs](https://github.com/openai/codex/issues/71902)
- Mooth: [the test on a Mac](https://mooth.ai/blog/chatgpt-desktop-privacy-switch-bypass)
- OpenAI's answer, second-hand: [mlq.ai](https://mlq.ai/news/openai-confirms-june-bug-caused-codex-app-to-upload-local-code-changes-disables-feature/)

**Both**
- [awfulaitools.com](https://awfulaitools.com): what the terminal tools still send after opting out

**Rules and law**
- [Anthropic's privacy policy](https://www.anthropic.com/legal/privacy), [OpenAI's privacy policy](https://openai.com/policies/row-privacy-policy/)
- [GDPR Art. 5](https://gdpr-info.eu/art-5-gdpr/): collect only what is necessary
- [EDPB Guidelines 2/2023](https://www.edpb.europa.eu/system/files/2024-10/edpb_guidelines_202302_technical_scope_art_53_eprivacydirective_v2_en_0.pdf):
  when software reads information from your device

**Windows drivers**
- Microsoft: [signing rules](https://learn.microsoft.com/en-us/windows-hardware/drivers/dashboard/code-signing-reqs),
  [test mode](https://learn.microsoft.com/en-us/windows-hardware/drivers/install/the-testsigning-boot-configuration-option),
  [Developer Mode](https://learn.microsoft.com/en-us/windows/advanced-settings/developer-mode)

Read between 31 December 2026 and 1 January 2027. This story is new, so details may change. pcbash is not connected to Anthropic or
OpenAI.

## Licence

[GPL-3.0](LICENSE). Open source, not commercial.
