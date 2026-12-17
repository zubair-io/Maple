"""Score registered Portra positive sRGB patches against the Rust example.

Run python3 src/scripts/portra_study.py manifest.json. Each JSON list row has
scene, split (fit/dev/blind), ev, directory (A–E study output), reference
(registered 8-bit sRGB PNG), sha256 (reference), and patches (mapping from
patch id to [left, top, right, bottom] with exclusive upper bounds).
Paths resolve relative to the manifest. Use a single split per invocation.
This is a colour diagnostic. Only independent film scans support fidelity claims.
"""
import argparse
import hashlib
import json
from collections import defaultdict
from pathlib import Path

import colour
import numpy as np
from PIL import Image

from compare_images import _lab


def patch_lab(path, size, boxes):
    with Image.open(path) as image:
        if image.size != size or image.mode != "RGB":
            raise ValueError(f"Expected registered RGB at {size} in {path}")
        means = []
        for left, top, right, bottom in boxes:
            if not (0 <= left < right <= size[0] and 0 <= top < bottom <= size[1]):
                raise ValueError(f"Invalid patch bounds for {path}")
            patch = image.crop((left, top, right, bottom))
            linear = colour.cctf_decoding(np.asarray(patch) / 255.0, function="sRGB")
            means.append(linear.mean(axis=(0, 1)))
    return _lab(colour.cctf_encoding(np.array(means), function="sRGB"))


def score(manifest):
    rows = json.loads(manifest.read_text())
    splits = {row["split"] for row in rows}
    if len(splits) != 1 or not splits <= {"fit", "dev", "blind"}:
        raise ValueError("Provide exactly one split")
    scenes = defaultdict(dict)
    references = set()
    settings = set()
    for row in rows:
        scene, ev = row["scene"], row["ev"]
        directory = manifest.parent / row["directory"]
        reference = manifest.parent / row["reference"]
        digest = hashlib.sha256(reference.read_bytes()).hexdigest()
        if digest != row["sha256"] or digest in references:
            raise ValueError(f"Incorrect or repeated reference hash for {reference}")
        references.add(digest)
        recipe = json.loads((directory / "recipe.json").read_text())
        settings.add(tuple(recipe[k] for k in (
            "experiment", "profile", "sites", "subcells", "cloud_um", "grain", "seed"
        )))
        if len(settings) != 1 or recipe["ev"] != ev or ev in scenes[scene]:
            raise ValueError(f"Inconsistent experiment or duplicate exposure at {scene}/{ev}")
        size = recipe["width"], recipe["height"]
        names = sorted(row["patches"])
        if not names:
            raise ValueError("No patches")
        boxes = [row["patches"][name] for name in names]
        target = patch_lab(reference, size, boxes)
        by_arm = {}
        for arm in "ABCDE":
            candidate = patch_lab(directory / f"{arm}.png", size, boxes)
            delta = colour.delta_E(target, candidate, method="CIE 2000")
            by_arm[arm] = (delta, candidate - target)
        scenes[scene][ev] = (names, by_arm, recipe["raw"])

    results = {}
    for scene, bracket in scenes.items():
        if set(bracket) != set(range(-3, 5)):
            raise ValueError(f"Incomplete exposure bracket for {scene}")
        if len({(tuple(names), raw) for names, _, raw in bracket.values()}) != 1:
            raise ValueError(f"Patch IDs or RAW anchor changed for {scene}")
        results[scene] = {}
        for arm in "ABCDE":
            errors = [bracket[ev][1][arm] for ev in range(-3, 5)]
            delta, residual = map(np.asarray, zip(*errors))
            steps = np.diff(residual[1:6], axis=0)
            results[scene][arm] = {
                "mean_deltaE_by_ev": dict(zip(range(-3, 5), delta.mean(axis=1).tolist())),
                "mean_deltaE": float(delta[1:6].mean()),
                "p95_deltaE": float(np.percentile(delta[1:6], 95)),
                "trajectory_rms": float(np.sqrt(np.mean(np.sum(steps**2, axis=2)))),
            }
    means = {
        arm: float(np.mean([scene[arm]["mean_deltaE"] for scene in results.values()]))
        for arm in "ABCDE"
    }
    return {"split": splits.pop(), "scene_balanced_deltaE": means, "scenes": results}


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("manifest", type=Path)
    print(json.dumps(score(parser.parse_args().manifest), indent=2, allow_nan=False))
