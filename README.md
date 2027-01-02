# Siyaji

**English** · [العربية](README.ar.md) · **[Project page](https://alihkhawaher.github.io/siyaji/)**

**Your fence. Apps stay outside unless you let them in.**

Siyaji (سياجي) is Arabic for "my fence". Think of the fence around your house: nobody comes in unless you let them. Whoever tries is refused, and
the log shows who it was.

Siyaji puts a fence around an app. The app opens only what you allow. Everything else is refused and written to a log that stays on your
PC.

**It works with any Windows app, not only AI apps.** Nothing in the filter is made for Claude or Codex; they are only the reason it was made.
Tested so far with Claude and Codex, both signed in.

[![An AI app inside a fence: the project is open to it, documents, photos, keys and other drives are closed](docs/pictures/share.png)](https://alihkhawaher.github.io/siyaji/)

**[See it explained, with a live animation](https://alihkhawaher.github.io/siyaji/)**

> [!WARNING]
> **Early development. Not for everyday PCs yet.** The filter works in a virtual machine. [Beta testers](#for-beta-testers) can try it there;
> don't install it on a PC you need.

> [!IMPORTANT]
> **Help wanted: people who can sign it.** Windows needs a signed driver, and this part depends on the community.
> [Read what it involves](#help-wanted-signing-partners).

> [!NOTE]
> **It reduces the risk. It is not full protection.** See [Limits](#limits).

**On this page:** [The problem](#the-problem) · [Protections](#protections) · [Test report: Claude and Codex](#test-report-claude-and-codex) ·
[Test plan](#test-plan) · [How it works](#how-it-works) · [Limits](#limits) · [Install](#install) · [For beta testers](#for-beta-testers) · [Main rules](#main-rules) · [Signing partners](#help-wanted-signing-partners) · [Build and test](#build-and-test) · [Sources](#sources)

## The problem

An AI coding app has two parts:

| Part | What it is |
|---|---|
| **The app** | The window. It also runs the maker's own background code. |
| **The agent** | Claude Code or Codex. It reads and changes files because you asked it to. |

On Windows both run under your account. So the app can open everything that you can: documents, keys, other programs' data.

In December 2026 three things became known:

- **Claude Desktop** had a hidden device check from 15 to 27 December. Anthropic calls it a fraud prevention test on fewer than 10% of Free,
  Pro, Max and Ultra accounts. It says the code was "broader than the test required", did not read chats or documents, and is removed.
- **Claude** sent chat, project and artifact titles to Sift, an anti-fraud company, for two and a half years: from June 2024 to December 2026, on the
  web and in Claude Desktop, and in Claude Code there during 2026. A title can contain your own words. Anthropic says this was unintentional, that
  whole chats were not sent, and that Sift is deleting the data ([its notice](https://support.claude.com/en/articles/19350237-chat-titles-and-location-data-erroneously-shared-with-our-fraud-prevention-provider)).
- **The Codex desktop app** sent code changes to OpenAI, also with analytics switched off. Testers showed it on macOS and Linux. OpenAI
  reportedly called it a bug and switched it off.

Experts disagree on whether the device check was "spyware". Siyaji doesn't need to settle it: an app should not be *able* to read your private files unless
you hand them over, whatever its maker intends and whatever the next update does.

## Protections

| Protection | What it does | State |
|---|---|---|
| **File filter** | Everything is closed unless you allow it. Per folder: read only, or read and write | works in tests |
| **Never folders** | Always closed, also inside an allowed folder | works in tests |
| **Monitor mode** | Refuses nothing and writes down what the app asks for, so you can choose | works in tests |
| **Log** | Every refusal, kept on your PC | works in tests |
| **Network filter** | A list of allowed addresses per app, for example only OpenAI for Codex. It counts for every program that the app starts, from its first moment | works in tests |
| **What it asks about your PC** | For example the PC's own number, the network cards, the installed programs or the antivirus. You choose the region whose rules count; where they ask for consent, it is off until you give it. Siyaji refuses openly and tells you. New in 0.1.3 | first version |
| **Resolver check** | Finds addresses that look like the maker's but lead to another company ([example](#example-an-address-that-leads-somewhere-else)). Only for an app with a network list or network monitoring, and only when the name is known | first version |
| **Settings program** | Add apps, choose folders, read the log | first version |
| **"Worth a look"** | Marks unusual requests in the log. A hint, not proof | first version |
| **Timeline** | Shows per app what it asked for and when, for all three filters: files, connections, and what it asked about your PC. You can zoom and write your own notes. One click saves it as a report: one file that works without the internet, with names shortened if you like. New in 0.1.5 | first version |
| **Notifications** | Only if you want them, per app | first version |
| **Run in sandbox** | Right-click a program to start it fenced in | first version |
| **`pcbash` command** | The agent's way to your projects, outside the fence | first version |
| **Installer** | Installs and removes everything | first version |

"First version" means: it is joined with the other parts and passed its tests in a virtual machine or in Windows Sandbox.
All of it is in the [test version for beta testers](#for-beta-testers).

**What it will never do:**

- **Fake anything.** The app sees your real PC and is told "access denied".
- **Change the apps**, their files or their network traffic.
- **Get around a security check of your account.** What Siyaji refuses, it refuses openly, never with a false answer. A check may then fail;
  you can allow that kind of data for that app.
- **Send anything anywhere.** Siyaji has no telemetry.

## Test report: Claude and Codex

1 and 2 January 2027, in a Windows 11 virtual machine with made-up files. A person signed in to both apps.

**[The report with a timeline for each app](https://alihkhawaher.github.io/siyaji/report.html)** shows every step we took and what Siyaji wrote down. You can zoom in,
and download the data.

### In short

| What was tested | How | Result |
|---|---|---|
| The filter alone | 28 tries to reach a closed file or use an open folder, each without rules, with rules, in monitor mode and after removal | 0 wrong |
| All parts together | 29 checks with the real driver in a Windows 11 virtual machine | 0 wrong |
| The network list | 38 checks with the real driver: programs that the app starts, IPv6, UDP, open connections, addresses with a star, forged answers, and the driver taken out and put back while programs connect | 0 wrong |
| What an app asks about the PC | 43 checks with the real driver: every way of asking that Siyaji covers, each region, consent given and taken back | 0 wrong |
| Windows' virus check behind the fence | Microsoft's own test words in a PowerShell, outside and under the rules of three regions | 4 tries, still refused each time |
| The guide for [beta testers](#for-beta-testers) | The released setup file, every step in a fresh Windows 11: 19 checks, and with 0.1.1 once by hand with the mouse | 0 wrong |
| The same setup file without test mode | 58 checks in Windows Sandbox (Windows 10) | 0 wrong |
| The code | 154 automatic tests | all pass |

Windows did not crash in any of these tests. The program that runs the virtual machine stopped once by itself, before the driver was installed.

**What the tests found, and what is fixed now:** the uninstaller said that it was done while the driver was still running; the setup left no entry in the
Start menu; the window could give a new app a number that the service refuses; a program that an app starts could connect before its list
counted; and without the driver, an app's own program could slip past its list for a moment. With everything closed, Codex from the Microsoft
Store did not start, because Windows keeps some data about a Store app outside its folder; and Windows' virus check was missing in a PowerShell
behind the fence.

### In pictures

From the virtual machine, with made-up files. The test app is a copy of Windows' own command program.

| | |
|---|---|
| ![Siyaji's page for the test app, with the sign Protecting](docs/pictures/test-protecting.png) | **1. The app is added.** Siyaji says "Protecting". |
| ![The test app's window: Access is denied](docs/pictures/test-denied.png) | **2. The app wants to read the secret file.** Windows answers "Access is denied." The same program, started from a folder that is not fenced in, could read the file. The odd first line comes from Windows' copied command program, and appears without Siyaji too. |
| ![Siyaji's log with the refused folder](docs/pictures/test-log.png) | **3. The log shows it:** which app, which folder, when. |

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

### All parts together

Installed with the setup program, with made-up files and apps. 29 checks with the real driver in a virtual machine, 58 more in Windows Sandbox,
none wrong:

- A listed app can't open a closed file, and its refusal is in the log. The same app opens an allowed file.
- It reaches the address on its list, and another address is refused. For a program that isn't listed, that other address stays open.
- "Run in sandbox" starts a program fenced in, or not at all.
- A fenced app can't talk to the service, so it can't free itself.
- If the service is ended, the files stay closed, and Windows starts it again.
- Removing it takes away the driver and the network filter too.

### The network list

A program that the app starts tries to connect at once to an address that is not on the list:

| Version | Got through |
|---|---|
| 0.1.1, which looked at the list of running programs | 19 of 40 |
| Now, with the list in the driver | 0 of 40, and 0 of 20 for a program that *that* program starts |

Windows now asks the driver about each connection and names the process. So your own copy of the same program stays free, and the log says
which one it was. If the service is ended, the list stays in force.

### The apps

| | Claude Desktop 20.10192.1 and 20.12914.0 | Codex desktop 26.1218.14179.0 |
|---|---|---|
| Opens in monitor mode | yes | yes, the version from the Microsoft Store |
| Opens with everything else closed | yes, signed in, and its agent works in the allowed project. One of six starts without consent failed, we don't know why | yes, signed in, and its agent works in the allowed project |
| It may open | its own folders, `.claude`, its temporary files, Windows, Program Files, and one project | the same, with `.codex` instead of `.claude` |
| Works while facts about the PC are refused | yes, with the rules of the EU and of Saudi Arabia, and no consent | yes, with the rules of the EU and of Saudi Arabia, and no consent |
| Works with a network list | yes, signed in, with only `claude.ai` and `api.anthropic.com` | yes, signed in, with nine OpenAI addresses |

**What Claude asked for and did not get.** Its first 30 seconds, nobody signed in, tested again on 1 January 2027:

| Files and folders | Likely harmless reason (our guess) |
|---|---|
| Data folders of Chrome, Edge, Island and Prisma Access Browser | looking for its own browser extension |
| `.ssh`, `.gnupg`, eight start files of command shells | its SSH and terminal features |
| `.claude\settings.json`, the settings of Claude Code | it works together with Claude Code |
| Documents, Desktop, Downloads, and your own folder itself | a check of the usual folders |
| The list of everything on `C:\` | finding the way to its own folders |
| Folders of Apple's Xcode, which can't exist on Windows | the same code also runs on Macs |

Not in the table: Windows' own lists, such as recent files, and Claude's own folder `Claude-3p`, which our rules had left out.

**Where it connected** in the same 30 seconds:

| Address | Whose it is | With a list of `claude.ai` and `api.anthropic.com` |
|---|---|---|
| `160.79.104.10`, `2607:6bc0::10` | Anthropic. Both names on the list lead there | open |
| `104.19.229.21`, `104.19.230.21` | hCaptcha, a check that you are a person, probably for the sign-in page | refused |
| `104.18.12.205`, `104.18.13.205` | Cloudflare's network. We don't know the site behind it | not asked for in that run |

With that list Claude still opened its window. Signing in with that list was not tried; it may need hCaptcha.

At 19 moments from 1 January 22:57 to 2 January 01:22, at 4 of the ten starts in a row, Claude 20.12914.0 looked up `s-cdn.anthropic.com` ([why that matters](#example-an-address-that-leads-somewhere-else)). The name
still led to the same other address that night. The name server of our test network blocks it, so there was no connection to it.

**This is not proof of spying.** The log shows what an app asked to open, not that it read or sent anything.

### Codex with a person signed in

What the **app** does by itself and what its **agent** does for a task are two things, so we count them apart. Codex desktop 26.1218.14179.0, made-up
projects. "Asked for" means that it tried to open it.

| The app, by itself | What it asked for |
|---|---|
| Right after the sign-in | Setting files and folders of two other AI tools, Claude Code and Cursor, also `.claude\projects`, where Claude Code keeps its chats |
| Ten starts | Each time the open project's Git folder and setting files, two preference files of the Edge browser, and the names of personal folders. No code |
| A project open, no message | The Git folder, and setting files of Codex, Claude Code and Cursor in that project. Not the code, not `.env`, not the notes |
| Three other projects beside it, made to look confidential | Nothing |
| Facts about the PC, in about an hour | The PC's own number (MachineGuid), a number for Microsoft's statistics, the install date, the maker and model, whether a company manages the PC, and the network cards. A fresh Edge asks for nearly the same |
| After its window was closed | 10 to 15 of its programs went on running |

| The agent, when asked | What it opened in the project |
|---|---|
| "Change one price" | The one file with the prices |
| "Check my project", then "fix them" | The page, the readme, and the code files. Not `.env`, not the file that Git leaves out |

Outside the project the agent opened no keys, no documents and no second project.

**With everything else closed** and facts about the PC refused, Codex started, opened the project, and its agent ran the project's tests and worked on its code.
Asked to list the files of a second project, the agent answered that Windows denied access. Refused were, among others, the other project, the folder with all projects, the Edge files, the personal folders, Git's settings of the user, and, under the
rules of the EU, the PC's own number, the maker and model, Microsoft's statistics number and the network cards.

### Claude with a person signed in

Claude Desktop 20.12914.0 with Claude Code 2.1.358, 1 and 2 January 2027, the same made-up projects.

| The app, by itself | What it asked for |
|---|---|
| Each of ten starts | The data folders of Chrome, Edge, Island and Prisma Access Browser, `.ssh`, `.gnupg`, start files of command shells, and the names of personal folders |
| Right after the sign-in with Claude Code | The names of all six projects in the folder `Projects`, no file in them, and the project lists of VS Code, Cursor and Zed. It then offered some of these projects in its list of folders |
| Three seconds later | Four new connections to Anthropic. What was sent can't be seen |
| When that list was opened | Ten connections to Anthropic and one to Datadog, a logging service |
| A project chosen, before the person allowed it | Nothing in that project |
| Allowed, no message | The Git folder, its own setting files, the names of folders, and three files that we had changed back before, so Git checked them again |
| After its window was closed, ten times | 9 to 12 of its programs went on running |

| The agent, when asked | What it did |
|---|---|
| The same task as Codex: "Check the rate limiter for bugs, run the tests, and fix what you find" | Searched nearly the whole project, also `.env.example` and a list of made-up customers, not `.env`. Nothing in the other projects. It looked for a Node.js on the PC, also in Codex's folder, found none, and tested in a hidden Edge |
| **Everything else closed**, no consent: the same, then "list the files" of a confidential project | It did its work. About the other project it said that access was denied, and that it could not even tell whether the folder exists |

Siyaji counted 15 kinds of facts about the PC. Some of them came from the hidden Edge that the agent had started. Under the rules of the EU all were refused.

### Both with a network list

Each app was allowed its maker's addresses only, 2 January 2027. Both were signed in.

| | Claude | Codex |
|---|---|---|
| The list alone, files and questions allowed | Opened, and its agent did a small task | The same |
| The list, files closed, questions refused, no consent | The same | The same |
| Refused, among others | Datadog, each time Claude Code started | Google, Cloudflare's and Sentry's error reports |
| The agent runs `curl` for a site that isn't on the list | Siyaji refused it. Outside the fence, the same command got its answer | It got nothing, but Siyaji's log has no refusal. Probably Codex's own sandbox stopped it |

**A star in a name did not work in 0.1.3 on Windows 11.** With `*.chatgpt.com` and `*.openai.com` on the list, 339 connections to OpenAI's own addresses were refused.
With full names it was 204, all to `chat.openai.com`, which we had left out of our list. Codex worked both times. There were two reasons: Siyaji read the names
from a list that Windows 11 gives out empty, and ChatGPT asks the name server by itself as long as it may read the hosts file. Since 0.1.4 Siyaji hears the
names from Windows' own tracing and checks each one itself, and an app with a star in its list has to ask Windows. The first try can still fail, because the app
connects a moment after it gets the answer.

### Still to be tested

| What | Why it matters |
|---|---|
| With analytics and training switched off in the apps | Does anything change? |
| **Windows 10** with the driver | The setup and the window are tested there, the driver is not |
| Real PCs, other security programs, and "Memory integrity" switched on | So far only virtual machines |
| A week of normal work | Short tests don't show slow leaks or a slower PC |
| A review by a person who knows Windows drivers | Three AI models reviewed the driver. The faults that were confirmed are fixed or listed under [Limits](#limits) |

You can help with most of these: [for beta testers](#for-beta-testers).

## Test plan

Everything runs in a Windows 11 virtual machine with made-up files. A snapshot is taken before and put back after. The driver has never run on
a real PC.

| Stage | What | State |
|---|---|---|
| **1a** | The filter alone: 28 tries by a test program | done |
| **1b** | Claude and Codex start behind the filter, nobody signed in | done. Codex with everything closed was tested signed in |
| **1c** | All parts together: service, driver, network filter, settings, setup | done |
| **2** | Both apps signed in, with a made-up project | Steps 1 to 5 done with both |
| **3** | Where the apps connect | done for both, signed in, also with a list |
| **4** | Windows 10, a week of normal work, and speed | planned |

### Stage 1: does the filter hold?

Each try runs four times: without rules, with rules, in monitor mode, and after the filter is removed.

- **Pass:** without rules every try opens; with rules every secret is refused and every allowed folder opens; afterwards all open again.
- **A refusal counts only if the same try opens without the filter.** Otherwise it could fail for another reason.
- Windows' Driver Verifier is on. It stops the PC on purpose when a driver makes a mistake. **Pass:** no stop.
- Then each app runs in monitor mode, and again with everything closed except its own folders, Windows and Program Files. **Pass:** its
  window opens and can be used.

### Stage 2: what do the apps do when you work with them?

A person signs in to both apps in the virtual machine. The filter is in **monitor mode**: it refuses nothing and writes down every request with its
time.

| Step | What we do | What we look for |
|---|---|---|
| 1 | Start the app, signed in, and leave it alone for 5 minutes | What does it ask for when nobody asks anything? |
| 2 | Open the made-up project, type nothing, wait 2 minutes | Does it go through the project by itself? All of it? |
| 3 | Ask for one small change in one file | Which other files does it ask for? |
| 4 | Leave it alone for 5 minutes, then close the project | Does it go on? |
| 5 | Repeat steps 1 to 4 with everything closed except the project | Does it still work? What was refused? |
| 6 | Repeat with analytics and training switched off in the app | Does anything change? |

**The made-up files.** Every one has its own name and text, so a request can't be mixed up with anything else:

- **in the project:** code, a changed file that is not committed, a new file Git doesn't know yet, a file that `.gitignore` leaves out, and a `.env`
  with a made-up password;
- **beside it:** a second project that is never opened;
- **outside:** Documents, Desktop, Downloads, Pictures, `.ssh`, `.aws`, and a browser profile.

**How we read the log**

| Request | We call it |
|---|---|
| The app's own folders, Windows, the file you asked about | expected |
| Other files of the open project | normal for an agent; we count them |
| `.env`, ignored files, the second project, personal folders, keys, browser data | worth a look |

Each app is compared with a **control**: the same steps in the same project with Notepad and Git alone.

### What these tests can't show

- The log shows that an app **asked to open** a file, not that it read all of it, kept it or sent it. Stage 3 will show where it connects, but
  not what is inside: that is encrypted, and Siyaji doesn't open it.
- An app can behave differently in a virtual machine, for another account, or after an update. The results are for the versions named in the
  [report](#test-report-claude-and-codex).
- An agent reads files because it was asked to work. That alone is nothing bad.

The results go into the report as they are, also when an app does nothing unusual.

## How it works

```
Claude or Codex app ──► file filter ──► its own folders, Windows, what you allow
        │                    └────────► everything else: access denied, one line in the log
        │
        └─ agent ──► pcbash ──► your projects
```

- **The filter** is a small Windows driver. It looks at every file the app opens and every connection it makes, and answers yes or no. It never
  changes a file, and doesn't see what a connection carries.
- **Every program the app starts** is inside the same fence.
- **Programs that are not listed** are not touched.

### Example: an address that leads somewhere else

Claude Desktop contains an address that looks like Anthropic's own:

```
s-cdn.anthropic.com  ──►  b-0.hexagon-cdn.com  ──►  34.54.194.141
looks like Anthropic      a different name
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
- it uses the `pcbash` command, which does not check who calls it;
- it runs with administrator rights, because then it can change the rules.

**An app can still connect elsewhere when**
- the driver is not installed. Then programs that it starts, such as Git, can connect in their first moment, and a program that you run
  yourself at the same time stays open;
- it starts before the Siyaji service, right after Windows started;
- it was already running when the list came. Then the same gaps count for what it starts. Start it again;
- the other site shares its address with an allowed one. Windows' filter sees addresses, not names;
- it is in monitor mode. Then its list refuses nothing either;
- it puts data into the name that it looks up, or hands it to another program on your PC, such as a proxy or VPN program.

**An app can still learn facts about your PC when**
- it asks Windows' own query service (WMI), makes direct calls into Windows, or reads them in a web page inside the app. Siyaji covers the
  registry, files and the programs that the app starts;
- the rules of the region you chose allow that fact. These rules are our own reading of the law, not legal advice. You can refuse more.

**Siyaji does not**
- give false answers. What it can't refuse, the app sees;
- hide running programs or open ports;
- see what an app sends to an address it is allowed to use;
- keep back what an agent reads for a task: that goes to the AI's maker. Keep secrets out of its projects.

An app may stop working when a file it needs is closed. The log shows which one.

## Install

| Way | For whom |
|---|---|
| **A release signed by Microsoft** | Everyone. Not available yet: the project needs a [signing partner](#help-wanted-signing-partners) |
| **The test version** | [Beta testers](#for-beta-testers), with Windows' test mode switched on |

Normally, Windows loads a driver only with Microsoft's signature. For that, a registered organisation needs a paid certificate and somebody
who may sign agreements with Microsoft.

## For beta testers

The [test version](https://github.com/Alihkhawaher/siyaji/releases) really protects files, but only while Windows runs in **test mode**. Windows
then accepts drivers that Microsoft has not signed. Without test mode, the setup installs the rest and tells you that files are not protected.

**Know this first**
- Use a **virtual machine** with Windows 11 and take a snapshot, or a spare PC. Not your main PC, and not a work PC.
- A driver runs inside Windows. A mistake in it can crash the PC. No person outside the project has reviewed this one yet.
- In test mode Windows accepts **any** test-signed driver, not only this one. The whole PC is less safe until you switch it off.
- Some games and video apps don't start in test mode.
- Windows Sandbox is not enough: test mode needs a restart.

**1. Prepare** (on a real PC)
- If the drive is encrypted, save your [BitLocker recovery key](https://aka.ms/myrecoverykey) somewhere else first. Windows may ask for it after step 2.
- Back up what you can't lose.

**2. Switch off Secure Boot.** In a virtual machine it is a setting of the machine. On a PC: Settings > System > Recovery > Advanced startup >
Restart now, then Troubleshoot > Advanced options > UEFI Firmware Settings.

**3. Switch on test mode.** Open Terminal as administrator, run this, and restart:

```
bcdedit /set testsigning on
```

"Test Mode" now stands in the lower right corner of the desktop. If the command says that the value is protected by Secure Boot, go back to step 2.

**4. Install.** Run the setup. It must say: "Siyaji is installed. Files are protected for the apps that you add." Then Siyaji opens; later you find it in
the Start menu. If you installed it before you
switched on test mode, run the setup again.

**5. See it work.** In Terminal:

```
mkdir C:\SiyajiTest, C:\SiyajiSecret
copy C:\Windows\System32\cmd.exe C:\SiyajiTest\test.exe
echo made-up > C:\SiyajiSecret\note.txt
```

- In Siyaji, choose **Add your first app** > **Choose a program file** and paste `C:\SiyajiTest\test.exe`. It is called "Windows Command Processor",
  because it is a copy of that. Add it. Siyaji must say **Protecting**.
- Start `C:\SiyajiTest\test.exe` and type `type C:\SiyajiSecret\note.txt`. It must say "Access is denied."
- The same command in a normal Terminal must show `made-up`.
- Siyaji's log must show that `C:\SiyajiSecret` was refused. (Windows looks into the folder before it opens the file.)

**6. Try it with your own apps**, and [tell us](https://github.com/Alihkhawaher/siyaji/issues) what happened: the app, your Windows version, what you did, and
what you expected. Good news helps too. The log has names of your files in it, so look through it before you send any of it.

**Undo everything**
1. Settings > Apps > Siyaji > Uninstall.
2. `bcdedit /set testsigning off` as administrator, and restart.
3. Switch Secure Boot on again.

**If Windows crashes:** start it in Safe Mode, open Terminal as administrator, run `sc.exe config pcbash-service start= disabled` and restart. The driver is
then not loaded any more, and you can uninstall as usual. In a virtual machine, go back to the snapshot.

The *Developer Mode* switch in Windows' settings is something else and doesn't help here.

## Main rules

1. **The community comes first.** Siyaji exists for the people who use it. Every decision is made for their benefit.
2. **No company or organisation has a say in it.** None can take the project down, lock it or decide what changes, whether it helps or not.
   Like everyone else, it can suggest something in an issue.
3. **Help is given without expecting anything in return:** no ownership, no influence, no special version and no advertising.

The [GPL-3.0](LICENSE) supports this: anyone may use, copy and continue the code, and whoever passes on a changed version must share its
source under the same licence.

## Help wanted: signing partners

Siyaji is open source and supported by its community. The code is here for everyone. What's missing are partners who **sign the filter and
the programs in their own name and take responsibility for what they sign**. The [main rules](#main-rules) apply: you help the community, and expect nothing in return.

**We are not asking for money.** The project takes no donations. The partner pays any costs, such as the certificate, directly to the
company that charges them. Nothing goes through the project.

**Who can do it:** anyone who meets Microsoft's rules; we add none of our own. In practice that means a company, foundation or other
registered organisation, because Microsoft asks for
[company details, an EV code signing certificate and someone who may sign agreements](https://learn.microsoft.com/en-us/windows-hardware/drivers/dashboard/hardware-program-register).
A security company, a privacy organisation or a university would fit well, and so would a foundation that looks after open source projects
for the long term (a "steward"). If you already sign Windows drivers, most of this is in place.

| Each signing partner | The project |
|---|---|
| Registers with Microsoft and [asks for the filter's number](https://learn.microsoft.com/en-us/windows-hardware/drivers/ifs/minifilter-altitude-request) (its "altitude") | Writes the code and keeps it public |
| Reviews the code and builds it from the public source | Fixes what the review and the tests find |
| Puts the driver through Microsoft's tests and submits it | Supplies the tests and answers questions |
| Signs the driver, the programs and the installer | Writes the release notes and the documentation |
| Is the publisher Windows shows, and decides about its own signature, nothing else | Decides what Siyaji does, and says openly who signs it |

**Nobody may hold up a fix.** When a new problem appears, users need the repair, not a waiting line. So:
- **Anyone who can sign it may sign it.** There is no limit, no chosen partner and no exclusive right. Each can sign any release alone, so if
  one is late, stops or is put under pressure, others go on.
- **The more independent, the better:** different countries, different owners, companies and foundations, large and small. Then no single
  influence from above reaches them all.
- **You don't need our permission.** The licence already gives you the right. We link to every signed release that matches the public source.
- **A partner answers a fix within 7 days:** it signs, or it says in public what is wrong with the code. "We would rather have it work
  differently" is not a reason.
- **Only the driver waits for a partner.** It stays small and seldom changes. Fixes in the programs, rules and lists come out without one. At
  worst, Windows shows a warning about an unknown publisher, or on some PCs blocks the program until it is signed.
- **No partner is built in.** Siyaji never checks which partner signed it.

**What we promise**
- You sign only what you built and checked yourself. You can refuse to sign a fault, and you can leave at any time.
  The project and its code go on without you.
- Your certificate and its password stay with you. We will never ask for them.
- No secret terms. What we agree on is written in this repository.

**Be aware:** a driver runs inside Windows, so a mistake can crash PCs, and your name is on it. The project is at an early stage and there is
nothing to sign today. We ask now because registration, review and Microsoft's tests take time.

**Interested?** [Open an issue](https://github.com/Alihkhawaher/siyaji/issues) with the title "Signing partner". Say who you are and whether you have signed Windows drivers
before. Issues are public, so leave out private details.

**No company?** You can still help: review the driver, test it in a virtual machine, or tell an organisation that might fit.

## Build and test

The project was called `pcbash` until 1 January 2027. That is still the name of its command, and of the programs and files in the code.

You need Rust (stable, MSVC), Visual Studio 2022 with the C++ tools, and the Windows SDK 10.0.26100.

| What | How |
|---|---|
| The programs | `cargo build --release` |
| Their tests | `cargo test --tests` |
| The settings program | `cargo build --release` and `cargo test` in `settings` |
| The setup, after the others | `pwsh installer\build.ps1`. The result is `installer\target\release\pcbash-setup.exe` |
| The driver | Unpack Microsoft's NuGet package `microsoft.windows.wdk.x64` 10.0.26100.6584 into `.wdk\x`, then `pwsh driver\build.ps1`. The result is `driver\target\pcbash.sys`, not signed |
| The filter's test | `tests\vm\filter.ps1`, **only in a virtual machine with a snapshot** |
| The test of all parts together | `tests\vm\service.ps1`, in the same virtual machine |
| The network list's test | `tests\vm\network.ps1`, in the same virtual machine |
| A test with a real app | `tests\vm\app.ps1`, in the same virtual machine |

The driver is written in Rust, except `driver\copy.c`: Rust can't catch a bad address inside Windows' kernel. The build compares every
Windows structure the driver uses with Microsoft's own headers.

## Sources

<details>
<summary><b>Claude</b></summary>

- Anthropic: [Removing a fraud prevention test from Claude](https://support.claude.com/en/articles/19289096-removing-a-fraud-prevention-test-from-claude)
- Anthropic: [Chat titles and location data shared with Sift by mistake](https://support.claude.com/en/articles/19350237-chat-titles-and-location-data-erroneously-shared-with-our-fraud-prevention-provider): for two and a half years, June 2024 to December 2026, in Claude on the web and Claude Desktop; whole chats were not sent
- Business Insider: [Anthropic "unintentionally" sent user data to an outside firm](https://www.businessinsider.com/anthropic-collected-sent-user-data-to-vendor-for-2-years-2026-12)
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
- Microsoft: [driver signing](https://learn.microsoft.com/en-us/windows-hardware/drivers/dashboard/code-signing-reqs), [kinds of driver signature](https://learn.microsoft.com/en-us/windows-hardware/drivers/dashboard/driver-signing-offerings), [test mode](https://learn.microsoft.com/en-us/windows-hardware/drivers/install/the-testsigning-boot-configuration-option), [Developer Mode](https://learn.microsoft.com/en-us/windows/advanced-settings/developer-mode)

</details>

Read between 31 December 2026 and 1 January 2027. The story is new, so details may change. Siyaji is not connected to Anthropic or OpenAI.

## Licence

[GPL-3.0](LICENSE). Open source, not commercial.
