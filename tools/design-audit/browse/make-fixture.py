#!/usr/bin/env python3
"""Stage the design's photo library as a real folder tree the app can open.

    make-fixture.py <design dir> <fixture.json> <destination root>

Each prototype photo becomes a JPEG (HEIC for the prototype's HEIC files) with
the prototype's capture date, camera and exposure in EXIF, and a sidecar that
carries its rating, flag, colour label and, for an edited photo, an exposure
edit. RAW files can't be synthesised, so a RAW in the design is a JPEG here:
kind and pair badges are the one known difference this fixture causes.
"""

import json
import shutil
import subprocess
import sys
from pathlib import Path

CAMERAS = {
    "xt5": ("FUJIFILM", "X-T5", "XF16-55mmF2.8 R LM WR"),
    "ip": ("Apple", "iPhone 16 Pro", "iPhone 16 Pro back triple camera 6.765mm f/1.78"),
    "m3": ("Hasselblad", "L2D-20c", "24.0 mm f/2.8"),
    "z8": ("NIKON CORPORATION", "NIKON Z 8", "NIKKOR Z 100-400mm f/4.5-5.6 VR S"),
    "a7": ("SONY", "ILCE-7RM5", "FE 35mm F1.4 GM"),
}

SIDECAR = """<?xpacket begin="\ufeff" id="W5M0MpCehiHzreSzNTczkc9d"?>
<x:xmpmeta xmlns:x="adobe:ns:meta/">
  <rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
    <rdf:Description rdf:about=""
      xmlns:xmp="http://ns.adobe.com/xap/1.0/"
      xmlns:crs="http://ns.adobe.com/camera-raw-settings/1.0/"
      xmlns:papp="http://ns.justmaple.app/photo/1.0/"{attrs}/>
  </rdf:RDF>
</x:xmpmeta>
<?xpacket end="w"?>
"""


def folder_path(folders: dict, key: str | None) -> Path:
    if not key:
        return Path()
    return folder_path(folders, folders[key].get("up")) / folders[key]["name"]


def sidecar(photo: dict) -> str | None:
    candidates = (
        f'xmp:Rating="{photo["stars"]}"' if photo.get("stars") else None,
        f'papp:Flag="{photo["flag"]}"'
        if photo.get("flag") in ("pick", "reject")
        else None,
        f'papp:ColorLabel="{photo["label"]}"' if photo.get("label") else None,
        'crs:Exposure2012="0.5"' if photo.get("ed") else None,
    )
    attrs = [a for a in candidates if a]
    if not attrs:
        return None
    return SIDECAR.format(attrs="".join(f"\n      {a}" for a in attrs))


def stage_photo(design: Path, folder: Path, photo: dict) -> None:
    stem = photo["stem"]
    source = design / "img" / f"l{photo['img']}.jpg"
    is_heic = photo.get("kind") == "heic"
    target = folder / f"{stem}.{'HEIC' if is_heic else 'JPG'}"
    if is_heic:
        subprocess.run(
            ["sips", "-s", "format", "heic", str(source), "--out", str(target)],
            check=True,
            capture_output=True,
        )
    else:
        shutil.copyfile(source, target)
    make, model, lens = CAMERAS[photo["cam"]]
    day = photo["iso8"].replace("-", ":")
    subprocess.run(
        [
            "exiftool",
            "-q",
            "-overwrite_original",
            f"-DateTimeOriginal={day}:00",
            f"-CreateDate={day}:00",
            f"-Make={make}",
            f"-Model={model}",
            f"-LensModel={lens}",
            f"-ISO={photo['iso']}",
            f"-FNumber={photo['f']}",
            f"-ExposureTime={photo['sh']}",
            f"-FocalLength={photo['mm']}",
            str(target),
        ],
        check=True,
    )
    xmp = sidecar(photo)
    if xmp:
        (folder / f"{stem}.xmp").write_text(xmp, encoding="utf-8")


def main() -> None:
    design, fixture_json, dest = (Path(a) for a in sys.argv[1:4])
    data = json.loads(fixture_json.read_text())
    folders = {k: v for k, v in data["folders"].items() if not v.get("mac")}
    if dest.exists():
        shutil.rmtree(dest)
    for key in folders:
        (dest / folder_path(folders, key)).mkdir(parents=True, exist_ok=True)
    for photo in data["photos"]:
        if photo["folder"] in folders:
            stage_photo(design, dest / folder_path(folders, photo["folder"]), photo)
    print(dest)


if __name__ == "__main__":
    main()
