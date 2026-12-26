# Maple DJI connection probe

An experimental iPad/iPhone app for testing Mavic 4 Pro → original DNG transfer ([#5877](https://github.com/zubair-io/Maple/issues/5877)). It uses the shared Maple UI and the dependency-free `Packages/MapleDJI` module. It does not require the RAW xcframework or modify the production Maple app.

**Verified on 2026-11-15:** wireless discovery found all 57 standard panorama folders on the owner's Mavic 4 Pro without reading the saved USB index. A complete 21-DNG panorama downloaded over Wi-Fi: 619,786,240 bytes, each validated as 6,144 × 4,096 DNG with SHA-256. The discovered folder/source membership exactly matched the separate USB index. The first source also matched its saved USB bytes/hash; independent USB hashes for the other 20 were not collected. The new Swift scanner independently reproduced 57 folders, 57 dates and the selected group's 21 sources. Physical verification of the new combined iPhone date-selection/export flow remains pending.

## Build 15 import flow

The default **Import** tab provides connection, discovery, date/individual/all selection, a named import folder, download progress and folder export. Normal DNG photos and panorama groups share date headings. Selecting a panorama requests all of its canonical original DNG files. Selecting a date includes normal DNG photos and every source DNG of that day's selected panoramas. Dates come from HTTP `Last-Modified`; these are file dates, not independently verified EXIF capture dates.

1. Use **Connect to drone** to open connection diagnostics. Find and connect to the aircraft, approve it physically if requested, and accept the Wi-Fi join prompt. An already joined aircraft network can also be used. Return to **Import**.
2. Choose Internal, microSD or SSD, then **Find photos and panoramas**. Keep the drone powered and the app in the foreground. The scan checks 1,000 camera directory names and 10,000 possible capture names for each detected prefix; it may take several minutes. Progress and Stop remain visible.
3. Choose individual photos/panoramas, **Select date**, or **Select all**. Panorama discovery uses HTTP independently of the media session. Normal DNG photos use the existing media catalogue and pagination; an incomplete normal list produces an explicit warning. A panorama-only result must not be described as all camera photos.
4. Name the import folder and tap **Download … selected items**. Each chosen panorama checks all 9,999 canonical source names, including gaps, before downloading. Normal DNGs go under `Photos`; each panorama keeps its own subfolder. Imports use a unique destination so earlier imports are not replaced.
5. Complete transfers validate container, dimensions, HTTP/catalogue byte counts and SHA-256 without re-encoding. A manifest records each saved file. Cancellation/error retains validated copies and marks the manifest incomplete. **Save folder to Files** exports the completed directory; a stopped import can export its completed files.

The iPhone build is installed on Gemini. The new screen keeps the display awake while open; going to the background cancels active work. The PoC does not yet add these controls to the production Maple Library. The corresponding Sketch design is in `Maple-vNext-Platforms.sketch`, page **32 · Library / Import**, with connection, no/date/all selection, named-subfolder or existing-folder destination, progress and completion states. Its figures and thumbnails are illustrative design content.

## Install on iPad

1. Open `src/apple/DJIProbe/DJIProbe.xcodeproj`, select the **DJIProbe** scheme and your connected iPad.
2. Select your development team if necessary. Automatic signing needs the **Hotspot Configuration** capability, already declared in the probe entitlements.
3. Run. Allow Bluetooth and Local Network when prompted. Bluetooth hardware requires a physical device; the simulator can verify the interface only.

## Connection diagnostics and legacy experiments

The **Connect & diagnostics** tab retains normal single-photo download, stitched-JPEG download, a known-path HTTP test, optional card/USB comparison and diagnostic export. Its source-list/component buttons are research experiments: mode16 received `D6 PARAM_ERROR`, and PANO5/subIndex1 received `E3 INVALID_PARAM`. They are not the working panorama-original import route; use the default Import tab above.

Pairing uses this installation's own identity. The supplied APK contains an encrypted credential branch that remains unsupported; manual Wi-Fi credentials can isolate subsequent transfer tests. DNG requests reject JPEG previews and plain TIFF. An explicit stitched-JPEG request validates the complete JPEG without stripping its observed trailer. Camera files are never modified or deleted.

## Protocol boundary

The implementation started from public reverse-engineering evidence in [Osmosis](https://github.com/KonradIT/osmosis), pinned at `207c5ca61a7d9f00fa2b625cceec38c77f769d61`; MIT attribution is in the package's `THIRD_PARTY_NOTICES.txt`. Mavic 4 Pro connection and catalogue handling are additionally grounded in the supplied DJI Fly 1.21.18 APK and the owner's working iPhone Fly recording. Exact hashes, native instruction locations and limitations are recorded in `APK-RESEARCH.json`.

This probe implements FFF0/FFF4/FFF5 GATT setup, per-install approval identity, the documented legacy Wi-Fi credential exchange, Wi-Fi joining, UDP to the aircraft's port 9003 with a system-selected phone port, CRC-checked fragmented DUML, identity/port reporting (`07/93`), validated WLM registration replies (`51/17`), bounded media-list transfers and explicit-extension `/v2` DNG and JPEG downloads. WLM v2 envelopes derive their identity checksum from this installation's own serial and maintain a full 32-bit sequence. Media requests use the same WLM wrapper observed in Fly. No captured install identities, flight commands, deletion commands or unrelated setup sequences are replayed.

The Mavic 4 Pro catalogue uses variable-length CompositePack records with explicit path/filename TLVs, opaque storage-aware handles and a nominal allocation total (`8 + 518 × count`) that differs from serialized bytes. The decoder requires complete chunks, exact record counts, unique top-level handles and matching, safe paths; the top-level view returns declared DNG originals and panorama JPEG parents. Child mode also accepts declared JPEG source-photo records. The original fixed-stride DCF decoder remains for other catalogue formats. A private capture replay decoded all 16 complete pages (320 records including repeats, 86 DNG entries including repeats). The committed fixture is entirely synthetic and contains no owner metadata.

Build 4 advertises WLM profile 5 with a fresh nonzero beacon session, advancing uptime/counter and the observed phone link-mode declaration. It acknowledges an incoming 61-byte `51/17` only when source and destination identities match; unknown fields are preserved. It can acknowledge the observed bounded `51/41` peer capability push without advertising Fly's unimplemented feature flags. It does not invent unsolicited registration/capability messages or send the old Mavic 3 radio-mode experiment. All WLM command identifiers/flags/lengths are counted. On 2026-11-12, the owner confirmed that build 4 listed photos on Gemini. The probe saved a 155,480,064-byte original DNG; an independent read of the copied file reported DNG 1.4, Hasselblad L3D-100c and 12,288 × 8,192 pixels. Its SHA-256 is `f7f2c8ca73121a3238d7d7b27c11dc7260f81fa34fb0de6a01c4f3c84b35b9b5`. Matching this download against a separately obtained card/USB original remains unverified.

Build 6 retains panorama-type JPEG parent entries and offers both original JPEG download and source-group access. The recorded top-level catalogue includes these entries under `DCIM/DJI_001`; it did not expand their source folders. Build 5's source request was observed receiving `D6`, which the APK defines as `PARAM_ERROR`, followed by a cancelled transfer. Build 6 still received `D6` for four unfiltered requests. Its receive routing dropped the command ACK, so only the cancellation was shown. Build 7 queues both ACK and data frames and keeps progress, errors and the latest export link fixed at the bottom of the screen.

The corrected direct submedia request is 33 bytes: mode `0x10` at byte 16, parent handle at byte 10, with the native direct-fetch's empty filter vector (bytes 17–26 all zero). The earlier mode-only implementation incorrectly retained normal-catalogue filters. The native decoder treats returned child indices as subindices and restores the requested parent's file index/storage; build 6 follows that rule. Child frames use storage plus their validated returned path as UI identity; duplicate paths are rejected. The owner’s live build 6 test rejected this request too; it has not exposed the panorama sources. The APK also generates panorama descriptors locally from a parent count and supports a distinct DUSS PANO data request, so direct submedia listing is not established as Fly's actual panorama-export flow. No remote source paths are fabricated.

Build 9 also implements a native DUSS PANO component experiment, grounded in the APK’s request/ACK/data/cancel routines. The actual catalogue declares one component per panorama, which may describe only stitched output. Upper packed count bits encode panorama handling state, not RAW/JPEG. The test must return and validate an actual DNG before RAW component access can be claimed. This is experimental panorama access, not an arbitrary filesystem browser or a qualified complete-folder importer. The corrected source-list response was rejected by the aircraft. The JPEG HTTP response is a valid 19,000 × 7,356 JPEG with 3,905 trailing bytes after EOI. A bounded marker walk now accepts that format without stripping the trailer; a direct validation of all 63,471,616 bytes passed. Build 8 retains one rejected JPEG response (maximum 512 MB) in the app’s temporary directory for local USB inspection during #5877 qualification. It is unverified, is not offered as an import, and is never automatically shared. Stitching is not implemented. Pagination advances over all top-level records, including videos and panorama parents, rather than only the DNG subset.

The supplied DJI Fly 1.21.18 APK contains strings for an ECDH/token/nonce credential exchange. The curve, KDF, framing and firmware negotiation are not established by those strings. The probe detects `12/92` requests and stops with a specific message; it does **not** invent or claim support for that encrypted protocol. Manual credentials isolate the subsequent Wi-Fi/media tests. Completing that branch requires an authorized connection capture or equivalent code evidence from the owner's firmware, tracked in #5877.

Diagnostics contain command identifiers, sizes, bounded pairing status codes/flags, stage outcomes and downloaded-file hashes. Other BLE/identity payloads, SSIDs, passwords and serial numbers are excluded. Unknown approval values stop pairing and are reported as unrecognized, rather than assuming refusal. Reports are shared only using the explicit Share action.

## Offline checks

```bash
swift test --package-path src/apple/Packages/MapleDJI --jobs 2
python3 -m unittest discover -s src/apple/DJIProbe/Mac -p 'test_*.py' -v
xcodebuild -project src/apple/DJIProbe/DJIProbe.xcodeproj -scheme DJIProbe \
  -destination 'platform=iOS Simulator,name=iPad Pro 11-inch (M5),OS=27.0' \
  -jobs 2 ARCHS=arm64 ONLY_ACTIVE_ARCH=YES CODE_SIGNING_ALLOWED=NO build
```

The unit suite covers captured DUML requests, CRC rejection, fragmentation/nested frames, malformed credentials, WLM identity/capability replies, catalogue completeness/retransmission/records/storage, explicit format-matched original URLs, JPEG validation/hashes, child storage/identity, and the captured parameter-rejection code. To replay the private owner capture, set `MAPLE_DJI_CAPTURE_PCAP` to its PCAP path when running `swift test`; that one test skips without the private fixture. These offline checks do not qualify panorama-group responses, additional firmware compatibility or byte identity against a separately obtained original.

## Mac protocol probe

A headless Mac harness shares the same networking/validation code and avoids UI tapping. It uses an already joined drone network and never changes Wi-Fi settings:

```bash
xcrun swiftc -parse-as-library src/apple/Packages/MapleDJI/Sources/MapleDJI/*.swift \
  src/apple/DJIProbe/Mac/Probe.swift -o /tmp/MapleDJIMacProbe
/tmp/MapleDJIMacProbe catalogue 1
/tmp/MapleDJIMacProbe component 1
/tmp/MapleDJIMacProbe original 1 'DCIM/PANORAMA/100_0001/DJI_0001.DNG'
```

The final path is a synthetic usage example, not a discovered path on the owner's drone. USB inspection has now established the owner’s exact source path and preserved a private reference. An earlier native HTTP attempt timed out after the Mac returned to its ordinary network. On 2026-11-15, the same exact-path transfer succeeded over the aircraft Wi-Fi and matched the saved USB original.

The native component test was executed on Gemini through Device Hub in build10. The drone accepted the ordinary catalogue, but returned `E3` (`Ccode.INVALID_PARAM`) and a task1 abort for PANO5/subIndex1. No panorama source bytes arrived. This confirms neither RAW access nor that RAW access is impossible. The independent exact PANO-folder DNG path over `/v2` subsequently succeeded on the Mac; the catalogue still exposes only top-level media.

USB inspection on 2026-11-12 found 57 `DCIM/PANORAMA` folders with 819 DNG source files. The newest group has 21 DNGs. Its naming pattern is `DCIM/PANORAMA/<cameraDir>_<captureIndex>/PANO_<sourceIndex>.DNG`. A private reference is 28,123,136 bytes, 6,144 × 4,096 pixels, DNG 1.4 from Hasselblad L3D-100c. SHA-256: `b714f841914846c2188b718638be2f9ab0a19a303e54845eb8cf65848bbd27bb`. The exact path/index remain local. On 2026-11-15, wireless HTTPv2 retrieval matched this reference by SHA-256 and a separate streaming byte comparison. That first experiment established access to an individual panorama RAW source. The independent discovery and complete-set experiment below supersedes its enumeration limitation.

The Mac can now join the drone’s Wi-Fi, but its own Bluetooth verification is not approved: `07/46` returned `00`, which the APK maps to `VERIFY_RESULT_DENY`. The native `07/46` callback forwards the raw result through `IntMsg`; JNI passes it unchanged to the Java enum lookup. By contrast, `07/45` response `00 02` is normalized to `NEED_REQUEST` (3), so the two response formats must not share a decoder. The owner reported a beep or changed lights after pressing the button; why the firmware returned denial remains unresolved. An ACK payload `00` acknowledges transport receipt only and never changes that result to approval. The implementation now acknowledges valid permission notifications before interpreting the result. The selected Bluetooth drone matches the joined Wi-Fi name, and the Mac’s 32-byte install identity is persisted. The previous normal DNG also returned HTTP404 on this unqualified Mac session, so those 404 responses cannot establish that panorama originals are unavailable.

For Mac Bluetooth approval, compile inside a bundle with the usage descriptions:

```bash
mkdir -p /tmp/MapleDJIProbeMac.app/Contents/MacOS
cp src/apple/DJIProbe/Mac/Info.plist /tmp/MapleDJIProbeMac.app/Contents/Info.plist
xcrun swiftc -parse-as-library src/apple/Packages/MapleDJI/Sources/MapleDJI/*.swift \
  src/apple/DJIProbe/Mac/Probe.swift \
  -o /tmp/MapleDJIProbeMac.app/Contents/MacOS/MapleDJIMacProbe
codesign --force --sign - /tmp/MapleDJIProbeMac.app
```

Run `pair-original` with the same arguments as `original`; it requests Bluetooth approval before opening the media session. The same persistent identity is used across BLE, WLM beacons and identity reporting. The `inspect` command scans and records the selected target privately without requesting approval. Mac tests cover 34 cases after the permission-notification update.

Run `http-original` with the same arguments as `original` to test the exact-path HTTP API without waiting for WLM registration. It still requires an active route to the aircraft. Logs include timestamps so future approval responses can be correlated with the physical button press. The 2026-11-15 successful test used this mode after joining the aircraft Wi-Fi. The Mac did not complete WLM registration, so registration must not be made a prerequisite for this independent HTTP experiment.

### Original-child request found in the APK (2026-11-14)

A second, distinct component request is now available in the Mac harness:

```bash
/tmp/MapleDJIProbeMac.app/Contents/MacOS/MapleDJIMacProbe component-original 1
```

`PlaybackTask.d` selects `PHOTO_ORIGIN` for nonvideo media. Native `MediaFileOperator::getMediaFileRequest` maps this to datatype **0** while retaining the child subindex. The existing `component` command uses PANO datatype **5**, which was rejected on the owner's aircraft. The shared native wire builder uses the same 64-byte layout for both kinds; only the datatype byte differs. The new command reads child1 of the first catalogue panorama with a verified component count and validates the actual returned DNG/JPEG bytes. This is a single bounded protocol experiment, not a RAW-specific selector or a complete-folder importer. On 2026-11-15 the Mac attempted this command, but session setup failed because `07/93` was not acknowledged; the component request itself was not sent.

The parent metadata helps explain the remaining gap: its physical-path table advertises the JPEG original, thumbnail and screen image, with no RAW path. Its synthetic child count1 does not enumerate the 21 USB source DNGs. HTTPv1 cannot represent a child subindex; HTTPv2 chooses an explicit physical path. The exact USB DNG path over HTTPv2 succeeded on 2026-11-15, independently of this component-index experiment.

Camera settings that enable saving panorama RAW originals govern capture/storage. The APK's `PanoramaOriginalFile Count/Format` log messages describe the supported saving formats, not a list of downloadable source files. Neither finding proves wireless RAW access. Exact native locations and evidence IDs are recorded in `APK-RESEARCH.json`.

Offline validation for this follow-up: 34 tests passed, one private-capture replay skipped, no failures; the signed Mac harness compiled and its command usage was verified. Swift formatting and whitespace checks passed. The aircraft was not contacted.

### Byte-identical panorama RAW over Wi-Fi (2026-11-15)

The Mac joined the aircraft network in System Settings; the route to `192.168.2.1` used Wi-Fi `en0`. `component-original` could not complete the media handshake (`07/93` was not acknowledged), so no DUSS component request was sent. The independent `http-original 1 <exact-DCIM-path.DNG>` command then received a complete DNG over `/v2`.

The native validator reported 6,144 × 4,096 pixels and 28,123,136 bytes. Independent hashing and a streaming byte-for-byte comparison against the saved USB original both matched SHA-256 `b714f841914846c2188b718638be2f9ab0a19a303e54845eb8cf65848bbd27bb`. The unchanged download was retained locally. This initial result proved wireless access to an individual original RAW panorama source. The later experiment below establishes discovery and a complete set for the tested naming layout; the DUSS child-index route remains unqualified. Exact owner paths and the source files remain private.


### Wireless folder discovery and full-set proof (2026-11-15)

The HTTP server disables directory listing: following a directory redirect returns403. A **HEAD** request to `/v2?storage=1&path=DCIM/PANORAMA/NNN_NNNN/` instead returns a301 to the same host/query with `/v2/` when that canonical directory exists, and404 for a missing directory. Redirects are validated and not followed. Literal `/` characters must remain in the query; percent-encoded slashes returned404 even for the independently confirmed source.

Discovery checks `DCIM/DJI_000/` through `DJI_999/`, then all `PANORAMA/<detectedPrefix>_0000/` through `_9999/`. Source enumeration checks `PANO_0001.DNG` through `PANO_9999.DNG` for each selected group. Neither stage stops at a missing name. Four concurrent requests bound the load, and a positive `DCIM/` control brackets scans. Unrecognized/error responses abort rather than claiming an empty or complete library. JPEG-only folders can supply file dates without being imported as RAW.

Independent wireless discovery found57folders; comparison against the saved USB index found0missing and0extra. The selected group's21DNGnames likewise matched exactly. All21 downloaded and validated, with619,786,240total bytes and21distinct hashes. All are6144×4096. Only the first source has an independent USB byte/hash comparison. Copies and the completion manifest are retained locally under Downloads → Maple DJI Imports. No USB paths/index were inputs to wireless discovery.

Coverage is explicitly limited to canonical four-digit capture/source names inside prefixes with a corresponding plain `DCIM/DJI_NNN` directory. Custom camera folder names, orphan prefixes, wider numeric names, firmware changes, independent iPad hardware qualification and the new combined phone import/export interaction remain unverified. The APK's folder-list mode0x0f does not establish physical PANORAMA enumeration, and no authoritative maximum/source contiguity guarantee was found. The exhaustive naming scan is a qualified workaround for this drone, not an arbitrary filesystem API.

A reusable Mac tool shares those bounds and invokes the native validator for downloads:

```bash
python3 src/apple/DJIProbe/Mac/panorama_wifi.py discover --storage 1
python3 src/apple/DJIProbe/Mac/panorama_wifi.py sources NNN_NNNN --storage 1
python3 src/apple/DJIProbe/Mac/panorama_wifi.py download NNN_NNNN --storage 1
```

Replace `NNN_NNNN` with a folder returned by discovery. Join the aircraft network and build the signed Mac probe first. `--output` selects the local destination and `--probe` selects the native executable. Output metadata contains local camera paths and should be treated as private. Download creates a unique folder, refuses replacement, independently hashes copied bytes and writes a partial/complete manifest.

Latest validation:42Swift tests executed,1private capture test skipped,0failures; four Python CLI protocol/safety tests passed; signed iPhone build15 succeeded and installed. Native Swift live discovery/source enumeration reproduced the successful Python result. The new phone screen has not yet been exercised end to end on unlocked hardware.
