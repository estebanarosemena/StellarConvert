# Changelog

All notable changes to StellarConvert. Versions follow [Semantic Versioning](https://semver.org): small fixes are
patches (1.0.x), new things and medium changes are minor versions (1.x.0), and a big step is a major version (2.0.0).

## [Unreleased] - 1.0.0

The first version: the converting side of the Stellar family, with StellarHub's look, settings, languages and updates.

### Added
- **Pictures**: PNG, JPEG, WebP, GIF, BMP, ICO, TIFF, TGA, QOI, Netpbm, Radiance HDR and SVG in; any of them out, or a
  PDF (one page each, or all in one, at the picture's size, A4 or Letter). Size (the longer side at most 4K, 1920, 1280
  or 640 px, never bigger), turn, the photo's own orientation, a background for transparency, quality for JPEG and WebP,
  ICO with every size, animated GIFs.
- **iPhone photos** (HEIC, HEIF), decoded by the system: Windows' WIC with Microsoft's HEIF extensions, macOS itself.
- **PDF**: its pages as PNG, JPEG or WebP at 72, 150 or 300 dpi (in a folder "name (pages)"), its text, several PDFs
  merged into one.
- **Sound and video** with FFmpeg: found next to the program, on the system or in Homebrew, chosen by hand, or (on
  Windows) downloaded once from GitHub and checked. Video presets (smaller, balanced, best quality), sound bitrate,
  without sound, GIFs with their frames per second, just the sound of a video.
- **Documents**: Markdown, HTML, text and Word (.docx), from any to any, headings, lists, links, tables and code kept.
- **Tables and data**: CSV and TSV (the separator guessed), Excel (.xlsx, .xls), ODS, JSON, JSON Lines, YAML, TOML and
  XML, from any to any; nested data flattened into columns, Excel written with a bold, frozen header. Separator,
  indentation, encoding and line ends.
- **Archives**: ZIP, 7-Zip, TAR and TAR.GZ repacked; any files packed into one, with a compression level.
- **Subtitles**: SRT, WebVTT, ASS/SSA, LRC and YouTube SBV, from any to any, every line shifted by the seconds you say.
- **Many at once**: a queue that converts several files together (half of the processor by default, set in
  Settings), sound and video one at a time; progress on each row, in the run's foot and on the taskbar; stop one or all.
- **Never over a file**: new files go next to the originals or into a folder you choose, are written under a temporary
  name and appear only when complete, and a name that is taken gets a number.
- **Formats** (everything it reads and what each one can become, with search) and **History** (by day, open and show
  in folder, what moved dimmed).
- The search (`Ctrl K`) over actions, targets, formats, the list and the history; menus; keyboard shortcuts.
- Eight languages, StellarHub's settings and themes, light mode, sounds; updates from GitHub, signed.
- A Windows installer like StellarHub's with *Convert with StellarConvert* in the right-click menu, a portable program,
  a macOS `.dmg`, and Linux `.deb` and `.AppImage`.
