# StellarConvert: product context

## What it is
A very light converter for the files people have: pictures and iPhone photos, PDF, music, videos, documents, tables
and data, archives and subtitles. One small desktop app (Rust + Tauri 2, one plain HTML/CSS/JS interface drawn by the
system's webview) that takes many files at once and turns each into the format you need, on your own computer. The
converting side of the Stellar family, next to StellarHub and StellarVisor; its look, settings, languages, licence and
updates are theirs.

## Users
- **People with a file in the wrong format**: an iPhone photo a form won't take, a WAV too big to send, a CSV that
  should be an Excel sheet, a video that should be a GIF. They want to drop it, press one button and find the new file
  next to the old one, without a website that keeps a copy.
- **People with many files**: a folder of photos to shrink, an album to turn into MP3, a set of documents into Word.
  They want it all at once, the same options for all, and to see what was saved.
- **Tinkerers and developers**: JSON to YAML, CSV to JSON, subtitles shifted by two seconds, an archive repacked;
  keyboard shortcuts for all of it.
- Languages: the interface is written in English and translated into the same eight languages as StellarHub (Español,
  Português (Brasil), Italiano, Français, 简体中文, 日本語, Русский); it follows the system by default.

## Surfaces
- **Convert**: empty, a welcome with a place to drop files and the kinds it converts; with files, the list (each file
  with what it becomes on a chip, then its progress and result) and the right panel (what the selected files, or all of
  them, become; that kind's options; where new files go; the button). The left panel shows the list by kind (a click
  selects that kind), where new files go, and the last conversions.
- **Formats**: everything it reads and what each one can become, by kind, with search.
- **History**: what was converted, by day, with open and show in folder.
- Start screen (the boot overlay): the mark, the planet breathing, its arrows trading places, a light along the ring.

## Brand commitments (StellarHub's, pinned by the owner)
- Space, galaxy, stellar: the animated starfield, the deep-space palette and the nebula wash stay.
- Coral `#FF7A66` and ice `#9ED6FF` are the accents.
- StellarHub's planet-with-orbit mark is the identity; in StellarConvert the planet is coral with two arrows trading
  places on it, the ice ring around it (src/img/logo.svg). No moon.
- Unbounded (display) + Onest (text), both bundled. StellarHub's Orbital sounds.

## Constraints
- Light above all: a small installer, a quick start, nothing loaded that the work does not need (pdf.js only with the
  first PDF; FFmpeg only for sound and video, and never bundled).
- Never touch the originals; never replace a file; never leave half a file. Write only where the person said.
- Must stay fast on integrated GPUs: transform and opacity only, decoration slows down when idle, no new
  backdrop-filter on large areas; the progress bars repaint only themselves.
- Writing: sentence case, no ALL-CAPS labels (format names are names, in capitals: JPG, MP3), no emojis in the UI, no
  purple gradients.
- Layouts are designed for 1100 x 700 CSS px and must not wrap badly or overlap there.
- Nothing is faked in the app: what cannot be done says so (a conversion the catalog does not offer is not offered; a
  file that needs FFmpeg says so and how to get it).
