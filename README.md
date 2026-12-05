<div align="center">

# 🪐 StellarConvert

**A very light converter for your files.**
Pictures and iPhone photos, PDF, music, videos, documents, tables, archives and subtitles: drop them on the window,
choose what they become, and they are converted on your own computer, many at once. Nothing is uploaded.

[![License: GPL v3](https://img.shields.io/badge/license-GPLv3-FF7A66.svg)](LICENSE)
![Windows | macOS | Linux](https://img.shields.io/badge/Windows%20%7C%20macOS%20%7C%20Linux-9ED6FF.svg)
![Rust + Tauri 2](https://img.shields.io/badge/Rust-Tauri%202-F4C26B.svg)
[![Release](https://img.shields.io/github/v/release/estebanarosemena/StellarConvert?color=7FE0B4)](https://github.com/estebanarosemena/StellarConvert/releases/latest)

**[📂 Everything it converts](FORMATS.md)** · **[⬇️ Download](https://github.com/estebanarosemena/StellarConvert/releases/latest)** · **[📝 What's new](CHANGELOG.md)**

![StellarConvert: drop any file, over bands of the formats it reads and what it makes of them](docs/img/home.png)

<table>
<tr>
<td width="33%"><img src="docs/img/convert.png" alt="Each file with what it becomes, and the panel that chooses it" width="100%"></td>
<td width="33%"><img src="docs/img/formats.png" alt="Formats: everything it reads and what each one can become" width="100%"></td>
<td width="33%"><img src="docs/img/history.png" alt="History: what was converted, by day" width="100%"></td>
</tr>
<tr>
<td align="center"><sub>Each file with what it becomes</sub></td>
<td align="center"><sub>Formats: everything it reads and what each one can become</sub></td>
<td align="center"><sub>History: what was converted, by day</sub></td>
</tr>
</table>

</div>

## 📑 Contents

- [What it is](#-what-it-is)
- [What it converts](#-what-it-converts)
- [How it works](#-how-it-works)
- [Languages](#-languages)
- [Getting started](#-getting-started)
- [Updates](#-updates)
- [Keyboard shortcuts](#-keyboard-shortcuts)
- [Privacy](#-privacy)
- [How it's built](#-how-its-built)
- [Contributing](#-contributing)
- [License and credits](#-license-and-credits)

## ✨ What it is

StellarConvert is the converting side of the Stellar family, next to [StellarHub](https://github.com/estebanarosemena/StellarHub)
and [StellarVisor](https://github.com/estebanarosemena/StellarVisor): one small app that turns the files you have into
the format you need, without a website that keeps a copy of them and without a heavy suite.

It has **StellarHub's look**, on purpose: the same deep-space palette, the starfield, the glass panels, the same
curves, sounds and fonts, and the same settings, languages and updates. It is built with **Rust and Tauri 2**, so the
installer is a few megabytes and it starts in a moment.

## 🔁 What it converts

| Kind | Reads | Becomes |
| --- | --- | --- |
| **Pictures** | PNG, JPEG, WebP, GIF, BMP, ICO, TIFF, TGA, QOI, Netpbm, Radiance HDR, SVG, iPhone HEIC | Any of the picture formats, or a PDF (one page each, or all in one). Size, turn and a background for transparency |
| **PDF** | `.pdf` | Its pages as PNG, JPEG or WebP (72, 150 or 300 dpi), its text, or several PDFs merged into one |
| **Sound** | MP3, WAV, FLAC, AAC/M4A, Ogg, Opus, AIFF, WMA, AMR, AC-3, MKA | Any of them, with FFmpeg |
| **Video** | MP4, MOV, MKV, WebM, AVI, WMV, FLV, 3GP, MPEG, TS, OGV | MP4, WebM, MKV, MOV, AVI, a GIF, or just the sound, with FFmpeg |
| **Documents** | Markdown, HTML, text, Word (`.docx`) | Markdown, HTML, text and Word, headings, lists, links and tables kept |
| **Tables and data** | CSV, TSV, Excel (`.xlsx`, `.xls`), ODS, JSON, JSON Lines, YAML, TOML, XML | Any of them: nested data is flattened into columns for a table, a table becomes a list of objects |
| **Archives** | ZIP, 7-Zip, TAR, TAR.GZ | Any of them; and **any file** can be packed into a ZIP, 7z, TAR or TAR.GZ, one each or all in one |
| **Subtitles** | SRT, WebVTT, ASS/SSA, LRC, YouTube SBV | Any of them, every line shifted by the seconds you say |

The full list, with every extension and every target, is in [FORMATS.md](FORMATS.md).

**FFmpeg.** Sound and video are converted by [FFmpeg](https://ffmpeg.org), a free program. StellarConvert looks for
one you already have (next to it, on the system, Homebrew on macOS); on Windows it can download it for you once from
the [BtbN builds](https://github.com/BtbN/FFmpeg-Builds) on GitHub (about 90 MB), checked against their published
SHA-256. Everything else needs nothing extra.

**iPhone photos.** HEIC is decoded by the system: on Windows with Microsoft's *HEIF Image Extensions* (and *HEVC Video
Extensions*), on macOS by the system itself. No codec is bundled.

## ⚙️ How it works

- **Drop** files or whole folders on the window, or add them with `Ctrl O` (a folder: `Ctrl Shift O`). On Windows the
  installer adds *Convert with StellarConvert* to the right-click menu.
- Each file gets **what it becomes** on a chip: the last choice for that format, or a sensible one. Click the chip to
  change one file; select several (click, `Ctrl`, `Shift`, or a kind in the left panel) and the panel on the right
  changes them all, with the options that kind has (size, turn, frames per second, separator, encoding, line ends,
  shift, compression).
- **Convert** (`Ctrl Enter`). Several files are converted at the same time (half of your processor by default; sound and
  video one at a time, since FFmpeg already uses every core). Each row shows its progress, then the new file's size and
  how much smaller or bigger it is; *Open* and *Show in folder* are a click away.
- **The originals are never changed.** The new files go next to them, or into a folder you choose; a file that is
  already there is never replaced: the new one gets a number, `photo (2).jpg`. A conversion that fails or is stopped
  leaves nothing half-made behind.
- **History** keeps what you converted, by day, with what moved or was deleted since dimmed. **Formats** lists
  everything it reads and what each one can become, with search.

## 🌍 Languages

English, Español, Português (Brasil), Italiano, Français, 简体中文, 日本語 and Русский: the same eight as StellarHub. It
follows the system's language by default and can be changed in *Settings > Language*. Translations live in
[`src/i18n/`](src/i18n/): one JSON file per language and area, with the rules and glossary in its README.

## 🚀 Getting started

Download it from [Releases](https://github.com/estebanarosemena/StellarConvert/releases/latest):

- **Windows**: `StellarConvert_x.y.z_x64-setup.exe`, StellarHub's kind of installer in eight languages (for you only,
  with no administrator rights, or for every user), or `StellarConvert_x.y.z_x64-portable.exe` to run it without
  installing.
- **macOS**: the `.dmg` (macOS 11 or later).
- **Linux**: the `.deb` or the `.AppImage`.

To look at the interface without building anything, serve `src/` and open it in a browser; there it has sample files
and its "conversions" only move the bars (it says so in the top bar):

```sh
cd src
python -m http.server 47822 --bind 127.0.0.1
```

`http://127.0.0.1:47822/?sample` starts with the sample files in the list.

To build the app you need [Rust](https://rustup.rs) (and, on Windows, the MSVC build tools; on Linux WebKitGTK's
development packages); then:

```sh
npx @tauri-apps/cli@2 dev      # run it
npx @tauri-apps/cli@2 build    # the program and Tauri's own bundles in src-tauri/target/release
cargo test --manifest-path src-tauri/engine/Cargo.toml   # the converter's own tests (FFmpeg's are skipped without it)
```

The Windows installer of the releases is made from the built program with Inno Setup and Python (Pillow) by
`packaging/build-installer.ps1`, as the release workflow does.

## 🔄 Updates

StellarConvert updates itself from this repository's [releases](https://github.com/estebanarosemena/StellarConvert/releases),
with StellarHub's rules: it asks GitHub for the latest release when it opens and every 6 hours (*Settings > Updates*
turns that off); a major version shows a window with the release notes, a minor one installs quietly the next time it
opens (where that needs no Windows prompt), a patch waits in *Settings > Updates*. The installer is downloaded only
from this repository's release files, and checked before anything runs: its SHA-256 and its **Ed25519 signature**,
which binds the file name, the version and the exact bytes. Conversions still running have to finish or be stopped
first. The portable program, macOS and Linux are told about the new version and offered its download page.

## ⌨️ Keyboard shortcuts

| Keys | Does |
| --- | --- |
| `Ctrl K` | Search formats, files in the list, conversions and actions |
| `Ctrl O` | Add files |
| `Ctrl Shift O` | Add a folder |
| `Ctrl Enter` | Convert |
| `Ctrl A` | Select every file in the list |
| `↑` `↓` `Space` `Delete` | Move through the list, select, remove from the list |
| `Esc` | Clear the selection, close what is open |
| `Ctrl 1` `Ctrl 2` `Ctrl 3` | Convert, Formats, History |
| `Ctrl B` | Hide or show the left panel |
| `Ctrl ,` | Settings |

## 🔒 Privacy

StellarConvert has **no account, no telemetry and no ads**, and converts on your computer: your files are never
uploaded. It reads only the files you give it and writes only new files, where you said. It goes online for two things
only: checking GitHub for a new version of itself, and, when you ask, downloading FFmpeg. See [PRIVACY.md](PRIVACY.md).

## 🛠 How it's built

- **The converter** (`src-tauri/engine`, the `stellar-engine` crate): pure Rust, tested on its own. Pictures with
  [image](https://github.com/image-rs/image), WebP with libwebp, SVG with [resvg](https://github.com/linebender/resvg);
  PDF written by hand and merged with [lopdf](https://github.com/J-F-Liu/lopdf); tables with
  [calamine](https://github.com/tafia/calamine) and [rust_xlsxwriter](https://github.com/jmcnamara/rust_xlsxwriter);
  Markdown with [pulldown-cmark](https://github.com/pulldown-cmark/pulldown-cmark); Word, HTML and subtitles read and
  written by its own code; ZIP, 7-Zip and TAR with [zip](https://github.com/zip-rs/zip2),
  [sevenz-rust2](https://github.com/hasenbanck/sevenz-rust2) and [tar](https://github.com/alexcrichton/tar-rs). Every new file
  is written to a hidden temporary file beside its place and published only when it is complete, never over a file
  that is there.
- **The app** (`src-tauri/src`): Tauri 2. The queue of conversions (`jobs.rs`), FFmpeg found or downloaded
  (`ffmpeg.rs`), iPhone photos through the system (`photo.rs`: WIC on Windows, `sips` on macOS), updates
  (`update.rs`), sounds (`sound.rs`). It keeps a list of what you gave it, so the interface can read only those files
  and write only beside them or in a folder you chose.
- **PDF pages as pictures** are drawn in the interface by [pdf.js](https://mozilla.github.io/pdf.js/) (`js/pdfweb.js`).
- **Interface**: plain HTML, CSS and JavaScript with no framework (`src/`), drawn by the system's webview.
  `css/stellar.css` is StellarHub's design system, copied as it is; `css/convert.css` is StellarConvert's own.
- `node tools/check.mjs && node tools/test.mjs` checks the interface (scripts parse, nothing points to a missing file,
  one version everywhere, every sentence translated into every language). Releases are built on GitHub from this
  repository (`.github/workflows/build.yml`), never on a personal computer.

The design rules are in [DESIGN.md](DESIGN.md) and the product's in [PRODUCT.md](PRODUCT.md).

## 🤝 Contributing

Ideas, bug reports and improvements are welcome: open an issue or a pull request. Keep to the design system
(`css/stellar.css` comes from StellarHub and is not edited here) and run `node tools/check.mjs` before you send it.
Corrections to the translations from native speakers are especially welcome ([`src/i18n/`](src/i18n/)).

## 📜 License and credits

Created by **Esteban Arosemena** and **Claude**.

StellarConvert is free software: you can redistribute it and/or modify it under the terms of the
**GNU General Public License v3.0**. See [LICENSE](LICENSE).

Built with [Tauri](https://tauri.app) (MIT / Apache-2.0), the Rust libraries listed in `src-tauri/engine/Cargo.toml`
(each under its own licence: MIT, Apache-2.0, BSD or zlib), [pdf.js](https://github.com/mozilla/pdf.js) (Apache-2.0, see
`src/vendor/pdfjs/LICENSE`), the [Material Icon Theme](https://github.com/material-extensions/vscode-material-icon-theme)
icons (MIT, see `src/icons/LICENSE`) and the [Unbounded](https://github.com/googlefonts/unbounded) and
[Onest](https://github.com/simpals/onest) fonts (SIL Open Font License 1.1). FFmpeg is not part of StellarConvert: it is
a separate program (LGPL/GPL) that StellarConvert runs when it is on your computer.

Sounds: StellarHub's **Orbital** set (CC0) and the family's additions; the list is in
[`src/sounds/CREDITS.json`](src/sounds/CREDITS.json).
