#!/usr/bin/env python3
"""Read-only Mavic 4 Pro Wi-Fi panorama qualification tool (#5877).

Enumerates canonical camera names through HEAD requests, not HTTP autoindex.
The USB reference/index is never an input. Download validation uses MapleDJI.
"""

import argparse
import concurrent.futures
import hashlib
import http.client
import json
import re
import shutil
import subprocess
import time
import uuid
from pathlib import Path
from urllib.parse import parse_qs, urlsplit

HOST = "192.168.2.1"
CAMERA_INDICES = range(1000)
CAPTURE_INDICES = range(10000)
SOURCE_INDICES = range(1, 10000)
COVERAGE = (
    "Canonical four-digit capture folders within detected plain DCIM/DJI_NNN "
    "directory prefixes. Orphan prefixes without corresponding DCIM directories, "
    "custom camera directory names, and wider numeric names are not covered."
)
SOURCE_COVERAGE = (
    "Every canonical PANO_NNNN.DNG name from 0001 through 9999 is checked, "
    "including gaps. A first missing file is never treated as the end."
)


def request_path(storage, path):
    if storage not in (0, 1, 2) or not re.fullmatch(
        r"DCIM/(?:[A-Za-z0-9_.-]+/)*[A-Za-z0-9_.-]*", path
    ):
        raise ValueError("Invalid storage or DCIM path")
    if any(part in (".", "..") for part in path.split("/")):
        raise ValueError("Relative paths are not allowed")
    # DJI's server does not decode percent-encoded slashes in the path query.
    return f"/v2?storage={storage}&path={path}"


def classify(storage, path, status, headers):
    if status == 404:
        return None
    if path.endswith("/") and status == 301:
        redirect = urlsplit(headers.get("location", ""))
        query = parse_qs(redirect.query)
        if (
            redirect.scheme != "http"
            or redirect.netloc != HOST
            or redirect.path != "/v2/"
            or query != {"storage": [str(storage)], "path": [path]}
        ):
            raise RuntimeError("Unrecognized directory redirect")
        return {"path": path}
    if not path.endswith("/") and status == 200:
        length = int(headers.get("content-length", "-1"))
        content_type = headers.get("content-type", "").split(";")[0].strip()
        if length <= 0 or content_type != "application/octet-stream":
            raise RuntimeError("Invalid original-file HEAD metadata")
        return {
            "path": path,
            "bytes": length,
            "etag": headers.get("etag"),
            "last_modified": headers.get("last-modified"),
        }
    raise RuntimeError(f"Unexpected HTTP {status}; discovery is incomplete")


def probe(storage, path):
    for attempt in range(2):
        connection = http.client.HTTPConnection(HOST, 80, timeout=4)
        try:
            connection.request(
                "HEAD", request_path(storage, path), headers={"Connection": "close"}
            )
            response = connection.getresponse()
            response.read()
            headers = {key.lower(): value for key, value in response.getheaders()}
            return classify(storage, path, response.status, headers)
        except (OSError, http.client.HTTPException):
            if attempt:
                raise
        finally:
            connection.close()


def require_control(storage):
    if probe(storage, "DCIM/") is None:
        raise RuntimeError(
            "No accessible DCIM directory; an empty scan cannot be qualified"
        )


def scan(storage, label, paths):
    found = []
    started = time.monotonic()
    with concurrent.futures.ThreadPoolExecutor(max_workers=4) as pool:
        results = pool.map(lambda path: probe(storage, path), paths)
        for count, result in enumerate(results, 1):
            if result is not None:
                found.append(result)
            if count % 500 == 0:
                print(f"{label}: {count} checked; {len(found)} found", flush=True)
    require_control(storage)
    print(
        f"{label}: complete in {time.monotonic() - started:.1f}s; {len(found)} found",
        flush=True,
    )
    return sorted(found, key=lambda item: item["path"])


def discover(storage):
    require_control(storage)
    cameras = scan(
        storage,
        "Camera directories",
        [f"DCIM/DJI_{index:03}/" for index in CAMERA_INDICES],
    )
    folders = []
    for camera in cameras:
        prefix = camera["path"].split("_")[-1].rstrip("/")
        folders += scan(
            storage,
            "Panorama folders",
            [f"DCIM/PANORAMA/{prefix}_{index:04}/" for index in CAPTURE_INDICES],
        )
    if not cameras:
        raise RuntimeError(
            "No plain DJI_NNN directory found; this naming layout is not qualified"
        )
    return {
        "storage": storage,
        "camera_directories": cameras,
        "folders": folders,
        "coverage": COVERAGE,
    }


def sources(storage, folder):
    if not re.fullmatch(r"[0-9]{3}_[0-9]{4}", folder):
        raise ValueError("Choose a discovered NNN_NNNN panorama folder")
    require_control(storage)
    path = f"DCIM/PANORAMA/{folder}/"
    if probe(storage, path) is None:
        raise RuntimeError("Selected panorama folder does not exist")
    files = scan(
        storage,
        "Panorama DNGs",
        [path + f"PANO_{index:04}.DNG" for index in SOURCE_INDICES],
    )
    return {
        "storage": storage,
        "folder": path,
        "sources": files,
        "expected_bytes": sum(source["bytes"] for source in files),
        "coverage": SOURCE_COVERAGE,
    }


def save(path, data):
    temporary = path.with_name("." + path.name + ".tmp")
    with temporary.open("w", encoding="utf-8") as stream:
        temporary.chmod(0o600)
        json.dump(data, stream, indent=2)
        stream.write("\n")
    temporary.replace(path)


def digest(path):
    result = hashlib.sha256()
    with path.open("rb") as stream:
        for block in iter(lambda: stream.read(1048576), b""):
            result.update(block)
    return result.hexdigest()


def download_source(probe_binary, storage, source, staging, destination):
    result = subprocess.run(
        [
            str(probe_binary),
            "http-original",
            str(storage),
            source["path"],
            str(staging),
        ],
        capture_output=True,
        text=True,
        timeout=660,
        check=True,
    )
    receipt = re.search(
        r"Received DNG, (\d+) × (\d+), (\d+) bytes\.\nSHA-256: ([0-9a-f]{64})\nSaved: (.+)",
        result.stdout,
    )
    if receipt is None:
        raise RuntimeError("Native probe did not provide a complete DNG receipt")
    width, height, byte_count = (int(value) for value in receipt.group(1, 2, 3))
    original = Path(receipt.group(5))
    if original.is_symlink() or original.parent.resolve() != staging.resolve():
        raise RuntimeError(
            "Native receipt points outside the download staging directory"
        )
    if (
        byte_count != source["bytes"]
        or original.stat().st_size != byte_count
        or min(width, height) <= 0
    ):
        raise RuntimeError(
            "Downloaded size/dimensions differ from discovery or native receipt"
        )
    checksum = digest(original)
    if checksum != receipt.group(4):
        raise RuntimeError("Independent SHA-256 did not match the native receipt")
    target = destination / Path(source["path"]).name
    # Exclusive creation never replaces an original or an earlier imported file.
    with original.open("rb") as src, target.open("xb") as dst:
        target.chmod(0o600)
        shutil.copyfileobj(src, dst)
    if digest(target) != checksum:
        raise RuntimeError("Saved copy differs from the validated download")
    original.unlink()
    return {
        "name": target.name,
        "path": source["path"],
        "bytes": byte_count,
        "width": width,
        "height": height,
        "sha256": checksum,
    }


def download(storage, folder, output, probe_binary):
    if not probe_binary.is_file():
        raise RuntimeError("Build the native Mac probe first (see DJIProbe/README.md)")
    selected = sources(storage, folder)
    if not selected["sources"]:
        raise RuntimeError("No original DNGs found in the selected folder")
    destination = output / f"Panorama {folder}-{uuid.uuid4().hex[:8]}"
    destination.mkdir(mode=0o700)
    staging = destination / ".staging"
    staging.mkdir(mode=0o700)
    manifest = {
        "status": "partial",
        "storage": storage,
        "folder": selected["folder"],
        "expected_sources": len(selected["sources"]),
        "expected_bytes": selected["expected_bytes"],
        "sources": [],
        "coverage": SOURCE_COVERAGE,
    }
    report = destination / "Maple-import-manifest.json"
    save(report, manifest)
    try:
        for number, source in enumerate(selected["sources"], 1):
            entry = download_source(probe_binary, storage, source, staging, destination)
            manifest["sources"].append(entry)
            save(report, manifest)
            print(f"Validated DNG {number}/{len(selected['sources'])}", flush=True)
        manifest["total_bytes"] = sum(source["bytes"] for source in manifest["sources"])
        if manifest["total_bytes"] != selected["expected_bytes"]:
            raise RuntimeError("Completed set does not match the discovered byte count")
        manifest["status"] = "complete"
        staging.rmdir()
        save(report, manifest)
    except BaseException as error:
        manifest["error"] = str(error)
        save(report, manifest)
        raise
    print(f"Saved {len(manifest['sources'])} validated DNGs: {destination}", flush=True)
    return destination


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("operation", choices=["discover", "sources", "download"])
    parser.add_argument(
        "folder", nargs="?", help="Discovered NNN_NNNN folder for sources/download"
    )
    parser.add_argument("--storage", type=int, choices=[0, 1, 2], default=1)
    parser.add_argument(
        "--output", type=Path, default=Path.home() / "Downloads/Maple DJI Imports"
    )
    parser.add_argument(
        "--probe",
        type=Path,
        default=Path("/tmp/MapleDJIProbeMac.app/Contents/MacOS/MapleDJIMacProbe"),
    )
    args = parser.parse_args()
    if args.operation != "discover" and args.folder is None:
        parser.error("sources/download requires a discovered panorama folder")
    args.output.mkdir(parents=True, exist_ok=True)
    if args.operation == "discover":
        result = discover(args.storage)
        save(args.output / "panorama-folders.json", result)
    elif args.operation == "sources":
        result = sources(args.storage, args.folder)
        save(args.output / "panorama-sources.json", result)
    else:
        download(args.storage, args.folder, args.output, args.probe)


if __name__ == "__main__":
    main()
