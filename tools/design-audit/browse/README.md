# Browse design audit

Puts every screen of the Transit "browsing folders" design beside the same screen in the app, so the two can be compared screen by screen and the differences tracked to zero (#6699).

## Run it

```bash
W=/tmp/browse-audit
tools/design-audit/browse/run.sh design "$W"          # design pictures + fixture.json
tools/design-audit/browse/run.sh mac "$W" 2-after     # Mac captures, labelled by run
tools/design-audit/browse/run.sh report "$W" "$W/site" # the audit page
```

- `design` copies the prototype from `$TRANSIT_BROWSE` (default `~/Projects/_Transit/browse`) into the work folder, builds it with its own `build.py`, and renders each screen in `screens.json` at the desktop, tablet and phone sizes with Playwright (from `src/web/node_modules`). It also writes the prototype's photo data to `fixture.json`.
- `mac` makes the photo library from the design's own pictures and data (`make-fixture.py`: JPEG and HEIC files with the prototype's capture times and cameras in EXIF, and sidecars with its ratings, flags, labels and edits), makes an unsandboxed copy of the Debug `Maple.app` under its own identifier (`audit-copy.sh`), and launches that copy once per screen. The copy never shares preferences, recent folders or caches with the Maple you use. Each launch passes the screen's `app` state from `screens.json` in `MAPLE_DESIGN_AUDIT`, which `AppShell+DesignAudit.swift` (Debug only) applies before it writes a `ready` file. The window is captured with `screencapture -l`, which works while it sits behind other windows. Build the app first (CLAUDE.md § Build & test — Apple); pass a different `.app` as the fourth argument, and one screen id as the fifth (`""` for the default app). The app runs in the background so it never takes the keyboard, which draws selection and sidebar highlights in their inactive style. A state the hook can't apply yet (a filter, a menu, a view) is written to `<screen>.notes` beside the capture, and the report shows it, so a screen is never marked fixed from a capture that doesn't show it.
- `report` builds the page: per platform and screen, the design, the first run ("before"), the latest run ("after"), a rough pixel distance for each, and the hand audit from `audit.json`, which sets each screen's status.

## Keeping it honest

The pixel distance only shows a trend. A screen's status comes from the differences listed in `audit.json`: update the list from the new captures after every fix, and mark a difference `fixed` only when the latest capture shows it.

The fixture has no RAW files, so RAW names end in `.JPG` and RAW + JPEG pairs show as single photos. Those differences come from the fixture and are not listed.
