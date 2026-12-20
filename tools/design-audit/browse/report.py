#!/usr/bin/env python3
"""Build the browse design audit page: each design screen beside the app.

    report.py <work dir> <site dir>

<work dir> holds design/<form>/<screen>.png from design-export.cjs and
app/<run>/<platform>/<screen>.png from the capture scripts. The page shows,
per platform and screen, the design, the first app capture ("before"), the
latest one ("after"), a pixel distance for each, and the differences and
their status from audit.json beside this script.
"""

import html
import json
import re
import shutil
import subprocess
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
PLATFORMS = {
    "mac": ("Mac", "desktop"),
    "ipad": ("iPad", "tablet"),
    "iphone": ("iPhone", "phone"),
    "android": ("Android phone", "phone"),
}
STATUS_WORDS = {
    "match": "Matches",
    "close": "Close",
    "differs": "Differs",
    "missing": "Missing in the app",
    "pending": "Not captured yet",
}


def to_jpeg(src: Path, dst: Path, width: int) -> None:
    dst.parent.mkdir(parents=True, exist_ok=True)
    subprocess.run(
        ["magick", str(src), "-resize", f"{width}x", "-quality", "82", str(dst)],
        check=True,
    )


def distance(a: Path, b: Path) -> float | None:
    """Root-mean-square distance (0 to 1) of the two pictures at 378 px wide."""
    cmd = [
        "magick",
        "(",
        str(a),
        "-resize",
        "378x245!",
        ")",
        "(",
        str(b),
        "-resize",
        "378x245!",
        ")",
        "-colorspace",
        "Gray",
        "-metric",
        "RMSE",
        "-compare",
        "-format",
        "%[distortion]",
        "info:",
    ]
    out = subprocess.run(cmd, capture_output=True, text=True, check=False)
    try:
        return float(
            out.stdout.strip() or out.stderr.strip().split("(")[-1].rstrip(")")
        )
    except ValueError:
        return None


def runs(work: Path) -> list[str]:
    root = work / "app"
    names = [p.name for p in root.iterdir() if p.is_dir()] if root.exists() else []
    return sorted(
        names, key=lambda n: (int(m.group()) if (m := re.match(r"\d+", n)) else 0, n)
    )


def esc(text: str) -> str:
    return html.escape(str(text), quote=True)


def main() -> None:
    work, site = Path(sys.argv[1]), Path(sys.argv[2])
    screens = json.loads((HERE / "screens.json").read_text())["screens"]
    audit = json.loads((HERE / "audit.json").read_text())
    all_runs = runs(work)
    if site.exists():
        shutil.rmtree(site)
    (site / "img").mkdir(parents=True)

    sections, summary = [], []
    for platform, (pname, form) in PLATFORMS.items():
        plat_audit = audit.get("platforms", {}).get(platform, {})
        if not plat_audit:
            continue
        rows = []
        for s in screens:
            if form not in s["forms"]:
                continue
            entry = plat_audit.get("screens", {}).get(s["id"], {})
            status = entry.get("status", "pending")
            design = work / "design" / form / f"{s['id']}.png"
            shots = [
                (r, work / "app" / r / platform / f"{s['id']}.png")
                for r in all_runs
                if (work / "app" / r / platform / f"{s['id']}.png").exists()
            ]
            before = shots[0] if shots else None
            after = shots[-1] if len(shots) > 1 else None
            width = 1200 if form != "phone" else 500
            figs = []
            if design.exists():
                to_jpeg(design, site / "img" / form / f"{s['id']}-design.jpg", width)
                figs.append(("Design", f"img/{form}/{s['id']}-design.jpg", None, ""))
            for label, shot in (("Before", before), ("After", after)):
                if not shot:
                    continue
                run, path = shot
                rel = f"img/{platform}/{s['id']}-{run}.jpg"
                to_jpeg(path, site / rel, width)
                d = distance(design, path) if design.exists() else None
                notes = path.with_suffix(".notes")
                caveat = (
                    notes.read_text().strip().replace("\n", "; ")
                    if notes.exists()
                    else ""
                )
                figs.append((f"{label} · {run}", rel, d, caveat))
            diffs = entry.get("differences", [])
            open_count = sum(1 for d in diffs if d.get("status") != "fixed")
            summary.append((pname, s, status, open_count, len(diffs)))
            fig_html = (
                "".join(
                    f"<figure><figcaption>{esc(lbl)}"
                    + (
                        f' <span class="d">distance {dist:.3f}</span>'
                        if dist is not None
                        else ""
                    )
                    + (
                        f' <span class="d">capture shows only part of the state: {esc(cav)}</span>'
                        if cav
                        else ""
                    )
                    + f'</figcaption><img loading="lazy" src="{esc(src)}" alt="{esc(lbl)}: {esc(s["title"])}"></figure>'
                    for lbl, src, dist, cav in figs
                )
                or '<p class="none">No pictures yet.</p>'
            )
            diff_html = (
                "".join(
                    f'<li class="{esc(d.get("status", "open"))}"><b>{"Fixed" if d.get("status") == "fixed" else "Open"}</b> {esc(d["what"])}'
                    + (f" <i>{esc(d['note'])}</i>" if d.get("note") else "")
                    + "</li>"
                    for d in diffs
                )
                or "<li>No differences listed yet.</li>"
            )
            anchor = f"{platform}-{s['id']}"
            rows.append(
                f'<section class="screen" id="{anchor}"><header><h3>{esc(s["title"])}</h3>'
                f'<span class="st {status}">{esc(STATUS_WORDS.get(status, status))}</span>'
                f'<span class="cnt">{open_count} open of {len(diffs)}</span></header>'
                f'<div class="figs n{len(figs)} {form}">{fig_html}</div><ul class="diffs">{diff_html}</ul></section>'
            )
        note = plat_audit.get("note", "")
        sections.append(
            f'<section class="plat" id="{platform}"><h2>{esc(pname)}</h2>'
            + (f'<p class="note">{esc(note)}</p>' if note else "")
            + "".join(rows)
            + "</section>"
        )

    table = "".join(
        f'<tr><td>{esc(p)}</td><td><a href="#{esc(platform_key(p))}-{esc(s["id"])}">{esc(s["title"])}</a></td>'
        f'<td><span class="st {st}">{esc(STATUS_WORDS.get(st, st))}</span></td><td>{o} of {n}</td></tr>'
        for p, s, st, o, n in summary
    )
    counts = {k: sum(1 for x in summary if x[2] == k) for k in STATUS_WORDS}
    headline = audit.get("headline", "Browse screens against the Transit design")
    page = TEMPLATE.format(
        headline=esc(headline),
        lede=esc(audit.get("lede", "")),
        updated=esc(audit.get("updated", "")),
        runs=esc(", ".join(all_runs) or "none yet"),
        total=len(summary),
        match=counts["match"],
        close=counts["close"],
        differs=counts["differs"] + counts["missing"],
        pending=counts["pending"],
        table=table,
        sections="".join(sections),
    )
    (site / "index.html").write_text(page, encoding="utf-8")
    print(site / "index.html")


def platform_key(name: str) -> str:
    return next(k for k, (n, _) in PLATFORMS.items() if n == name)


TEMPLATE = """<!DOCTYPE html>
<html lang="en"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>Maple browse design audit</title>
<meta name="claude:search" content="An audit page that puts each screen of an app's photo browser beside its design: the design picture, the app before and after the fixes, a distance score, and a list of differences with their status. Laid out as a dark contact sheet, one platform at a time.">
<link rel="preconnect" href="https://fonts.googleapis.com">
<link href="https://fonts.googleapis.com/css2?family=Lato:wght@300;400;700;900&family=JetBrains+Mono:wght@500&display=swap" rel="stylesheet">
<style>
:root{{color-scheme:dark;--base:#1c1917;--side:#211e1b;--raised:#262524;--line:#39342f;--ink:#dddad8;--ink2:rgba(221,218,216,.76);--ink3:rgba(221,218,216,.64);--active:#e2574c;--changed:#e0a93c;--done:#4fb37a}}
:root[data-theme=light]{{color-scheme:light;--base:#ececec;--side:#e4e4e4;--raised:#f6f6f6;--line:#d2d2d2;--ink:#141414;--ink2:rgba(20,20,20,.76);--ink3:rgba(20,20,20,.64);--active:#a8361f;--changed:#8a5a12;--done:#276b44}}
*{{box-sizing:border-box;min-width:0}}
body{{margin:0;background:var(--base);color:var(--ink);font:17px/1.55 Lato,system-ui,sans-serif;overflow-x:clip}}
main{{max-width:1600px;margin:0 auto;padding:32px clamp(16px,3vw,32px) 96px}}
h1{{font-weight:300;font-size:clamp(40px,5vw,64px);line-height:1.06;margin:0 0 12px;letter-spacing:-.015em}}
.lede{{color:var(--ink2);max-width:70ch;margin:0 0 8px}}
.meta{{color:var(--ink3);font-size:15px;margin:0 0 32px}}
.tally{{display:flex;flex-wrap:wrap;gap:12px 40px;margin:0 0 32px}}
.tally div{{font:300 40px/1 Lato}} .tally span{{display:block;font:400 15px/1.4 Lato;color:var(--ink3);margin-top:6px}}
.scroll{{overflow-x:auto}}
table{{border-collapse:collapse;width:100%;font-size:15px}}
td,th{{text-align:left;padding:8px 12px 8px 0;border-bottom:1px solid var(--line)}}
th{{font:900 11px/14px Lato;letter-spacing:.12em;text-transform:uppercase;color:var(--ink3)}}
a{{color:inherit}}
.st{{font:700 13px/16px Lato;white-space:nowrap}}
.st::before{{content:"";display:inline-block;width:8px;height:8px;border-radius:50%;margin-right:6px;background:var(--ink3)}}
.st.match::before{{background:var(--done)}} .st.close::before{{background:var(--changed)}} .st.differs::before,.st.missing::before{{background:var(--active)}}
.plat{{margin-top:64px}} h2{{font:300 40px/44px Lato;margin:0 0 8px}}
.note{{color:var(--ink2);max-width:80ch}}
.screen{{border-top:1px solid var(--line);padding:24px 0}}
.screen header{{display:flex;flex-wrap:wrap;align-items:baseline;gap:8px 20px;margin-bottom:12px}}
h3{{font:400 20px/26px Lato;margin:0}} .cnt{{color:var(--ink3);font-size:15px}}
.figs{{display:grid;gap:12px;grid-template-columns:repeat(auto-fit,minmax(min(100%,420px),1fr))}}
.figs.phone{{grid-template-columns:repeat(auto-fit,minmax(min(100%,240px),320px))}}
figure{{margin:0}} figure img{{width:100%;display:block;background:#141210}}
figcaption{{font:700 13px/16px Lato;margin:0 0 6px}} .d{{font:500 13px/16px 'JetBrains Mono',monospace;color:var(--ink3);margin-left:8px}}
.diffs{{margin:16px 0 0;padding:0;list-style:none;max-width:110ch}}
.diffs li{{padding:6px 0;font-size:15px;line-height:21px;color:var(--ink2)}}
.diffs b{{font:700 13px/16px Lato;display:inline-block;width:52px;color:var(--active)}}
.diffs li.fixed b{{color:var(--done)}} .diffs i{{color:var(--ink3);font-style:normal}}
.none{{color:var(--ink3)}}
@media(max-width:600px){{td,th{{padding-right:8px}}}}
</style></head><body><main>
<h1>{headline}</h1>
<p class="lede">{lede}</p>
<p class="meta">Updated {updated} · app runs: {runs}</p>
<div class="tally"><div>{total}<span>screens audited</span></div><div>{match}<span>match</span></div><div>{close}<span>close</span></div><div>{differs}<span>differ or missing</span></div><div>{pending}<span>not captured yet</span></div></div>
<div class="scroll"><table><thead><tr><th>Platform</th><th>Screen</th><th>Status</th><th>Open differences</th></tr></thead><tbody>{table}</tbody></table></div>
{sections}
</main></body></html>
"""

if __name__ == "__main__":
    main()
