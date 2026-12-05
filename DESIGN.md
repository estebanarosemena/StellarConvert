---
name: StellarConvert
description: StellarHub's Orbital design system (observatory glass), with a list of files and what they become.
inherits: StellarHub DESIGN.md (src/css/stellar.css is its base.css, copied as it is)
frame: StellarVisor's (one left panel, the content on the right, the three sections at the panel's foot)
---

# StellarConvert design system

## Overview
Everything StellarHub promises holds here: the sky is alive (starfield, nebula wash, shooting stars, the warp of a
view change), the work sits on dark lit glass in front of it, the brand lives in the details. `src/css/stellar.css`
is StellarHub's `base.css`, unchanged; `src/css/convert.css` adds StellarConvert's pieces with tokens only.

## The frame (StellarVisor's)
- One left panel on every screen (`#side`, 300 px, narrower by dragging its edge down to 220, hidden with `Ctrl B`),
  flat on the sky: the list by kind with counts (a click selects that kind), where new files go, the last conversions,
  and the three sections (Convert, Formats, History) in a row at its foot. While it is hidden the sections sit small in
  the top bar.
- The content is large on the right (`#views`), up to 12 px from the window's edges, so the sky shows around it.
- The top bar: the brand, the search (`Ctrl K`), sound and settings, the window's buttons (the window is frameless).
  In a plain browser a dashed ice chip says *Preview*.

## Convert
- **Empty**: one glass page with the greeting (*Convert anything*), *Add a folder* and *Add files*, a large dashed
  drop area, and the eight kinds as cards (each with what it reads); a card opens Formats at that kind.
- **With files**: two glass panels side by side, the list and the right panel (300–360 px).
- **A row**: a check, the file's icon (a thumbnail for pictures), its name and size, then *FROM → TO*: the source
  format in faint capitals, an arrow, and the target on a coral pill chip with a chevron (a menu of every target).
  While it runs a thin coral bar and the percentage; done, a green check, the new size and how much smaller or bigger;
  failed, the reason in the bad colour. Actions appear on hover. Selected rows are washed in coral at 8 %.
- **The right panel**: *Convert to* and who it speaks about (*All 12 files*, *The 3 selected files*); the targets as
  square chips grouped by kind (the chosen one filled with the coral gradient of a primary button, one some files have
  outlined); *Result* (one each, or all in one PDF or archive) when it applies; that kind's options as segmented
  controls and toggles; where new files go; a warning card when FFmpeg is missing; and at the foot the primary button
  with the count and `Ctrl Enter`.
- **The run**: a foot under the list (*Converting 3 of 12*, a bar, *Stop all*) and the taskbar's progress; the end is
  a toast with what was saved and *Show*.

## Formats and History
Pages on the same glass as StellarVisor's: a large display title, a one-line summary, then sections. Formats: a search
field, a segmented control of kinds, and per kind a list (name, extensions, an arrow, the targets as small chips, an
FFmpeg or system chip where it applies). History: one list per day (*Today*, *Yesterday*, then the date), each row with
its name, *FROM → TO*, the new size and how much it saved, the time, open and show in folder; a file that is not there
any more is dimmed.

## Motion and sound
StellarHub's springs: rows arrive with a short rise, a finished row's result slides in, views change with the warp of
the stars (forward rushes, back eases), the palette and menus scale in from 94–98 %. Sounds by group: adding files
starts a scan, a run's end is success or error, the chips and segmented controls tick, nothing plays on every
progress step.
