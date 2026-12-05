# Privacy

StellarConvert runs on your computer and converts your own files there. It has **no account, no telemetry, no
analytics and no ads**, and it never sends anything about you, your files or what you do with them to its author or to
anyone else. **Your files are never uploaded**: every conversion happens on your computer.

## What it reads and writes
- StellarConvert reads only the files you give it: the ones you drop on its window, choose in its dialog, open it with
  (*Convert with StellarConvert*, or a drop on its icon), or that are inside a folder you added that way.
- It writes **only new files**: next to the originals, or in a folder you chose. The originals are never changed, and a
  file that is already there is never replaced (the new one gets a number). A new file is written under a hidden
  temporary name beside its place and appears only once it is complete, so a conversion that fails or is stopped
  leaves nothing behind.
- iPhone photos are decoded by your system (Windows' WIC or macOS's `sips`) into a temporary picture in your user's
  temporary folder, deleted once it is converted.
- It keeps, on your computer only: your settings, the history of what you converted (names, sizes and where the new
  files are; *Settings > Conversion* turns it off, and History can be cleared), the last target chosen for each format,
  and the options of the right panel (the webview's local storage); in its data folder, the folders you chose for new
  files, the list of files it made (so History can open them), where FFmpeg is if you chose one, and FFmpeg itself if it
  downloaded it.

## When StellarConvert goes online
**Updates.** When it opens and every 6 hours, StellarConvert asks GitHub (`api.github.com`) for the latest release of
this repository, with no account and nothing about you beyond what any web request carries (your IP address, to
GitHub). If you install an update, the installer comes from this repository's release files on `github.com` (and the
GitHub hosts it redirects to), is checked (SHA-256 and the author's signature) and runs; nothing is sent.
*Settings > Updates > Check for updates automatically* turns the check off.

**FFmpeg.** Only when you press *Download FFmpeg* (Windows): it asks GitHub (`api.github.com`) for the latest stable
build of [BtbN/FFmpeg-Builds](https://github.com/BtbN/FFmpeg-Builds), downloads it from GitHub's release files, checks
it against the SHA-256 that release publishes, and keeps only `ffmpeg.exe` and its licence. Nothing is sent.

Nothing else: a link you click opens in your browser, and that is your browser's request, not StellarConvert's. The
window's content security policy keeps it to StellarConvert's own files.
