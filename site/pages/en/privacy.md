Benteveo runs on your Mac. There is no account, no telemetry and no server of ours. This page says what it reads, what it keeps and what can leave your computer.

Last changed on December 27, 2026.

## What it reads

**The screen, only while the bar is open.** It reads the names, texts and buttons of the app in front. When an app doesn’t describe itself, it uses a picture of that window. The picture is used for that step and never saved.

**The microphone, only while it is on.** A model on your Mac turns what you say into text. The audio never leaves your Mac and is never saved.

It doesn’t read password fields or the apps and sites on your blocked list.

## What it keeps on your Mac

| What | Where |
|---|---|
| Your settings | `config.json` |
| What it learned about you | `memory.json` |
| How each model did in the test | `models.json` |
| What it did for each request, with the names of the buttons it pressed. Not what you wrote, what it typed or any pictures | `log/actions.jsonl` |
| The certificate the app is signed with | `signing` |
| The keys you add | The macOS keychain |

The files are in `~/Library/Application Support/Benteveo`. In Settings, under Privacy, you can clear the log or erase everything.

It is made never to keep passwords, codes, payment details or IDs in its memory. If you ask it to remember one, it says no.

## What can leave your Mac

**To the company behind the model you choose, if it runs somewhere else.** For example, Anthropic if you choose Claude, Google if you choose Gemini or OpenAI if you use Codex. With each request it receives:

- What you ask Benteveo, typed or spoken. Not the audio.
- What the window in front shows: the name of the app, the title, the address if it is a web page, the texts, the fields, the buttons and the menus. If an email or a document is open, what it says too.
- A picture of that window, with anything on top of it, if the app doesn’t describe what it shows.
- The facts from your memory that fit the request, unless you turn that off in Settings, under Memory.

You can choose another model just to find things in the picture. If that one runs somewhere else, its company receives the picture and what to look for in it.

It doesn’t get what is in password fields, or anything from blocked apps and sites. Benteveo shows you this list and asks you to accept it before you use a model from that company, and keeps it in view in Settings. What the company does with that data is in its own policy.

Some programs on your Mac also offer models that run in the cloud, such as the Ollama ones that end in `cloud`. Benteveo treats them as outside models. If you add a server of your own that passes requests on to a company, that company gets the same data.

With a model that runs on your Mac, none of this leaves.

**To GitHub.** Once a day Benteveo asks which is the latest version. It sends nothing about you, though GitHub sees your IP address, as with any website. You can turn this off in Settings, under About.

**When you install or update.** The source code comes from GitHub, and its parts come from crates.io and npm. If Rust or Node are missing, they come from their official sites.

**To the sites you ask it to open.** The same as if you opened them yourself.

## This website

It has no cookies, no analytics and nothing loaded from other companies. If you change the theme, that choice is saved in your browser. It is hosted on GitHub Pages, and [GitHub records visitors’ IP addresses](https://docs.github.com/en/pages/getting-started-with-github-pages/what-is-github-pages#data-collection) for security.

## Changes and questions

If this policy changes, the new version is published here and in the changelog. Questions go to [GitHub](https://github.com/Lautaro005/benteveo/issues), which is public: don’t include private data.
