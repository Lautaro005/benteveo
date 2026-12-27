## Install

Open Terminal, paste this and press Return:

```
curl -fsSL https://lautaro005.github.io/benteveo/install.sh | sh
```

You need macOS 14 or later and 4 GB free while it builds. It has been tested on Apple silicon. On Intel Macs it should build too, but nobody has tried it yet.

The installer checks what your Mac is missing and asks before downloading anything:

- **Apple’s Command Line Tools.** Apple shows its own window for this one.
- **Rust**, about 100 MB, and **Node**, about 50 MB. They stay in Benteveo’s own folder and don’t change your Terminal.

Then it downloads the source code of the latest version, builds it, signs it with a certificate that is created on your Mac and copies it to Applications. The installer never asks for your password, though Apple’s window might.

You can [read the script](https://github.com/Lautaro005/benteveo/blob/main/install.sh) before running it.

## Choose a model

Benteveo needs a model to think with. It doesn’t bring one: you choose it, and you can change it whenever you want in Settings, under Models.

**On your Mac.** Install the [Llama app](https://llama.app), [LM Studio](https://lmstudio.ai) or [Ollama](https://ollama.com), and download a model there. Nothing Benteveo sees leaves your Mac. Settings recommends one for the memory your Mac has. With 16 GB, the one that did best in the tests is Nemotron 3.5 Bolt E4B.

**Somewhere else.** Connect Claude Code or Codex with the account you already use, a key from Anthropic, OpenAI, Gemini or CheaperInference, or any OpenAI-compatible server. With each request, your data goes to that company: what you ask, what is in the window in front, sometimes a picture and the facts from your memory that fit. Before you use one, Benteveo shows you the list and asks you to accept it. It is all in [Privacy](privacy.html).

Each model has its own license. Check it before you use it at work.

## Give it permissions

The first time you open it, Benteveo explains two macOS permissions and takes you to where you turn them on:

- **Accessibility**, to read the buttons in your apps and press them.
- **Screen Recording**, to notice when the screen changes and see what an app doesn’t describe.

Microphone is only for talking, and optional. Updates keep the permissions you gave.

## Ask for something

Press Command Shift Space in any app, write what you want and press Return. For example:

- Open Calculator and work out 12 times 8
- Create a folder called Taxes in Documents
- Fill in the form with my name and send it

You see a yellow cursor go to each thing, with a note of what it is doing. While it works you can add or change something in the same bar. Click outside the bar or press Esc to close it.

It answers in the language you write in, even if the app is in another one.

## Have it show you

With “Show me where”, Benteveo doesn’t press anything. It points at each button and waits for you to press it.

## Stop it

- Press the Stop button in the bar.
- Press Esc twice.
- Press the shortcut that opens the bar.
- Move the mouse or type. It lets go at once, and you choose if it continues.

## What it always asks first

Before sending, publishing, buying, deleting, installing, changing an account or using the terminal, it shows what it is about to do and waits. You can’t turn that off.

It also asks before writing over text that was already there and before opening a site you didn’t mention. Those two can be turned off in Settings, under Behavior.

It never reads or fills in passwords.

## Talk to it

You need a model on your Mac that can hear, such as LFM3 Omni 2B, which you can get in the Llama app. It takes about 3 GB. Its license isn’t open source: a company making over 10 million dollars a year needs a different one.

Hold the shortcut while you talk, or press the microphone in the bar. While it listens, the microphone is yellow. By voice you can stop it or say no, but to allow something you need the mouse or the keyboard.

It can also read its answers to you. Turn that on in Settings, under Voice.

## What it remembers

When a task ends, it writes down what will help another day: how you like things done, which app you use for what, the nicknames you give to files. It learns only from what you write and what you correct, never from a page, an email or the screen.

Everything is in Settings, under Memory. You can edit it, delete it, export it or turn learning off. You can also write “remember that…” or “forget that…” in the bar.

## Block apps and sites

Password managers, crypto wallets and a list of banks are blocked from the start. Benteveo doesn’t read them or touch them. Add your own bank if it isn’t there, in Settings, under Privacy.

## Update

Benteveo checks for new versions once a day and tells you in its menu. It downloads and builds the new one while you keep using it, then asks to restart. If something fails, the version you had keeps working.

You can also check by hand in Settings, under About, or paste the install command again.

## Uninstall

This removes the app and what was downloaded to build it. Your settings and memory stay:

```
curl -fsSL https://lautaro005.github.io/benteveo/install.sh | sh -s -- --uninstall
```

Add `--all` to remove your settings, memory and log too. If you added keys, they stay in the macOS keychain with the name Benteveo until you delete them.

## If something goes wrong

- **It says a permission is missing, but it is on.** Turn Benteveo off and on again in System Settings, under Privacy & Security, and restart it.
- **It found no model.** Open the Llama app, LM Studio or Ollama and check that a model is downloaded.
- **The model takes a while.** The first request loads it into memory. If every step is slow, try a smaller one.
- **It doesn’t find a button.** Some apps don’t describe theirs. A model that can find things in a picture helps: Settings tells you which ones can.
- **The installation stopped.** The last lines say why, and the details are in `~/Library/Caches/Benteveo/build/log.txt`.

If it is something else, [report it on GitHub](https://github.com/Lautaro005/benteveo/issues). Don’t include passwords or private data.
