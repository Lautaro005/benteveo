<p align="center">
  <a href="https://lautaro005.github.io/benteveo/"><img src="site/media/og-en.png" width="820" alt="Ask your Mac. Watch it happen. Benteveo."></a>
</p>

[Español](README.es.md) · [Website](https://lautaro005.github.io/benteveo/) · [Guide](https://lautaro005.github.io/benteveo/docs.html) · [Changelog](CHANGELOG.md)

# Benteveo

A free, open source app that works your Mac with a cursor you can see, or shows you where to click. You ask for something in the bar, by typing or talking, and it does it in front of you.

[![Benteveo fills in a form and asks before sending it](site/media/film-en.webp)](https://lautaro005.github.io/benteveo/)

- **It asks first.** Before sending, publishing, buying, deleting, installing, changing an account or using the terminal. The app’s code enforces it, not the model.
- **You can stop it at any moment.** With the Stop button, Esc twice or the shortcut. If you move the mouse or type, it lets go.
- **Your model, your choice.** Llama, LM Studio or Ollama on your Mac, and nothing it sees leaves. Or Claude Code, Codex, Anthropic, OpenAI, Gemini, CheaperInference and OpenAI-compatible servers. With one of these, your data goes to that company: before you use it, the app shows you [which data](https://lautaro005.github.io/benteveo/privacy.html).
- **No account and no telemetry.** Its memory and its log are files on your Mac that you can read and delete.
- **Six languages.** English, Spanish, Portuguese, French, Italian and German.

## Install

Paste this in Terminal:

```sh
curl -fsSL https://lautaro005.github.io/benteveo/install.sh | sh
```

It needs macOS 14 or later and 4 GB free while it builds. The [script](install.sh) checks what is missing, explains it and asks before downloading anything. Then it builds Benteveo on your Mac and puts it in Applications. Tested on Apple silicon.

You also need a model. The [guide](https://lautaro005.github.io/benteveo/docs.html#choose-a-model) says how to get a free one.

## Update

Benteveo checks for new versions once a day and tells you. Update from Settings, under About, or paste the same command again. Your settings, your memory and the permissions you gave stay the same.

## What is new

The [changelog](CHANGELOG.md) has every version, in English and Spanish.

## Measured

On an M1 Pro with 16 GB, with Nemotron 3.5 Bolt E4B running on the same Mac:

| | |
|---|---|
| Opening the bar | 51 ms |
| First action without a model, like “open Calculator” | 9 ms |
| First action with the model | 962 ms |
| Each step after that | about 2 s |
| Stopping, at its slowest | 15 ms |
| Test tasks done right | 30 of 30 |

The details, what fell short and what is still untested are in [docs](docs) (in Spanish).

## Work on the code

It is made with Rust, [Tauri](https://tauri.app) and React. You need Rust 1.90, Node 24 and Apple’s Command Line Tools.

```sh
npm ci --prefix app
sh scripts/build.sh
```

| | |
|---|---|
| `crates/core` | The agent, the safety rules, the models and the memory. It doesn’t touch the Mac |
| `crates/macos` | Reading the screen, the cursor, the keyboard, the mouse and the sound |
| `app` | The windows and what joins everything |
| `locales` | Every text, one file per language |
| `site` | The website |

```sh
cargo test --workspace            # the core
npm test --prefix app             # the windows
npm run test:site --prefix app    # the website
sh scripts/check-install.sh       # the installer, in a separate folder
```

**To add a language,** copy `locales/en.json`, translate it and add it to `crates/core/src/i18n.rs`. The tests say if something is missing.

**To publish a version,** change the number in `Cargo.toml` and in the files `scripts/check-version.sh` names, and add its entry to the changelog in both languages. When it reaches `main`, the tag and the release are created on their own.

## Security and privacy

Read the [security policy](SECURITY.md) and the [privacy policy](https://lautaro005.github.io/benteveo/privacy.html). To report a vulnerability, use [private reporting](https://github.com/Lautaro005/benteveo/security/advisories/new).

## License

[Apache 2.0](LICENSE). The Archivo typeface has the [OFL license](app/src/fonts/OFL.txt) and the Phosphor icons, MIT. Benteveo doesn’t include any model: you download them and each one has its own license.
