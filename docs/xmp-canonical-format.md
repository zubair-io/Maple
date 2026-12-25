# XMP Canonical Format

> **Windows:** the Windows details here describe the WinUI app, which was removed in #6716. The Windows app is now the Rust desktop shell (`src/desktop`, see [windows.md](windows.md)). Restating this document for it is tracked in #6717.

Every edit a user makes in Maple is stored in a plain-text `.xmp` sidecar next to the original file — the original bytes are never touched. This document is the contract for those sidecars: exactly which bytes a Maple writer produces, which attribute names carry which slider, and what a reader must do with content it does not recognise. Five independent implementations must agree on it — Rust (`raw-core`, the render-side reader), Swift (Apple apps), TypeScript (Web and the Bun API), C# (the retired WinUI shell), and `maple-sidecar`'s Rust writer (the Windows and Linux desktop app) — because a photo edited on a Mac, re-opened in a browser and then re-saved from Windows has to come back unchanged. Two of those writers (Swift and TypeScript) are held to a **byte-for-byte** golden document; the rest are held to a semantic round trip.

The single rule everything else follows from: a sidecar Maple writes must be a fixed point. Parse it, serialize it again with nothing changed, and you get the identical bytes back — including the parts of the document Maple does not understand.

## Where sidecars live

A sidecar sits beside the file it describes, with two naming rules:

- **Images** swap the extension: `IMG_1234.ARW` → `IMG_1234.xmp`; a name with no extension appends it (`IMG` → `IMG.xmp`, #5060).
- **Videos** keep theirs and append: `clip.mov` → `clip.mov.xmp`.

The split exists for Apple Live Photos, which store the still and the motion clip as two same-stem files (`IMG_1234.HEIC` + `IMG_1234.MOV`); under a stem swap both would target `IMG_1234.xmp` and clobber each other. The sidecar naming implementations must stay in sync: `src/apple/Packages/MapleCore/Sources/MapleFormats/SidecarPath.swift` and `xmpSidecarPath()` in `src/api/src/fs/xmp.ts` (whose video-extension list mirrors `VIDEO_EXTS` in `src/api/src/indexer/media-types.ts`), plus Web's shared `primarySidecarFilename()` in `src/web/projects/maple-editor/src/lib/xmp/sidecar-binding.ts`. Extensionless photo names append `.xmp`; they never resolve to the original file.

Writes are atomic — temp file then rename — so a partial write is never visible. On Apple, `XMPSidecarStore` (`src/apple/Packages/MapleCore/Sources/MapleFormats/XMPSidecarStore.swift`) debounces saves by 750 ms and offers a `flush()` for close; on the server, `writeSidecarAtomic` in `src/api/src/fs/sidecar-io.ts` does the rename.

### Moving, renaming and trashing a photo

Because images swap the extension, one `<stem>.xmp` can belong to more than one photo: `IMG_1.CR3` and `IMG_1.JPG` shot as a RAW+JPEG pair both read `IMG_1.xmp`. Every file operation that carries a sidecar with its photo — move, rename, drag to a folder, trash, restore, the duplicates mover — follows the same four rules on every stack (#4692 API, #4707 Apple, #4758 Windows):

1. **A shared sidecar is copied, never taken.** If another photo in the source folder still has the same stem, the sidecar is copied to the destination and the source copy stays where it is. Moving, renaming or trashing `IMG_1.CR3` must not strip `IMG_1.JPG` of its edits. When the API instead removes a photo and leaves its sidecar behind for another owner (an identical upload's purge, a geo dedupe), it asks the opposite question and needs a positive answer: only another media file with the stem counts, a plain file such as `IMG_1.txt` never does, a separately named hard link to the photo does, and a sibling or folder that can't be read fails the operation rather than reading as "no other owner" (#5069).
2. **An occupied destination sidecar is a collision for the whole photo.** If `<stem>.xmp` already exists at the destination — another photo's sidecar, or an orphan whose photo is gone — the photo collides even when its own file name is free, and the normal Fail / Auto-suffix / Keep Both / Replace policy decides. Auto-suffix moves `IMG_1.CR3` into a folder holding `IMG_1.JPG` + `IMG_1.xmp` as `IMG_1.1.CR3` + `IMG_1.1.xmp`. The one exception is a destination sidecar whose bytes equal the incoming photo's own: the photo joins it instead of colliding, which is what keeps both halves of a RAW+JPEG pair together when they are moved one after the other. Under Replace, the destination sidecar is removed only when no other same-stem photo there still uses it; if one does and the incoming photo brings its own sidecar, the operation fails and nothing changes.
3. **A sidecar that maps onto itself is left alone.** An extension-only rename (`X.CR3` → `X.DNG`, or `photo.jpg` → `photo.jpeg`) resolves source and target sidecar to the same `X.xmp`. When both names are the same file — identical, or differing only in case on a filesystem that folds case (APFS, NTFS) — the sidecar is not copied, not pre-removed and not deleted.
4. **API only — no lost saves.** Sidecars are published exclusively (a hard link that fails if the name is taken, never a rename over it), and both the snapshot copy and the source delete run inside the same per-sidecar save barrier the XMP writers use (`serializeSidecarWrite`). A save that lands after the snapshot is carried to the destination; if both ends were saved mid-move, the source is kept rather than deleted. The refile migrations (`refile-backups`, `refile-legacy-daydir`) take the same barrier for the snapshot, the exclusive publish and the cleanup (#5061); when both ends changed, the late save lands as `<stem> (conflict from refile).xmp` beside the photo (a name lost in a race is retried; if none is free the settle fails and the source is kept). A rolled-back refile withdraws its copies (the primary, the rendered companion, a Live Photo's `.mov` and the sidecars) only while they are still the files it published, so a file another writer put at the new path meanwhile survives. They run in the worker child, outside the API process's barrier, so a save from the API is caught by the byte re-check just before the source is removed, not by the barrier: a save landing in the instant between that re-check and the removal can still be lost. A late save never overwrites the destination: refile moves it aside, replaces it only if it still holds the snapshot, and otherwise puts it back (beside it if the name was taken meanwhile) and writes the late save as `<stem> (conflict from refile).xmp`. Refile follows rules 1 and 2 too: a sidecar a same-stem sibling still uses is copied and stays for it, and an occupied canonical sidecar at the destination moves the photo to the next free name (#5066). Refile likewise carries a sidecar first written after its listing once the row is repointed, as `<stem> (conflict from refile).xmp` when the name is taken (retried if another writer takes that name first), and leaves it at the old path when another photo there still has the same stem (#5061). A sidecar that first appears at the source while the photo is moving (a first backup send or web save) is carried once the row is repointed; if its name is taken at the destination it lands as `<stem> (conflict from move).xmp`, retried if another writer takes that name first (#5062); a move rolled back before its repoint withdraws it with the rest, and one that can't be published for another reason (a link, an I/O error) stays at the source and is logged. A writer that resolved the old path before the repoint can still leave a stray file after that second listing. A device's own conflict copy (a stale save, `<stem> (conflict from <device>).xmp`) is published the same exclusive way, picking the next free name when another writer holds it, so it never replaces a mover's conflict copy or one a move carried (#5071). Geo relocate's byte-identical dedupe does the same: a sidecar first written after it found none is carried to the surviving photo once the row is repointed (#5069). An identical-upload purge carries a sidecar first written beside the trashed photo after its check to the replacement as `<stem> (conflict from move).xmp`, unless a trashed same-stem sibling still shares it; an old-name edit, which names that photo alone, always follows (#5069).

Backup sidecar uploads (`POST /backup/sidecar`, [server-api](https://gitlab.lawrence.io/maple/just-maple/-/blob/main/docs/server-api.md)) name their base by history head entry id (or the digest of what the device last sent) and, under the same barrier, either replace the base version or reconcile onto the stored sidecar through the history (#5796): the send lands on top as one `backup` entry and what it displaced stays recoverable, so a stale PhotoKit re-send loses nothing. When another photo with the same stem shares the `<stem>.xmp` (#5021), a device's send replaces it only when it names that exact version; any other edit leaves it as it is and is kept in `sidecar_divergences`. The `canonical-backup-sidecars` migration never replaces an existing `<stem>.xmp` at all: it only creates a missing one from a pre-#5021 `IMG.HEIC.xmp`, and otherwise keeps that edit in `sidecar_divergences`.

On the API, every mover also carries a photo's pre-#5021 `IMG.HEIC.xmp`, renamed to the photo's new full name, so the migration finds it wherever the photo went (#5063). Only files with Maple's namespace count, and never one another file owns (`IMG.HEIC.JPG`'s own `IMG.HEIC.xmp`). How the rules above apply to it:

- **Rule 1 never applies.** The file names one photo, so no same-stem sibling keeps a copy.
- **Rule 2 applies, with one difference.** The file can't land where something already sits at the new full name plus `.xmp`, or where another file there owns that name. Auto-suffix, refile and restore move the photo to the next free name; refile publishes the edit at that exact name, and fails and rolls back if another writer takes it first, never a suffixed name the migration wouldn't find. Replace takes over only a previous photo's Maple old-name edit there, in any case spelling (one in another case is removed once the photo lands); when it can't, the photo moves and the edit stays at the old path rather than failing the move. Replace removes the displaced photo's old-name edit, under its save barrier and only while it still holds the bytes read when the move was planned (a save since then, whether the incoming edit takes the slot over or not, lands as a `(conflict from move)` copy beside the photo, which the migration never adopts), unless the incoming photo's own lands on it, including when the incoming edit itself has to stay behind, so the displaced edit is never read as the new photo's. A destination with no extension has no such name, so the edit stays behind. Replace refuses before anything moves when the displaced photo's old-name edit exists but can't be read or its folder can't be listed (an edit stored in another case can't be ruled out), whether or not the incoming photo brings its own, and a move (relocate, trash, the duplicates mover) refuses a photo whose own old-name edit can't be read or whose folder can't be listed, rather than leaving it behind; another tool's full-name file there doesn't block. A move also fails and rolls back before the repoint when the old-name edit can't be copied. Under Replace, the occupant is already displaced, so the failure is logged and the edit stays at the old path rather than losing the displaced photo; an old-name file that vanished mid-move (the migration retired it) never fails the move. Every case and Unicode (NFC/NFD) spelling counts, exact name first, and the migration handles each spelling it finds before it stamps the photo (the first lands canonical, the rest are kept aside; a save that rewrites one while the migration waits makes it retry that photo rather than stamp it): another tool's file at one spelling never hides a Maple edit at another, Replace's cleanup drops a displaced old-name edit stored in any case, and a stranded old-name file counts as taken whatever its case, and the duplicates mover publishes the old-name edit before it moves the photo; if that fails, nothing moves.
- **An old-name edit that first appears mid-move** is carried like any late sidecar (rule 4), with two differences: it is never kept behind for a same-stem sibling, since it names one photo, and when its name is taken or owned at the destination it joins identical bytes there or otherwise lands as a `(conflict from move)` copy.
- **The photo stays with an edit left behind.** Relocate, refile and restore settle every carried sidecar first and remove the original photo last. Relocate (trash included) first carries an old-name edit still at the old path to the moved photo as a `(conflict from move)` copy, which the migration never adopts, so the original can go: a kept original in the library would bring a trashed photo back (#5075). Only an edit that can't follow that way (no conflict copy could be published, or it couldn't be read), or a move whose lock was lost, keeps the original. Refile and restore keep the photo there while an old-name edit of it is still beside the original (one that arrived too late to carry, a save that landed on the source after its copy, or a settle that failed), and log at error level. The duplicates mover renames the photo first, so when an old-name edit stays behind it puts the photo back beside it, with the old-name edit it already carried (removing the quarantined copy only once that edit is back), before any other sidecar moves and reports the move failed, which keeps the asset's location there with all its sidecars; if the photo can't go back (a new file took the old path, or an I/O error), the move completes instead, the old-name edit kept at the old path follows the quarantined photo as a `(conflict from move)` copy (read, copied and removed from the old path under one save barrier, and removed only if it still holds the copied bytes), the sidecars the photo had before it moved are copied from the bytes read then, never from whatever now sits at the old path, and this is logged at error level. The migration looks only beside the photo, so this leaves a duplicate rather than a disconnected edit. Refile's late pass carries a late old-name edit even when a same-stem sibling stays.
- **Rules 3 and 4 apply unchanged.** External-rename reconciliation takes the old-name file's barriers separately, after the canonical move. When the new name is taken, it lands the edit beside the photo as `<newstem> (conflict from rename).xmp`, like the canonical sidecar (a conflict name lost in a race is retried, then the file stays in place); the migration doesn't adopt a conflict copy. Reconciliation moves every spelling it finds: the first takes the new name, later ones land as `(conflict from rename)` copies. A case-only rename on a case-sensitive volume never replaces another file already at the new spelling: unless the old and new names are the same file, the edit goes through the exclusive publish and lands as a conflict copy when that spelling is taken. Reconciliation and the migration find the old-name file case-insensitively, and treat a folder that can't be listed as a failure: the migration retries that photo, while reconciliation logs at error level and keeps the file at the old path.
- **Copies.** A copy duplicates the file onto the copy.

A photo's conflict copies (`<stem> (conflict from <device>).xmp`, numbered or not) travel with it under rules 1 to 3, so one left behind never blocks its name or reads as an orphan. The server carries them on every relocate and trash. Apple carries them, with the workflow variants (`<stem>.v<uuid>.xmp`), on a local move, rename, copy and trash, and on a share (conflict copies only) on a move, rename, copy and trash (#6134): the copy is renamed to the new stem, a same-stem sibling that still reads the stem keeps its copy, an occupied name at the destination (unless it holds identical bytes) collides the whole photo, a name that is another photo's own sidecar (`photo (conflict from Mac).xmp` beside `photo (conflict from Mac).dng`) is never carried or taken, a copy that cannot be copied, or a folder that exists but cannot be listed, stops the move with nothing changed, and a Replace onto a photo that has conflict copies is refused unless they are identical. A case-only rename on a share does not move them: the copy keeps its old spelling and stays paired, since matching there ignores case, so nothing is lost. Windows carries them only into and out of `.maple/trash` (#6133).

Moves made outside Maple are a separate case. External-rename reconciliation (same folder) carries the file, but a move to another folder, or one made by an Apple or Windows client on the share, leaves it at the old path.

On Windows the folder watcher applies rules 1 to 3 after the rename (#6072): a sidecar another photo still reads is copied to the renamed photo and stays, and one nobody else reads moves with it. Renames in one batch that read the same old sidecar are decided together, so halves renamed to different stems each get a copy and the old sidecar is then removed once every copy holds its bytes; a collision at the new name is logged and nothing is overwritten. A swap or rotation of names completed inside one watcher window is not followed: its sidecars stay where they are and it is logged.

The shared parity corpus `test-fixtures/file-operations/cases.json` holds the cases (`shared_sidecar_*`, `extension_only_rename_*`, `destination_*_sidecar_*`, `replace_*_sibling_*`) that each stack's relocate runner replays. The desktop shell's photo rename, move and copy (`src/desktop/src/relocate.rs`) follow rules 1 to 3 and replay the corpus too, with the Fail, Keep Both and Replace policies; they carry workflow variants and conflict copies, and skip the stack-companion cases by name, since the desktop grid does not pair a RAW with its JPEG. Where the system trash refuses a photo or a folder, the desktop shell moves it to `.maple/trash/<path under the saved folder>` with the same relocate (`src/desktop/src/maple_trash.rs`): the `<name>.trashed-YYYY-MM-DD` marker, the `.restored[.N]` restore names and the 30-day sweep are the ones Apple writes on a share, and an Apple `.restored-` marker hides its item there too. A photo renamed outside the desktop shell gets its sidecar, variants and conflict copies at the next scan of its folder (`src/desktop/src/outside_rename.rs`), matched by the shared `rename-reconcile` fingerprint rule (size and capture time; this shell reads no camera serial), copied when another photo still reads them and left alone when the new name already has different edits.

#### Known limitations

- **Replace re-reads the destination right before its swap, not atomically with it (#5141).** Replace keeps the destination's current photo under a private name, then renames the verified copy over the destination, so a rollback can put the old photo back. Just before the rename it compares the destination with what it kept (device, inode, size and modification time, or absence); if another writer created, replaced or edited it in the meantime, the Replace aborts with the destination untouched and rolls back. That covers the long window, which on SMB, where the kept photo is a copy, can last seconds. What stays open is the gap between that last read and the rename itself: Node has no compare-and-swap rename, so a writer landing in that instant is still overwritten, and a rollback after it restores the older photo. Closing it would mean moving the occupant aside and publishing exclusively, which gives up the atomic swap: the photo would be briefly missing at its path, and on SMB visible half-written while the copy streams. Replace keeps the atomic swap.

## The four implementations

| Language       | Reads | Writes        | Entry points                                                                                                                                                                                 |
| -------------- | ----- | ------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Rust           | yes   | fragment only | `src/raw-pipeline/raw-core/src/xmp/mod.rs` (`parse`), `fields.rs` (the attribute→field match), `tone_curves.rs`, `local_adjustments/`, `black_white.rs`                                      |
| Swift          | yes   | yes           | `src/apple/Packages/MapleCore/Sources/MapleFormats/XMPSerialization.swift` plus its `+Attrs`, `+Canonical`, `+Helpers`, `+ParseAttrs`, `+ToneCurves`, `+Metadata`, `+Passthrough` extensions |
| TypeScript     | yes   | yes           | `src/web/projects/maple-editor/src/lib/xmp/xmp-parser.service.ts`, `xmp-serializer.service.ts`, `xmp-canonical.ts`, `xmp-fields.ts`                                                          |
| C#             | yes   | yes           | `src/windows/Maple.WinUI/Services/Xmp/XmpParser.cs`, `XmpWriter.cs`, `XmpSidecarDocument.cs`                                                                                                 |
| Rust (desktop) | yes   | yes           | `src/raw-pipeline/maple-sidecar/src/lib.rs`, `src/raw-pipeline/maple-sidecar/src/xml/` (`parse.rs`, `write.rs`, `reset.rs`)                                                                  |

The `maple-sidecar` store (the Windows and Linux desktop app) reads through `raw_core::xmp::parse` on a namespace-normalized copy and writes by editing the source document in place: it replaces only the attributes it owns on the last `rdf:Description` and keeps every other attribute, namespace declaration and child node byte-for-byte. It is not byte-canonical for a new document's attribute layout, so it is held to the semantic round trip, not the golden.

Rust is the render-side reader: `raw_core::xmp::parse` is what `maple-cli`, `raw-wasm` and `raw-ffi` call to turn a sidecar into an `AdjustmentModel` before developing pixels. Its `xmp::serialize` emits only an attribute _fragment_ (the Maple-proprietary `papp:` keys plus the parametric, black-and-white, lens and crop groups) and is exercised only by its own tests — full document writing belongs to the three shells.

The Bun API is a fifth, narrower participant: `src/api/src/xmp/metadata-serializer.ts` merges IPTC/EXIF metadata and culling fields into an existing sidecar by targeted attribute substitution rather than rebuilding the document, so it never has to model the develop schema. It is deliberately not byte-canonical.

## Document shape

The envelope is fixed. Line endings are LF; the `<?xpacket begin=…?>` value is a literal U+FEFF byte-order mark.

```xml
<?xpacket begin="<U+FEFF>" id="W5M0MpCehiHzreSzNTczkc9d"?>
<x:xmpmeta xmlns:x="adobe:ns:meta/">
  <rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
    <rdf:Description rdf:about=""
      xmlns:xmp="http://ns.adobe.com/xap/1.0/"
      xmlns:crs="http://ns.adobe.com/camera-raw-settings/1.0/"
      xmlns:papp="http://ns.justmaple.app/photo/1.0/"
      xmp:Rating="4"
      crs:Exposure2012="0.5"
      papp:Brightness="6">
      <dc:subject>…</dc:subject>
      <papp:SceneLinearToneCurve>…</papp:SceneLinearToneCurve>
    </rdf:Description>
  </rdf:RDF>
</x:xmpmeta>
<?xpacket end="w"?>
```

No `x:xmptk` toolkit string is emitted — it identifies the writing platform and would make Apple and Web output differ by construction.

When there are no children, `rdf:Description` self-closes with `/>` on the last attribute line; otherwise the attribute block ends with `>` and the element closes at four spaces.

### Indentation

One ladder, two spaces per level. `rdf:RDF` sits at two spaces, `rdf:Description` at four, and **everything inside `rdf:Description` — namespace declarations, attributes, and child elements alike — sits at six**, stepping two further per nested level (`<rdf:Bag>` at eight, `<rdf:li>` at ten). The constant is `DESCRIPTION_CHILD_INDENT` in `xmp-canonical.ts` and `XMPCanonical.childIndent` in `XMPSerialization+Canonical.swift`; C# spells it `ChildIndent` in `XmpWriter.cs`.

### Namespaces

Three declarations are emitted on every `rdf:Description`, in this exact order, whether or not the payload uses them — a fixed prelude keeps the head of every sidecar byte-stable:

| Prefix | URI                                            |
| ------ | ---------------------------------------------- |
| `xmp`  | `http://ns.adobe.com/xap/1.0/`                 |
| `crs`  | `http://ns.adobe.com/camera-raw-settings/1.0/` |
| `papp` | `http://ns.justmaple.app/photo/1.0/`           |

Conditional declarations follow in a fixed order when the payload, or a preserved foreign attribute or node, uses them (#4688 — a Lightroom `photoshop:DateCreated` Maple does not model still needs `photoshop` bound): `dc` (`http://purl.org/dc/elements/1.1/`), `exif` (`http://ns.adobe.com/exif/1.0/`), `photoshop` (`http://ns.adobe.com/photoshop/1.0/`), `Iptc4xmpCore` (`http://iptc.org/std/Iptc4xmpCore/1.0/xmlns/`), `xmpRights` (`http://ns.adobe.com/xap/1.0/rights/`). Namespaces required by preserved foreign content come last, sorted by prefix — including ones the source declared on `x:xmpmeta` or `rdf:RDF` rather than on `rdf:Description`, which the rebuilt envelope would otherwise drop. Re-declaring a prefix the envelope already owns with a _different_ URI is a hard error in the TypeScript writer rather than a silently broken document.

`crs:` is Adobe's Camera Raw schema — Maple uses Adobe's own key wherever Adobe has an equivalent control, so a Maple sidecar opens sensibly in Lightroom and vice versa. `papp:` is Maple's own namespace, used for controls Adobe has no equivalent for (capture sharpening, deep denoise, film looks) or where reusing Adobe's key would corrupt interop (`papp:Brightness` rather than `crs:Brightness`, which is Adobe's process-version-2010 control with different semantics and a default of +50).

**The `papp:` prefix, not the URI, is what parsers key on.** All four readers match qualified attribute names byte-wise (`papp:Profile`) rather than resolving namespace URIs, which is why the Apple writer could be moved onto the canonical URI without stranding a single sidecar already on disk. The older Apple URI `http://ns.justmaple.app/1.0/` is still accepted by the readers that resolve URIs at all (`PAPP_NAMESPACES` in `xmp-dom-utils.ts`, `PappNsLegacy` in `XmpSidecarDocument.cs`), along with an even older `maple:` binding at `https://maple.app/ns/1.0/`. Writers always emit the canonical URI.

### Attribute ordering on `rdf:Description`

Attributes sort by namespace priority first, then alphabetically by fully-qualified name inside each namespace:

`xmp` (0) → `crs` (1) → `papp` (2) → `dc` (3) → `exif` (4) → `photoshop` (5) → `Iptc4xmpCore` (6) → `xmpRights` (7) → everything else (500).

Unknown namespaces sort last, so an imported sidecar's foreign attributes stay out of the middle of Maple's own block. Names are ASCII XML NCNames, where JavaScript code-unit ordering, Swift's `<`, and C#'s `StringComparer.Ordinal` all agree. The three writers implement this identically in `sortCanonicalAttributes` (TS), `XMPCanonical.sorted` (Swift) and `SortedAttributeParts` (C#).

### Number formatting

The default codec for numeric attribute values and tone-curve coordinates:

- integers emit bare — `0`, `6`, `-6`, `5200`, `255`;
- non-integers round to two decimals with trailing zeros trimmed — `0.5`, `0.12` (from `0.123`), `-14.5`, `1.4`;
- non-finite values are not representable and are never written.

Normalized spatial coordinates need greater precision: the crop group uses six fixed decimals (`%.6f` / `toFixed(6)`), and linear/radial mask coordinates use six decimals with trailing zeros trimmed. Two decimals would quantize their geometry to whole percents of the frame. Local fraction-scaled sliders have their separate four-decimal codec described below.

Implementations: `numericSerializer` in `xmp-fields.ts`, `XMPSerializer.fmtNum` in `XMPSerialization+Helpers.swift`, `XmpSchema.FormatNumber` in `XmpSidecarDocument.cs`, `fmt_coord` in `raw-core/src/xmp/tone_curves.rs`.

Escaping is minimal and differs by position: attribute values escape `&`, `<`, `>`, `"`; element text escapes only `&`, `<`, `>`.

### Always-emitted attributes

Three bookkeeping attributes are written unconditionally by all three shells. They tell Lightroom the sidecar carries develop settings at all:

```
crs:Version="11.0"  crs:ProcessVersion="11.0"  crs:HasSettings="True"
```

An imported sidecar's own `crs:Version` / `crs:ProcessVersion` strings are retained rather than overwritten on the Windows side (`XmpSidecarDocument`).

All four writers also always emit `papp:Profile="Auto"` or `papp:Profile="Neutral"` (#2441). This records the render intent explicitly without changing the default: an older sidecar with no profile still reads as Auto, except that legacy `papp:Look="Neutral"` migrates to Neutral. Re-saving makes that interpretation explicit. No new profile token or schema version is needed; all four readers already accept both values.

### Omit-on-default

Every field other than the always-emitted attributes above is written **only when it differs from its canonical default**, so a sidecar for an untouched panel stays byte-identical to what a build without that slider produced. Two details matter:

- The comparison is between _serialized wire forms_, not raw floats. Gating on the raw value would emit `="0"` for a slider sitting at 0.004, churning otherwise-identical sidecars on every save.
- The write-omit sentinel is sourced from the generated model defaults, not hand-typed. Hand-typed sentinels had previously drifted from the real defaults for `crs:Sharpness` and `crs:SharpenRadius`, which silently dropped a user's "Sharpen Amount = 0" on save and restored 40 on the next load.

**Known divergence:** the Apple writer emits the core numeric block (`crs:Exposure2012` through `crs:ColorNoiseReduction`, plus `crs:WhiteBalance="Custom"` and the WB pair) unconditionally, where the Web and Windows writers omit them at default. The byte-parity golden therefore sets every unconditionally-emitted field to a non-default value, so both writers produce the same attribute set for it.

## The field table

The schema's single source of truth is `ADJUSTMENT_SCHEMA` in `src/raw-pipeline/raw-core/src/types/adjustment/schema/` (with the HSL and colour-grading blocks in sibling `hsl.rs` / `color_grade.rs`). `tools/codegen.sh` emits the Swift and TypeScript mirrors from it — `AdjustmentModel+Generated.swift`, `adjustment-model.generated.ts`, `adjustment-tables.generated.ts` — and the `codegen-drift` CI job re-generates them to prove the committed copies match. Ranges and defaults below are read from that table; see [pipeline](pipeline.md) for what each control actually does to pixels.

| XMP key                                   | Model field                          | Range                             | Default               |
| ----------------------------------------- | ------------------------------------ | --------------------------------- | --------------------- |
| `crs:WhiteBalance`                        | `whiteBalancePreset`                 | preset name                       | `As Shot`             |
| `crs:Temperature`                         | `temperature`                        | 2000 – 12000 K                    | 6500                  |
| `crs:Tint`                                | `tint`                               | −150 – 150                        | 0                     |
| `papp:WbScaleVersion`                     | `wbScaleVersion`                     | `1`–`5`                           | 5                     |
| `papp:WbMethod`                           | `wbMethod`                           | `Cat16` \| `DiagonalRec2020`      | `Cat16`               |
| `crs:Exposure2012`                        | `exposure`                           | −4 – 4 EV                         | 0                     |
| `papp:Brightness`                         | `brightness`                         | −100 – 100                        | 0                     |
| `crs:Contrast2012`                        | `contrast`                           | −100 – 100                        | 0                     |
| `crs:Highlights2012`                      | `highlights`                         | −100 – 100                        | 0                     |
| `crs:Shadows2012`                         | `shadows`                            | −100 – 100                        | 0                     |
| `crs:Whites2012`                          | `whites`                             | −100 – 100                        | 0                     |
| `crs:Blacks2012`                          | `blacks`                             | −100 – 100                        | 0                     |
| `crs:ParametricHighlights`                | `parametricHighlights`               | −100 – 100                        | 0                     |
| `crs:ParametricLights`                    | `parametricLights`                   | −100 – 100                        | 0                     |
| `crs:ParametricDarks`                     | `parametricDarks`                    | −100 – 100                        | 0                     |
| `crs:ParametricShadows`                   | `parametricShadows`                  | −100 – 100                        | 0                     |
| `papp:AutoExposure`                       | `autoExposure`                       | `On` \| `Off`                     | `On`                  |
| `papp:ToneCurveMode`                      | `toneCurveMode`                      | `PerChannel` \| `RatioPreserving` | `PerChannel`          |
| `crs:Vibrance`                            | `vibrance`                           | −100 – 100                        | 0                     |
| `crs:Saturation`                          | `saturation`                         | −100 – 100                        | 0                     |
| `papp:Richness`                           | `richness`                           | −100 – 100                        | 0                     |
| `crs:Clarity2012`                         | `clarity`                            | −100 – 100                        | 0                     |
| `crs:Texture`                             | `texture`                            | −100 – 100                        | 0                     |
| `crs:Dehaze`                              | `dehaze`                             | −100 – 100                        | 0                     |
| `crs:Sharpness`                           | `sharpenAmount`                      | 0 – 150                           | 40                    |
| `crs:SharpenRadius`                       | `sharpenRadius`                      | 0.5 – 3                           | 1                     |
| `crs:SharpenDetail`                       | `sharpenDetail`                      | 0 – 100                           | 25                    |
| `crs:SharpenEdgeMasking`                  | `sharpenMasking`                     | 0 – 100                           | 0                     |
| `papp:CaptureSharpeningAmount`            | `captureSharpeningAmount`            | 0 – 100                           | 0                     |
| `papp:CaptureSharpeningSigma`             | `captureSharpeningSigma`             | 0.5 – 2                           | 1                     |
| `papp:CaptureSharpeningRadius`            | _(legacy read-only alias for sigma)_ | 0.5 – 2                           | 1                     |
| `crs:LuminanceSmoothing`                  | `nrLuminance`                        | 0 – 100                           | 0                     |
| `crs:ColorNoiseReduction`                 | `nrColor`                            | 0 – 100                           | 25                    |
| `papp:ChromaPrefilter`                    | `chromaPrefilter`                    | 0 – 100                           | 0                     |
| `papp:DeepDenoise`                        | `deepDenoise`                        | 0 – 100                           | 0                     |
| `papp:HotPixelSuppression`                | `hotPixelSuppression`                | `On` \| `Off`                     | `Off`                 |
| `papp:Demosaic`                           | `demosaic`                           | see enums below                   | `Auto`                |
| `papp:HighlightRecoveryMode`              | `highlightRecovery`                  | see enums below                   | `ChromaticAdaptation` |
| `crs:HueAdjustment{Band}` ×8              | `hueAdjustment*`                     | −100 – 100                        | 0                     |
| `crs:SaturationAdjustment{Band}` ×8       | `saturationAdjustment*`              | −100 – 100                        | 0                     |
| `crs:LuminanceAdjustment{Band}` ×8        | `luminanceAdjustment*`               | −100 – 100                        | 0                     |
| `crs:ConvertToGrayscale`                  | `blackWhite`                         | `True` \| `False`                 | `Off`                 |
| `crs:GrayMixer{Band}` ×8                  | `grayMixer*`                         | −100 – 100                        | 0                     |
| `crs:SplitToningShadowHue`                | `splitToneShadowHue`                 | 0 – 360°                          | 0                     |
| `crs:SplitToningShadowSaturation`         | `splitToneShadowSaturation`          | 0 – 100                           | 0                     |
| `crs:SplitToningHighlightHue`             | `splitToneHighlightHue`              | 0 – 360°                          | 0                     |
| `crs:SplitToningHighlightSaturation`      | `splitToneHighlightSaturation`       | 0 – 100                           | 0                     |
| `crs:SplitToningBalance`                  | `splitToneBalance`                   | −100 – 100                        | 0                     |
| `crs:ColorGradeShadowLum`                 | `colorGradeShadowLuminance`          | −100 – 100                        | 0                     |
| `crs:ColorGradeMidtoneHue`                | `colorGradeMidtoneHue`               | 0 – 360°                          | 0                     |
| `crs:ColorGradeMidtoneSat`                | `colorGradeMidtoneSaturation`        | 0 – 100                           | 0                     |
| `crs:ColorGradeMidtoneLum`                | `colorGradeMidtoneLuminance`         | −100 – 100                        | 0                     |
| `crs:ColorGradeHighlightLum`              | `colorGradeHighlightLuminance`       | −100 – 100                        | 0                     |
| `crs:ColorGradeGlobalHue`                 | `colorGradeGlobalHue`                | 0 – 360°                          | 0                     |
| `crs:ColorGradeGlobalSat`                 | `colorGradeGlobalSaturation`         | 0 – 100                           | 0                     |
| `crs:ColorGradeGlobalLum`                 | `colorGradeGlobalLuminance`          | −100 – 100                        | 0                     |
| `papp:ColorGradeBlending`                 | `colorGradeBlending`                 | 0 – 100                           | 100                   |
| `papp:ColorGradeShadowEdge`               | `colorGradeShadowEdge`               | 0.10 – 0.564622                   | 0.564622              |
| `papp:ColorGradeHighlightEdge`            | `colorGradeHighlightEdge`            | 0.564622 – 0.90                   | 0.564622              |
| `crs:PostCropVignetteAmount`              | `vignetteAmount`                     | −100 – 100                        | 0                     |
| `crs:PostCropVignetteFeather`             | `vignetteFeather`                    | 0 – 100                           | 50                    |
| `crs:GrainAmount`                         | `grainAmount`                        | 0 – 100                           | 0                     |
| `crs:GrainSize`                           | `grainSize`                          | 0 – 100                           | 25                    |
| `crs:GrainFrequency`                      | `grainRoughness`                     | 0 – 100                           | 50                    |
| `papp:FilmLook`                           | `filmLook`                           | catalog id (free-form)            | `""`                  |
| `papp:LensProfile`                        | `lensProfile`                        | LCP reference (free-form, #2435)  | `""`                  |
| `papp:FilmStrength`                       | `filmStrength`                       | 0 – 100                           | 100                   |
| `papp:FilmGrain`                          | `filmGrain`                          | 0.00 – 2.92                       | 1.46                  |
| `papp:Profile`                            | `profile`                            | `Auto` \| `Neutral`               | `Auto`                |
| `papp:Look`                               | `look`                               | `Default` \| `Neutral`            | `Default` (legacy)    |
| `crs:LensProfileEnable`                   | `lensProfileEnable`                  | `1` \| `0`                        | `On`                  |
| `papp:LensFrameVersion`                   | `lensFrame`                          | `1`–`2`                           | 2                     |
| `crs:LensProfileDistortionScale`          | `lensCorrectionDistortion`           | 0 – 100                           | 100                   |
| `crs:LensProfileChromaticAberrationScale` | `lensCorrectionCa`                   | 0 – 100                           | 100                   |
| `crs:LensProfileVignettingScale`          | `lensCorrectionVignetting`           | 0 – 100                           | 100                   |
| `crs:PerspectiveVertical`                 | `perspectiveVertical`                | −100 – 100                        | 0                     |
| `crs:PerspectiveHorizontal`               | `perspectiveHorizontal`              | −100 – 100                        | 0                     |
| `crs:PerspectiveRotate`                   | `perspectiveRotate`                  | −10 – 10°                         | 0                     |
| `crs:PerspectiveScale`                    | `perspectiveScale`                   | 50 – 150 %                        | 100                   |
| `crs:PerspectiveAspect`                   | `perspectiveAspect`                  | −100 – 100                        | 0                     |
| `crs:PerspectiveX`                        | `perspectiveX`                       | −100 – 100                        | 0                     |
| `crs:PerspectiveY`                        | `perspectiveY`                       | −100 – 100                        | 0                     |
| `crs:AutoLateralCA`                       | `autoLateralCa`                      | `1` \| `0`                        | `Off`                 |
| `crs:DefringePurpleAmount`                | `defringePurpleAmount`               | 0 – 20                            | 0                     |
| `crs:DefringePurpleHueLo`                 | `defringePurpleHueLo`                | 0 – 100                           | 30                    |
| `crs:DefringePurpleHueHi`                 | `defringePurpleHueHi`                | 0 – 100                           | 70                    |
| `crs:DefringeGreenAmount`                 | `defringeGreenAmount`                | 0 – 20                            | 0                     |
| `crs:DefringeGreenHueLo`                  | `defringeGreenHueLo`                 | 0 – 100                           | 40                    |
| `crs:DefringeGreenHueHi`                  | `defringeGreenHueHi`                 | 0 – 100                           | 60                    |

`crs:Highlights2012` (`highlights`) follows Adobe direction (positive brightens). Flipped 2026-09 without migration; sidecars written by earlier Maple builds with a non-zero value render in the opposite direction from how they were authored. Shared grid thumbnails and 1280 px previews of assets already edited with a non-zero Highlights are not version-keyed and show the old direction until the asset's next edit (#3594).

The seven `crs:Perspective*` keys (#3410) are Adobe's own, read and written **unrescaled**: a Lightroom sidecar's `crs:PerspectiveVertical="-20"` loads as −20 and saves back as −20. What one unit buys geometrically is Maple's own decision — Adobe documents no mapping — and is pinned by the constants in `raw-core/src/stages/perspective/matrix.rs`; see [pipeline](pipeline.md) § Geometry tail. Swift groups the seven under one nested `Perspective` value type where the other three implementations keep them flat, purely to fit `AdjustmentModel.swift` inside the file budget — the wire form, the field names and the copy/paste group are identical everywhere.

Band suffixes are `Red`, `Orange`, `Yellow`, `Green`, `Aqua`, `Blue`, `Purple`, `Magenta` for all four eight-band groups. Crop, culling, metadata, the point tone curves and local adjustments have their own sections below.

One `papp:` key is read by `raw-core` alone and is unmodelled everywhere else, so it survives a Swift/TypeScript/C# read-modify-write through passthrough rather than through the model: `papp:InpaintRemovals` (an array of baked-removal records — region, patch content hash, model id, bake grade; the patch pixels live out of band in `.maple/inpaint/`; `raw-core/src/types/inpaint.rs`). It uses a _tolerant_ reader: an element this build does not recognise (an unknown `kind`, or an element that is not an object) is skipped so a sidecar from a newer build still opens, while a recognised shape with a corrupt field fails the parse loudly, as it always has: an attribute that is not valid JSON or not an array, or a removal whose `region` is not four numbers, whose `patch` or `model` is not a string, or whose `bake` is not an object of numeric `temp`, `tint` and `ev`. #3933 adds checks that only keep a record from being applied. A recognised removal is refused when its `schema` is anything other than `2` (a record from a newer build is never read as schema 2; a record with no `schema` key predates the tag and reads as schema 2), when its `region` is not a finite, non-empty rectangle inside the frame, when a bake value is not finite, or when its `patch` or `model` is not a plain file name (empty, `.`, `..`, or containing `/`, `\` or NUL). The per-record reader (`decode_removals`) returns a typed error for all of these. The sidecar parse treats a record refused only by one of the new checks like an unknown element kind: it is not applied, the parse succeeds, the photo renders, and the rest of the sidecar is unaffected; the cause is logged to stderr and is not surfaced anywhere else, because the parsed model has no field for "not applied" content. A sidecar that parsed before #3933 still parses and one that failed still fails (a malformed record still fails even when it also carries a new refusal); only the set of applied records shrinks. `raw-core` never writes this key and has no passthrough, so the record's bytes survive a save only on the hosts that keep unmodelled attributes verbatim (Swift, TypeScript, C#). Whether a damaged or newer-version removal should instead refuse the whole sidecar, or whether the malformed ones should stop doing so, and how the user is told, is an open owner decision on #3936 (#4495, question 4). Local adjustments used to be the second member of this pair (`papp:LocalAdjustments`, a compact-JSON attribute); #358 moved it onto a canonical, nested-element wire form — see "Local adjustments" below.

## Enum fields and parse strictness

The wire spelling of every enum is the canonical variant name (`ChromaticAdaptation`, `RatioPreserving`, `DiagonalRec2020`), except `crs:ConvertToGrayscale` (Adobe's `True`/`False`) and the two ACR checkboxes `crs:LensProfileEnable` and `crs:AutoLateralCA` (Adobe's `1`/`0`).

| Field                        | Variants                                                                   |
| ---------------------------- | -------------------------------------------------------------------------- |
| `papp:HighlightRecoveryMode` | `Off`, `Blend`, `Luminance`, `ChromaticAdaptation`, `OklabChromaReduction` |
| `papp:Profile`               | `Auto`, `Neutral` (plus legacy `AcrMatch` → `Auto`)                        |
| `papp:Look`                  | `Neutral`, `Default` (retired; read-only migration into `Profile`)         |
| `papp:WbMethod`              | `Cat16`, `DiagonalRec2020`                                                 |
| `papp:AutoExposure`          | `On`, `Off`                                                                |
| `papp:HotPixelSuppression`   | `On`, `Off`                                                                |
| `papp:Demosaic`              | `Auto`, `Amaze`, `Rcd`, `DualAmaze`, `DualRcd`, `Lmmse`                    |
| `papp:ToneCurveMode`         | `PerChannel`, `RatioPreserving`                                            |
| `crs:ConvertToGrayscale`     | `True`/`true`/`TRUE`/`1`, `False`/`false`/`FALSE`/`0`                      |
| `crs:LensProfileEnable`      | `1`/`true`/`True`/`on`/`On`, `0`/`false`/`False`/`off`/`Off`               |
| `crs:AutoLateralCA`          | `1`/`true`/`True`/`on`/`On`, `0`/`false`/`False`/`off`/`Off`               |

**The four readers deliberately disagree on unknown values.** `raw-core` **rejects** an unrecognised enum value — the whole parse returns an error (`unknown HighlightRecoveryMode: …`, `unknown Profile: …`, `unknown WbScaleVersion: …`, `unknown ConvertToGrayscale: …`). It also rejects a non-numeric or non-finite value on any numeric key, rather than letting `NaN` propagate through a whole render before being zeroed pixel-by-pixel. The Swift, TypeScript and C# readers **drop** an unrecognised enum value and leave the field at its default, so a sidecar written by a newer build still loads in the UI. The practical consequence: an uplevel sidecar opens in the editor with the unknown control neutralized, but fails the render-side parse if the value ever reaches `raw-core`. Two exceptions are shared by all four: `papp:FilmLook` is free-form text and passes through verbatim (an id the catalog does not recognise resolves as identity at render time), and `papp:Profile="AcrMatch"` migrates to `Auto` rather than erroring.

Unknown _attribute names_, as opposed to unknown values, are never an error anywhere — they go to passthrough.

### Legacy aliases and precedence

Two keys have a canonical spelling that must win over a legacy one **regardless of document order**, because Swift's `XMLParser` and C#'s attribute dictionaries iterate unordered:

- `papp:CaptureSharpeningSigma` beats `papp:CaptureSharpeningRadius` (the PSF changed from a tripled box blur to a true Gaussian; the value is not rescaled).
- `papp:Profile` beats the `papp:Look` → `Profile` migration (`Default`/`Auto` → `Auto`, `Neutral` → `Neutral`).

Each reader implements this with a per-element "seen" flag or a two-pass walk (`sigma_seen` / `profile_seen` in `fields.rs`, `captureSharpeningSigmaSeen` / `profileSeen` in `XMPSerialization.swift`, the `legacyDeferred` second pass in `xmp-parser.service.ts`). The flags are scoped to a single element so a second `rdf:Description` is judged on its own attribute set. The legacy keys are read-only: no writer emits them.

## White balance

`crs:WhiteBalance` names a preset. Six names resolve to a temperature/tint pair on read — Daylight (5500/10), Cloudy (6500/10), Shade (7500/10), Tungsten (2850/0), Fluorescent (3800/21), Flash (5500/0). `As Shot` and `Custom` resolve to nothing and leave the model defaults, because an explicit `crs:Temperature`/`crs:Tint` pair (which always wins) is what actually carries the value. `Auto` with neither number is _imported unresolved Auto_ (#4669; `AdjustmentModel.unresolved_auto_wb`, parse state, never a new sidecar key). It is never rewritten: a re-save keeps `crs:WhiteBalance="Auto"` with no numbers and every unknown attribute or element byte-for-byte. Interactive sessions render the first frame As Shot, resolve the pair once in the background with the shared estimator (`stages::imported_auto_wb`, `stages::auto_adjustments_awb::compute_awb` on a 1536 px proxy probe), and re-render once with it overlaid on the render model only. The first frame therefore shows As Shot and shifts once to the pair; that one-time shift is the accepted cost of a fast cold open. The background estimate is cancelled when the photo is left or closed, and on the web whenever an edit needs the render worker, then asked again (#5922, #5923). Export, thumbnails, batch and CLI renders resolve synchronously. Either explicit numeric component takes precedence, is never re-estimated, and supersedes the intent; any numeric WB action (Temperature/Tint edit, preset, sample, As Shot) does the same.

All three editors offer these nine choices (#3307; Windows since #2434's sub-issue). The six illuminant pairs are single-sourced in `raw-core/src/types/adjustment/white_balance_presets.rs` and generated for Swift/TypeScript, so a picker and a name-only imported sidecar resolve identically. They are Robertson slider coordinates evaluated through the camera's existing DCP/`SliderFrame` calibration, not fixed RGB gains. The table preserves the existing XMP interpretation; the ACR corpus contains Daylight, Cloudy, Shade, Tungsten and Flash renders across 18 fixtures. Fluorescent retains the existing 3800/+21 fallback; the corpus has no Fluorescent render and this mode does not claim a measured ACR match.

A named choice writes its explicit numerical pair with `papp:WbScaleVersion="5"` and `papp:WbSource="Preset"`. Custom preserves the current pair and its existing scale version; a manual numerical edit clears the named choice. As Shot restores the current asset's camera reading. These are single undoable actions. Absolute WB transfer keeps a preset's name and pair while clearing any old sample point and derivation version.

An imported foreign sidecar with an authored temperature or tint and a Custom (or absent) preset name is shown as Manual provenance. Maple-authored sidecars keep their existing source semantics, including legacy AsShot omission; an explicit `papp:WbSource` always wins. This inference changes the label, never the stored pair or its scale.

AUTO now writes its corrected #2247 estimate, `crs:WhiteBalance="Auto"`, `papp:WbSource="Auto"`, and `papp:WbAlgorithmVersion` from `auto_adjustments::AUTO_WB_ALGORITHM_VERSION`. Algorithm versions are scoped by `WbSource`: the point sampler has its own `white_balance_sample::WB_ALGORITHM_VERSION`. A stored pair is authoritative and is never silently re-estimated on open. Global AUTO changes exposure/tone/WB together and turns AE Off; the WB picker's Auto changes only WB and preserves tone/AE. Neither path commits a failed, cancelled, or stale recommendation.

Windows models the name and all four provenance attributes too (`XmpWhiteBalance.cs`, consumed on read rather than passthrough), so a sidecar sampled on Web or Apple no longer re-saves its stale `Sampled` label and sample point after a Windows edit of the pair. A Temp/Tint slider write there clears them to Manual/Custom; AUTO stamps `Auto` with the same `AUTO_WB_ALGORITHM_VERSION`, generated into `WhiteBalancePresets.g.cs` alongside the preset vocabulary and pairs. Windows' own eyedropper (`Services/WhiteBalanceSampler.cs`, through `maple_sample_white_balance_oriented`) writes `Sampled` with the point and the sampler's version, and its picker writes the six illuminant pairs as `Preset`, Custom as Manual and As Shot as AsShot — the same choices and provenance as the other two editors.

`raw-core` tracks whether each component was _explicitly present_ (`temperature_seen` / `tint_seen`). An absent `crs:Temperature` means "as shot" — the develop chain substitutes the camera's own value — which is materially different from an explicit `6500`, which since camera-space white balance means "Custom WB dialed to D65". This is why the Web writer skips the pair entirely for an As-Shot model (emitting the display seed would demote a real as-shot render into a float-rounded explicit target), and why the Apple decode path has an internal `omitWhiteBalance` mode that persisted saves can never reach.

### WB slider-scale versioning

Since #5007 this per-field pattern is the _only_ sanctioned mechanism for reinterpretation: any change that alters what an already-stored sidecar value means must ship a stamp plus a load-time converter like this one — there is no global pipeline version left to bump instead.

What a stored `crs:Temperature`/`crs:Tint` pair _means_ has changed five times, so the scale is stamped on the sidecar as `papp:WbScaleVersion`:

| Stamp | Meaning                                                                                                            |
| ----- | ------------------------------------------------------------------------------------------------------------------ |
| `1`   | Pre-camera-space scale: post-DCP CAT16 adaptation relative to a 6500 K / 0 identity.                               |
| `2`   | Camera calibration-frame coordinates with the tint axis **inverted** relative to Adobe.                            |
| `3`   | Calibration-frame coordinates, Adobe's tint direction, at the legacy 1e-4 uv-per-unit magnitude.                   |
| `4`   | Adobe's direction and magnitude, but evaluated on the Hernández-Andrés daylight locus. Never shipped in a release. |
| `5`   | Robertson-native — the pair means exactly what Adobe Camera Raw's own displayed pair means. Current default.       |

Resolution rule, implemented identically in all four readers: an explicit stamp wins. Failing that, a document that carries the Maple `papp:` namespace **and** an explicit authored `crs:Temperature`/`crs:Tint` predates the versioning and is V1. Everything else — no `papp:` namespace at all (an Adobe-authored sidecar, already in Robertson coordinates) or no authored white balance (nothing to convert) — is V5.

Complete V2, V3 and V4 pairs **load-normalize to V5**: the pair converts jointly through physical chromaticity (evaluate on the legacy locus, then invert through Robertson). V1 retains its established post-DCP meaning and resolves through the image's actual calibration metadata at develop time.

Apple and Web preserve a partial imported pair independently from its numerical display values (#3434). Missing Temperature or Tint is distinct from an explicit `6500` or `0`. Current-scale calibrated imports fill the absent axis from the actual decoded camera frame; V2–V4 imports fill it before joint conversion. V1 and uncalibrated/SDR imports retain the core's established resolver behavior. Apple resolves the cold imported live pair through Rust once, including V1; Web's full-XMP WASM render preserves the original presence and scale; the GPU binding resolves that model through a camera calibration cached at session open and applies the same frame delta as Apple. This adds no XMP field or new color math.

Windows also resolves single-axis imports when an external sidecar reload reuses the decoded base. Until the shared resolver supplies the current-scale pair, the previous canvas remains visible; unresolved legacy coordinates never enter the live chain.

Unrelated saves emit only the originally present axis with its original scale (including V2–V4). Actual WB authors replace that intent with their authoritative values; an explicit complete Custom pair writes both axes even at their defaults. Undo snapshots restore the original intent. Ordinary complete-pair writers stamp `1` or `5`; partial imports retain their valid original `1`–`5` stamp.

Implementations: `authored_pair_to_v5` in raw-core's white-balance stage, `xmp-wb-scale.ts` (Web), `WbDngTemperature.authoredPairToV5` (Swift), `XmpWbScaleVersionTests.cs` pins the Windows half.

## Tone curves

Two independent mechanisms, both PV2012-shaped.

**Parametric region sliders** are four ordinary `crs:` attributes — `ParametricHighlights`, `ParametricLights`, `ParametricDarks`, `ParametricShadows`. Adobe's three split-point keys (`ParametricShadowSplit`/`MidtoneSplit`/`HighlightSplit`) map to `parametric_{shadow,midtone,highlight}_split` (#2320; Windows since #3223), `[0, 100]` with per-field defaults 25/50/75 — omitted at _that_ default rather than at 0. raw-core's curve builder and the GPU-live params (`MapleGpuLiveParams`, all hosts) consume them; the scalars-only CPU fallback params (`MapleAdjustmentParams`) carry no split-point fields yet, so Windows' CPU per-tick chain still renders with the 25/50/75 constants.

**Point curves** are the one part of the schema that is not a flat attribute, and there are two independent FAMILIES of them — both structurally modelled, both PV2012-shaped, applied at different points in the pipeline. Eight parent elements in canonical emit order, each wrapping an `rdf:Seq` of `rdf:li` leaves holding `"x, y"` text:

- Scene-linear (`#365`, `#273`): `papp:SceneLinearToneCurve` (luma), `…Red`, `…Green`, `…Blue`. Applied _pre-view-transform_, in scene-linear light, luma-coupled for the luma curve (hue-preserving).
- Display-referred (`#2232`): `crs:ToneCurvePV2012` (master), `…Red`, `…Green`, `…Blue`. Applied _post-AgX_, in display-linear `[0, 1]`, evaluated independently per R/G/B channel — matching Adobe Camera Raw's own point-curve behaviour, not luma-coupled.

```xml
      <papp:SceneLinearToneCurve>
        <rdf:Seq>
          <rdf:li>0, 0</rdf:li>
          <rdf:li>127.5, 140.25</rdf:li>
          <rdf:li>255, 255</rdf:li>
        </rdf:Seq>
      </papp:SceneLinearToneCurve>
      <crs:ToneCurvePV2012>
        <rdf:Seq>
          <rdf:li>0, 0</rdf:li>
          <rdf:li>128, 150</rdf:li>
          <rdf:li>255, 255</rdf:li>
        </rdf:Seq>
      </crs:ToneCurvePV2012>
```

Coordinates are stored on the model in `[0, 1]` and written in PV2012's `[0, 255]` wire domain (the SAME wire convention for both families), rescaled at the serializer boundary and passed through the same two-decimal number codec. **Identity is silence** — an identity curve is the empty point list and emits no element at all, not an empty `rdf:Seq`, so an unedited sidecar keeps the bytes it had before point curves existed. A malformed `rdf:li` is dropped rather than failing the parse. Readers match `rdf:li` on its local name so a sidecar that binds RDF to a different prefix still parses.

The two families are different QUANTITIES, not different spellings of the same one: the `papp:` curves apply pre-view-transform in scene-linear light, while a `crs:ToneCurvePV2012` curve was authored against Lightroom's own display transform and only means anything after one. Before `#2232`, `crs:ToneCurvePV2012*` rode the unknown-node passthrough bucket, re-emitted verbatim but never rendered; `#2232` gives it a real pipeline slot (`stages::display_tone_curve`, post-AgX) and moves it off the passthrough pipe onto the `display_tone_curve_*` model fields — a Lightroom-authored curve now renders in Maple rather than surviving only as inert bytes. The two families can coexist on one image: a Lightroom import keeps its `crs:` curve until the user re-authors in Maple's own scene-linear editor.

**Oklab secondary colour curves (#5041)** are a third family in the same container form: six more parents, `papp:ColorCurveHueVsHue`, `HueVsSat`, `HueVsLuma`, `LumaVsSat`, `SatVsSat` and `SatVsLuma`, emitted after the eight tone curves in that order, each an `rdf:Seq` of `"x, y"` leaves in the `[0, 255]` wire domain. The model keeps `[0, 1]` with `y = 0.5` neutral (so a Hue vs Hue knot at `128` means no hue shift), the x axis is hue (`degrees / 360`), log-EV lightness, or normalised chroma depending on the curve, and an empty list is identity and emits nothing. A sidecar written before these fields existed parses to six empty curves and the default `papp:ColorGradeBlending` / `ShadowEdge` / `HighlightEdge`; a default model serializes none of them, so old sidecars render unchanged and no converter is needed (#5007). The byte-parity block is pinned in `tests_color_curves.rs`, `ColorCurveXMPTests.swift`, `color-curves-xmp.spec.ts` and `ColorCurveXmpTests.cs`.

## Local adjustments

Masked, per-region edits (linear "gradient" masks, radial "circular gradient" masks, and — #3271 — host-supplied bitmap masks and the whole-image "Everywhere" fallback, plus — #360 — painted brush strokes) are the one field the schema table above deliberately excludes — `local_adjustments` is a `Vec<LocalAdjustment>` with its own nested shape, not a flat attribute, and the schema-drift test in `types/adjustment/schema/tests.rs` allow-lists it for exactly that reason. `mask_rasters` (the bitmap masks' pixel data, resolved from the host's raster registry — see below) sits beside it on the same allow-list for the same reason: structured, non-scalar data, never copied by paste.

**Wire form uses the Adobe Camera Raw correction structure** for geometry and ordered masks. This establishes structural interchange; the independent ACR pixel reference required by #1478 remains separate: `crs:GradientBasedCorrections` (linear) and `crs:CircularGradientBasedCorrections` (radial), each an `rdf:Seq` of `rdf:li` → `rdf:Description` "corrections" carrying the slider values, with one nested `crs:CorrectionMasks > rdf:Seq > rdf:li` holding the mask geometry:

The normalized gradient endpoints (`ZeroX`, `ZeroY`, `FullX`, `FullY`) and radial bounds (`Top`, `Left`, `Bottom`, `Right`) round to six decimals, halfway away from zero, with trailing zeros and the trailing decimal point trimmed; rounded zero emits `0`. Thus `0.300698` survives a save, while `0.3` retains its existing spelling. This precision repair uses the existing fields and readers, with no schema-version change. Angle, feather, correction sliders and range refinement keep their existing codecs. Four-host regression fixtures cover fine endpoints and a narrow radial mask over repeated round trips (#3875).

```xml
<crs:GradientBasedCorrections>
  <rdf:Seq>
    <rdf:li>
      <rdf:Description
        crs:What="Correction"
        crs:CorrectionAmount="1"
        crs:CorrectionActive="True"
        crs:LocalExposure2012="0.5"
        crs:LocalContrast2012="10">
        <crs:CorrectionMasks>
          <rdf:Seq>
            <rdf:li
              crs:What="Mask/Gradient"
              crs:MaskValue="1"
              crs:ZeroX="0.2" crs:ZeroY="0.3"
              crs:FullX="0.8" crs:FullY="0.7"
              papp:LocalFeather="0.5"/>
          </rdf:Seq>
        </crs:CorrectionMasks>
      </rdf:Description>
    </rdf:li>
  </rdf:Seq>
</crs:GradientBasedCorrections>
```

`crs:What="Correction"` is Adobe bookkeeping, written unconditionally and ignored on read (same role as the top-level `crs:Version`/`crs:HasSettings` trio). `crs:CorrectionAmount` and `crs:CorrectionActive` are **not** ignored — Maple's own writer always emits `"1"` / `"True"`, but the reader honours both for third-party input: `CorrectionActive="False"` drops the whole correction (Lightroom's own "disabled pin" semantics — Maple has no present-but-inactive layer state to preserve it as), and `CorrectionAmount` (Adobe's 0–1 overall-strength dial) scales every wired slider by that amount at parse time, the same effect Adobe's own Amount slider has on its stored per-control deltas.

**Slider mapping.** Every `PartialAdjustments` field has a direct Adobe key (`crs:Local{Exposure,Contrast,Highlights,Shadows,Whites,Blacks}2012`, `crs:LocalSaturation`, `crs:Local{Temperature,Tint}`) except `vibrance`: Adobe's local-correction struct has no vibrance control, only saturation, so it rides Maple's own `papp:LocalVibrance` — the same "papp: for what Adobe has no equivalent for" rule the top-level schema follows. `hue` maps to `crs:LocalHue` on Adobe's own ±1 scale (Maple's slider is ±100, so the writer divides by 100 and the reader multiplies back), written at **four** decimals rather than the canonical two on every platform so a fractional slider value survives the scale change (−42.5 → `-0.425`; two decimals would persist `-0.43` and read back −43 — the shared fixture's linear layer carries exactly that value to pin it, #3400); the exact Adobe scale is best-effort until a Lightroom-authored sidecar carrying a hue-adjusted local correction exists as a fixture to pin against. Only fields actually set (`Some`) are written; an absent key reads back as `None`, not zero.

**Spatial sliders (#3407).** The six spatial controls carry Adobe's own keys: `crs:LocalTexture`, `crs:LocalClarity2012`, `crs:LocalDehaze`, `crs:LocalSharpness`, `crs:LocalLuminanceNoise`, `crs:LocalDefringe`. All six use the ±1 FRACTION scale Lightroom writes — the `crs:LocalHue` convention, not the 1:1 convention the ten older keys use — so a Lightroom Clarity of +35 stores as `"0.35"`, and Maple's writer divides its ±100 slider by 100 through the same four-decimal formatter `crs:LocalHue` uses. Two decimals would quantise the ±100 slider to whole units. Maple emits them in that order, after `crs:LocalHue` and before the `papp:Range*` block. `crs:CorrectionAmount` scales them like every other stored delta, and omit-on-default applies: an unset control emits no key at all, so an unedited correction re-saves byte-identically. The shared cross-language fixture's radial layer carries all six at non-default values (18 / 35 / −22.5 / 66 / 40 / 75) so the four writers are pinned on the keys, the scale and the order together.

**Range refinement.** A correction may carry a colour-range refinement (#3270) that narrows its primary mask further — a per-pixel factor multiplied into the mask weight, evaluated on the pixel entering the local-adjustments stage so it tracks upstream exposure and white balance instead of chasing the layer's own edit. It has no Adobe schema to borrow (Adobe's own range masks are undocumented), so it is Maple-private by design: seven `papp:Range*` attributes on the SAME `rdf:Description` the sliders live on — `papp:RangeKind="Color"`, then `papp:RangeHue`, `papp:RangeHueWidth`, `papp:RangeChromaMin`, `papp:RangeLMin`, `papp:RangeLMax`, `papp:RangeFeather`. Absent entirely (no `papp:RangeKind`) means no refinement; a reader that doesn't understand these attributes still applies the correction through the primary mask alone, which is the graceful degradation. A `papp:RangeKind` value other than `"Color"` is treated the same as absent (forward-compat with a future range shape). Both UI hosts author these attributes from the mask panel's Colour range block (#362) — web and Apple; Windows models the fields but has no control for them. The eyedropper seeds `papp:RangeHue`, `papp:RangeChromaMin`, `papp:RangeLMin` and `papp:RangeLMax` from a clicked pixel and rounds them to the two decimals these writers emit (`raw_core::stages::mask_range_sample`), so what the panel holds after a pick is byte-for-byte what the sidecar says; `papp:RangeHueWidth` and `papp:RangeFeather` are only ever moved by their sliders.

Web and Windows model both `hue` and the Color range on linear/radial layers (#3335), so reading an Apple-authored correction, changing an unrelated global control, and saving preserves them. The shared two-layer canonical fixture includes hue (including explicit zero) and all six Color coordinates on both mask kinds. `CorrectionAmount` scales hue along with the other sliders; it never scales the range coordinates. Missing Color coordinates use raw-core's defaults (55°, 25°, 0.02, 0.15, 0.95, 0.3); a present corrupt coordinate neutralizes the range in these tolerant UI readers. Canonical writers emit every coordinate. These are existing wire fields, so this host-model repair introduces no schema or pipeline-output version change.

**Bitmap and Everywhere masks (#3271).** A host-supplied raster selection (a Vision person/skin mask today) and the "apply everywhere" fallback share a third container, `crs:MaskGroupBasedCorrections` — Lightroom 11+'s own shape for its AI masks (Select Subject, Select Sky, …), reused here rather than inventing a Maple-private one. Each mask leaf is `crs:What="Mask/Image"`; a Maple-authored one additionally carries `papp:MaskSource`, which is what makes it recognized:

```xml
<rdf:li
  crs:What="Mask/Image"
  crs:MaskSubType="1"
  crs:MaskValue="1"
  papp:MaskSource="PersonSkin"
  papp:MaskPerson="0"
  papp:MaskFacialSkin="True"
  papp:MaskBodySkin="True"
  papp:MaskModel="apple-vision-person-instance/1"
  papp:MaskDigest="a1b2c3d4e5f60718"/>
```

`papp:MaskSource="Everywhere"` needs no other attribute (weight 1 everywhere; the no-person-detected fallback). `papp:MaskSource="PersonSkin"` requires `papp:MaskDigest` — 16 lowercase hex chars identifying the raster in the host's process-wide registry — as a **hard parse error** if absent, the same "no silently-invented default" rule the geometric masks' required coordinates follow: an unregistered digest can never resolve to pixels, so a default there would render as permanently nothing with no signal anything was wrong. `papp:MaskPerson` (which detected person, `0`-indexed), `papp:MaskFacialSkin`, and `papp:MaskBodySkin` (which sub-regions the recipe includes) default to `0`/`True`/`True` when absent; `papp:MaskModel` (the segmentation model identifier) defaults to empty. `papp:MaskSource="Sky"` (#361) is a sky selection identified by model + digest alone — same required-`papp:MaskDigest` rule, `papp:MaskModel` defaulting to empty, and no person/skin attributes on the wire (ignored when a hand-edited sidecar carries them).

**The sidecar never carries raster pixels, only the recipe.** `raw_core::types::local_adjustment::Mask::Bitmap`'s `raster_id` — the in-process handle a render actually samples — is **not** written to XMP at all; it always parses to `0` (unresolved) and is resolved afterward against whichever raster the host has registered under `papp:MaskDigest`, by the host's own raster registry (`maple_mask_raster_register` / `_release`; see `docs/pipeline.md`'s FFI table). A digest with no matching registered raster resolves to weight 0 — never a silent fallback to a global correction — so a sidecar opened on a device that hasn't (yet) regenerated the mask renders its OTHER edits normally, with just the masked region inert until the raster is available again.

**Brush masks (#360) — Maple-owned.** A painted stroke lives in Maple's own container, `papp:BrushCorrections`, never in Adobe's `crs:PaintBasedCorrections`. Lightroom's paint shape (one mask leaf per stroke run with `crs:Radius`/`crs:Flow`/`crs:CenterWeight` on the leaf, a nested `crs:Dabs > rdf:Seq` of `d x y` items, and `crs:MaskValue="0"` for erase) cannot be re-emitted from Maple's per-dab model without loss, so `crs:PaintBasedCorrections` is **byte-for-byte passthrough on every platform** (§ "Passthrough") and a Lightroom brush stroke survives a Maple save untouched. The correction structure is the same as the Adobe containers above (an `rdf:Seq` of `rdf:li` → `rdf:Description` carrying the `crs:Local*` sliders, one nested `crs:CorrectionMasks` leaf); the leaf is versioned and carries the ordered dab series:

```xml
<papp:BrushCorrections>
  <rdf:Seq>
    <rdf:li>
      <rdf:Description
        crs:What="Correction"
        crs:CorrectionAmount="1"
        crs:CorrectionActive="True"
        crs:LocalExposure2012="0.5">
        <crs:CorrectionMasks>
          <rdf:Seq>
            <rdf:li
              crs:What="Mask/Paint"
              crs:MaskValue="1"
              papp:BrushVersion="1"
              papp:Dabs="0.25 0.3 0.05 0.5 0.8 0 0.3 0.35 0.05 0.5 0.8 0"
              papp:BrushDigest="0123456789abcdef"/>
          </rdf:Seq>
        </crs:CorrectionMasks>
      </rdf:Description>
    </rdf:li>
  </rdf:Seq>
</papp:BrushCorrections>
```

**Version 1 (`papp:BrushVersion="1"`, `BRUSH_VERSION` in the `local-mask-wire` codegen).** `papp:Dabs` holds six whitespace-separated tokens per dab, `x y radius feather weight erase`: `center` is normalized full-frame; `radius` is a fraction of the image WIDTH and the stamp is circular in pixel space; `feather` is the soft-edge fraction of the radius (`0` = hard disc); `weight` (`0…1`) is the dab's peak value, the pressure→flow modulation; `erase` is exactly `0`/`1` and subtracts instead of adding, so one series holds paint and erase together. Positions and radius ride the six-decimal mask-coordinate codec; feather and weight ride four decimals (the rasterizer quantizes to R8, so deeper precision would be unwritten precision). A leaf with a missing or unknown `papp:BrushVersion` is never misread; a change to the dab encoding bumps the version. The container is all-or-nothing: if any correction in it cannot be read, no reader models any of it, and the Apple and Web writers keep the whole element verbatim as passthrough so a save never drops a newer stroke. A missing `papp:Dabs` is an empty stroke (weight 0); a present-but-malformed series is a hard parse error in raw-core and drops the correction in the tolerant readers. `papp:BrushDigest` (16 lowercase hex) is only a name for the registered raster, never a content check: each host derives it with its own FNV-1a payload, so the same dabs can carry different digests on different hosts. Web registers under the digest a layer carries and mints one only when it is absent or malformed; Apple re-mints it from the dabs when it rasterizes; raw-core keeps it verbatim. The shared literal pins a fixed digest only to prove every writer emits the attribute identically. Paint is never a group component: a `Mask/Paint` leaf in the group container drops the whole group, on every platform. Rust, Apple and Web model the container and pin the same `CANONICAL_BRUSH_BLOCK` literal; Windows passes it through unmodelled; Linux renders it through raw-core and, like every child it does not edit, keeps both brush containers byte-for-byte on save.

**Rasterization.** The sidecar carries dabs, never pixels; the in-process registry id is never written and parses to `0`. Interactive hosts rasterize each stroke onto the 1024-long-edge grid and register it (Apple: `maple_brush_rasterize` + `maple_mask_raster_register`; Web: the worker's fused `brush_raster_register`). Headless renders have no host registry, so raw-core's develop and export entries (`with_brush_rasters`, once per render, before any stage) rasterize every brush that does not already resolve onto the same grid. That is what makes a brush render in the API's sidecar thumbnails and previews (`maple_export_recipe_derivative_to_file`), its exports (`maple_export_recipe_to_file`), `maple-cli` and Windows exports exactly as in the editor.

**Mask geometry.** A linear mask's `start`/`end` map directly onto Adobe's `ZeroX/ZeroY` (0%-effect line) → `FullX/FullY` (100%-effect line); these four are **required** on a recognized mask — missing or non-numeric is a hard parse error rather than a silently invented `0`/`1` default, since that would place a plausible-looking mask in the wrong spot with no signal anything was wrong. Adobe's linear mask carries no separate feather magnitude — the Zero→Full distance _is_ its transition — so Maple's `feather` (independent of the endpoints) rides `papp:LocalFeather`; a foreign gradient without that attribute defaults to `0.5`. A radial mask maps onto Adobe's bounding-box form: `crs:Top/Left/Bottom/Right` (also required) = `center ± radii`, `crs:Angle` in degrees, `crs:Feather` 0–100, `crs:Flipped` = `invert`. Adobe's `crs:Roundness` (ellipse-vs-rounded-rect blend) and `crs:Midpoint` (where the falloff begins) have no Maple equivalent: the writer fixes them at `"0"` (pure ellipse) and `"50"` (Adobe's own default) and the reader ignores both — a foreign radial mask with non-zero roundness in these older individual containers imports as the nearest ellipse. Group-container readers reject unsupported roundness or midpoint instead of approximating it. The feather/inversion mapping here is the version-1 convention; version-2 radial leaves use the mapping documented below. `crs:MaskValue="1"` and `crs:What` (`Mask/Gradient` or `Mask/CircularGradient`) are the other Adobe bookkeeping attributes on the mask `rdf:li`; a mask leaf is always written self-closing but a reader accepts either XML shape for it (`<rdf:li .../>` or the equivalent no-text `<rdf:li ...></rdf:li>` pair).

**Cross-type order (#4427).** Adobe's schema keeps each mask kind in its own top-level array, so the wire form always groups layers into up to four contiguous runs — all `GradientBasedCorrections`, then all `CircularGradientBasedCorrections`, then all `papp:BrushCorrections`, then all `MaskGroupBasedCorrections` (bitmap, Everywhere and groups). Layers apply in stack order and several controls do not commute, so a stack that interleaves kinds records its order explicitly: every correction's `rdf:Description` then carries `papp:LayerOrder="N"`, its 0-based position in the model stack, on its own line directly after `crs:CorrectionActive`:

```xml
<rdf:Description
  crs:What="Correction"
  crs:CorrectionAmount="1"
  crs:CorrectionActive="True"
  papp:LayerOrder="0"
  crs:LocalExposure2012="0.2">
```

- **What the number means.** `N` is a sort key: any finite number, ordered numerically. A host that keeps no keyed correction verbatim (see below) numbers its stack `0…n-1`, so raw-core, Apple, Web and Windows write the same keys for the same stack.
- **Written only when needed.** When nothing keyed is kept verbatim and the stack's kinds already appear in container order, no key is written at all, so every sidecar that never interleaved kinds keeps its exact bytes. Once any layer sits above a layer of a later container, every modeled correction is stamped.
- **Read all-or-nothing.** When every correction a reader models carries a valid key, the reader sorts its layers by key (ties keep document order); if any modeled correction lacks one, the reader keeps the per-kind document order. A sidecar written before #4427, or one Lightroom re-saved and added an unkeyed correction to, therefore loads exactly as it always did. A malformed or non-finite key is a hard parse error in `raw-core` and reads as absent in the Swift, TypeScript and C# readers, which then fall back to document order.
- **Corrections kept verbatim keep their place.** Hosts re-emit some corrections from source without modelling them: Windows always does for `papp:BrushCorrections` and for bitmap/Everywhere group corrections; Apple and Web do for a brush container holding a stroke they cannot read (an unknown `papp:BrushVersion`) and for unsupported group corrections. Their keys are never rewritten. When any of them carries a key, the writer always stamps, and keeps keys stable instead of renumbering: the longest run of layers whose read keys are still in increasing model order keeps those keys, and every other layer (new or moved) gets a key between the layer below it in the model and the next kept layer or verbatim correction above that — `upper − 1` at the bottom, `floor(lower) + 1` at the top, the midpoint otherwise — written with the six-decimal mask-coordinate codec. Ties in the longest run resolve to the earliest predecessor and the latest end, so every host picks the same layers. If six decimals can no longer separate two written keys (or a key from a verbatim one) — say after dozens of layers appended under a verbatim correction — the writer re-spaces every modeled layer evenly inside the gap between the verbatim keys around it (`highV − c + j` below the lowest, `floor(lowV) + 1 + j` above the highest), so written keys are always distinct and on the right side of every verbatim key. (A hand-edited sidecar can still defeat this, by giving a layer a key with more than six decimals that sits between two verbatim keys only 0.000001 apart; that layer ties and falls back to document order. A Maple writer never produces it, because no six-decimal key lies strictly between two such neighbours.) Adding or deleting a layer therefore never moves an existing layer across one the host does not model, and because no existing key changes, the keys a session read stay valid through any number of saves. A layer added in a session follows the layer below it; if that layer is deleted before the sidecar is reopened, the new layer moves with it to the next one down. raw-core has no passthrough, and Linux edits no local adjustments and keeps every container byte-for-byte, keys included.
- **Lightroom.** `papp:LayerOrder` is a Maple attribute on Adobe's own correction struct, so Lightroom reads the containers unchanged and ignores the key.

The key is additive: an absent key means today's behaviour, so it needs no schema version, and a keyed sidecar renders the same layers in the same order on every host — the CPU stage and the GPU chain both apply `local_adjustments` in model order. The attribute name is single-sourced as `LAYER_ORDER_ATTRIBUTE` in the `local-mask-wire` codegen. Every writer pins the same interleaved two-layer literal (`CANONICAL_ORDER_BLOCK` in `tests_local_adjustments_order.rs`, `LocalAdjustmentOrderTests.swift`, `local-adjustments-order.spec.ts`, `XmpLayerOrderTests.cs`), and the hosts that keep corrections verbatim pin the same passthrough case (`BRUSH_V2_BLOCK` / `PASSTHROUGH_ORDER_BLOCK`: a new layer inserted at the bottom of a stack holding a stroke they cannot read is keyed `-1` while every existing key, the stroke's included, stays put). Apple keeps the stroke's container byte-for-byte; Web and Windows re-serialize a passthrough brush container (XML-equivalent, as before #4427), so their tests compare it against their own unedited passthrough form.

**Indentation** follows the one document-wide ladder (§ "Indentation"): the container sits with the other children of `rdf:Description` at six spaces, and every nested level — `rdf:Seq`, `rdf:li`, the correction's `rdf:Description` and its attributes, `crs:CorrectionMasks`, its `rdf:Seq`, the mask leaf and its attributes — steps two further. In the whole-document writers the containers come after the point tone curves and before the passthrough nodes; the Windows writer additionally remembers where each container sat relative to passthrough content on read and puts it back there on write, exactly as it does for the tone-curve blocks (§ "Passthrough" / `ChildSlot` in `XmpSidecarDocument.cs`).

**Tolerant reader**, matching the JSON-era contract this format replaces: a `crs:CorrectionMasks` entry whose `crs:What` isn't one Maple recognizes (`Mask/Gradient`, `Mask/CircularGradient`, `Mask/Paint` inside `papp:BrushCorrections`, or `Mask/Image` WITH a recognized `papp:MaskSource`) drops that one correction rather than failing the whole subtree or the parse. That last clause matters for `Mask/Image` specifically: Lightroom's own AI masks carry that same `crs:What` with a `crs:MaskDigest` but no `papp:` recipe at all — Maple has no way to regenerate pixels it never computed, so those are tolerated exactly like a range mask, dropped rather than erroring. The four readers then split the same way they do on unknown enum values (§ "Enum fields and parse strictness"): in `raw-core` a _recognized_ mask's required geometry (or, for `Mask/Image`, its required `papp:MaskDigest`, or, for `Mask/Paint`, its `papp:Dabs` series when present), or a correction's known numeric attributes, failing to parse as a finite number is a hard parse error, matching every other numeric key in the schema; the Swift, TypeScript and C# readers instead **drop** a correction whose required geometry is missing or corrupt (never invent a `0`/`1` placement) and read a corrupt slider value on an otherwise valid correction as "not set", so the sidecar still opens in the editor with everything else intact.

**Migration.** Slice 1 of #280 shipped a stop-gap wire format: a single `papp:LocalAdjustments` attribute holding compact JSON (`raw-core/src/types/local_adjustment/wire.rs`). #358 replaced the write side with the canonical nested form above; the JSON attribute is still _read_ — so a hand-authored pre-#358 fixture still loads — but no writer emits it anymore. If a document somehow carries both (a hand-edited fixture; never Maple's own output), **the canonical nested form wins**: `raw_core::xmp::parse` applies the legacy attribute first, wherever it appears in document order, then overwrites `model.local_adjustments` with whatever the canonical-form walker collected, provided that walker found at least one layer.

**Modeled on all four platforms.** Unlike `papp:InpaintRemovals`, the linear/radial/group containers are first-class fields everywhere: each host carries a hand-written `LocalAdjustment` / `LocalMask` / `PartialAdjustments` mirror on its model (`local-adjustment.ts`, `LocalAdjustment.swift`, `Models/LocalAdjustment.cs` — hand-written because `local_adjustments` is deliberately outside `ADJUSTMENT_SCHEMA` codegen) and all four serializers emit the block above byte-for-byte from the same layers, pinned by one shared two-layer literal duplicated across `tests_local_adjustments.rs`, `LocalAdjustmentXMPTests.swift`, `local-adjustments.spec.ts` and `XmpLocalAdjustmentsTests.cs`. Those container names are therefore in every reader's managed-child set (`XMPKnownFields.managedChildElements`, `localAdjustmentContainerKind` in `xmp-passthrough.ts`, `XmpLocalAdjustments.ContainerTagFor` in `XmpParser.cs`) so they hydrate the model and never also ride the passthrough pipe. The consequence of modeling rather than passing through: a Lightroom correction inside these containers is re-emitted from Maple's model, so its attributes Maple has no field for (`crs:LocalClarity2012`, `crs:MaskName`, `crs:CorrectionRangeMask`, …) do not survive a Maple save. Maple's own `papp:BrushCorrections` is modeled on Rust, Apple and Web (pinned by the shared `CANONICAL_BRUSH_BLOCK` literal) and passed through on Windows, while Adobe's `crs:PaintBasedCorrections` is modeled nowhere and passes through verbatim everywhere.

**Ordered groups (#3408).** A geometric composition uses `crs:MaskGroupBasedCorrections`, with every component inside the correction's `crs:CorrectionMasks > rdf:Seq`. Components are evaluated in order from weight zero: Add `w + (1 - w) * c`, Subtract `w * (1 - c)`, Intersect `w * c`. Component inversion replaces `c` with `1 - c` first; group inversion replaces the final weight with `1 - w`, then clamped per-layer opacity multiplies it. The correction's controls run once with that composed coverage and any range refinement. Empty groups, non-finite group opacity, and a group missing any bitmap raster contribute zero, including when inverted; an unresolved subtract component cannot widen the correction.

The committed Lightroom Classic 15.6 / Camera Raw 18.7 exports under `test-fixtures/local-adjustments/` establish the actual Adobe wire fields: Add is `MaskBlendMode=0`, `MaskValue=1`; Subtract is `MaskBlendMode=1`, `MaskValue=0`, `MaskInverted=false`; Intersect uses the same mode/value with `MaskInverted=true`. `MaskSubType` does not encode these geometric operations. Maple writes an explicit `papp:MaskCombine="Add|Subtract|Intersect"` so each operation retains independent inversion, plus `papp:MaskGroupVersion="1"`, `papp:MaskGroupOpacity` and `papp:MaskGroupInverted` on the correction. Unknown versions remain opaque on the hosts. Geometric group coordinates and opacity use round-trip numeric precision; the older linear/radial canonical literals remain unchanged.

Modern radial leaves (`crs:Version="2"`) use `Feather / 50` and the opposite `Flipped` sense from version 1 or version-absent leaves (`Feather / 100`). Group readers accept only the modeled ellipse (`Roundness=0`, `Midpoint=50`, defaults when absent). Unsupported shape parameters, inactive components, unknown blend operations and invalid boolean flags leave the whole correction unmodeled, preserving its source XML on the hosts. The exports prove serialization, not Adobe soft-edge pixel equivalence. Local slider calibration against Adobe, including the exposure unit mapping, remains part of #1478; these fixtures do not qualify it.

**The third container, per host (#3271, #3282, #3300, #3408).** Rust, Apple and Web support geometric groups and the existing bitmap/everywhere leaves. Windows models geometric groups; a group containing a bitmap, Everywhere or another unsupported leaf remains opaque in its entirety.

| Host    | Group model and wire                                      | Raster registry                 | Raster source                           |
| ------- | --------------------------------------------------------- | ------------------------------- | --------------------------------------- |
| Rust    | `Mask::Group`, `raw_core::xmp::local_adjustments`         | raw-ffi or raw-wasm registry    | supplied by the host                    |
| Apple   | `LocalMask.group`, `XMPSerialization+MaskGroups.swift`    | raw-ffi                         | Vision person/skin segmentation (#3284) |
| Web     | `LocalMask` `group`, `xmp-local-adjustments.ts`           | raw-wasm worker registry        | segmentation source remains #3300       |
| Windows | `MaskGroup`, `XmpMaskGroups.cs` / `XmpMaskGroupWriter.cs` | geometric groups need no raster | no bitmap source                        |

Web and Apple expose ordered component selection, add/subtract/intersect, inversion, feather and opacity; Apple additionally shows selected geometric handles and the group's composed coverage. Windows exposes geometric component authoring with the same operations and selected-component handles, reads and saves those groups, and passes their complete flat representation to Rust.

Host group templates keep opaque corrections beside modeled layers with stable host-only slot IDs, so deleting an earlier layer cannot move a surviving layer across a foreign pin. New layers append inside the existing sequence when it accepts entries. Unknown correction/component attributes and child nodes travel with their modeled owner through edits. Apple and Windows keep opaque correction source fragments byte-for-byte, adding inherited namespace bindings where needed; Web follows its existing DOM normalization contract, then subsequent saves are fixed points. The existing bitmap/everywhere canonical fixture is unchanged. Raw-core's fragment serializer has no source template and only emits modeled corrections. A Web bitmap remains inert until its raster is registered; when it is inside a group, the entire group remains inert until all required rasters resolve.

Implementation: `raw-core/src/xmp/local_adjustments/` — `mod.rs` (`LocalAdjustmentsWalker`, the document-structure state machine), `parse.rs` (attribute-level parsing), `serialize.rs` (`serialize_local_adjustments`, the fragment emitter); `xmp-local-adjustments.ts` (Web), `XMPSerialization+LocalAdjustments.swift` (Apple), `XmpLocalAdjustments.cs` (Windows).

## Repair spots

The clone / heal brush (#3409) stores an ordered list of circular spots in Adobe's own `crs:RetouchAreas` container, so a spot authored in Maple renders in Lightroom and a Lightroom-authored spot loads here. Each entry is an `rdf:li` → `rdf:Description` naming the spot type and the source point, with the destination disc carried by a nested `crs:Masks` circular leaf:

```xml
<crs:RetouchAreas>
  <rdf:Seq>
    <rdf:li>
      <rdf:Description
        crs:SpotType="heal"
        crs:SourceState="sourceSetExplicitly"
        crs:Method="circle"
        crs:SourceX="0.750000"
        crs:SourceY="0.500000"
        crs:Opacity="1.000000"
        crs:Feather="0.500000"
        crs:Seed="0">
        <crs:Masks>
          <rdf:Seq>
            <rdf:li
              crs:What="Mask/CircularGradient"
              crs:MaskValue="1"
              crs:X="0.250000"
              crs:Y="0.500000"
              crs:Radius="0.050000"
              crs:Flow="1"
              crs:CenterWeight="0"/>
          </rdf:Seq>
        </crs:Masks>
      </rdf:Description>
    </rdf:li>
  </rdf:Seq>
</crs:RetouchAreas>
```

**Coordinates and radius.** `crs:X`/`crs:Y` (destination) and `crs:SourceX`/`crs:SourceY` are normalized `[0, 1]` full-frame coordinates, origin top-left, over the **upright** (EXIF-oriented) image — the same convention masks use. `crs:Radius` is deliberately NOT: it is a fraction of the upright image **width**, applied to both axes, so the disc is a circle in pixels. A mask's "circular" radial shape is an ellipse on a non-square frame and that is fine for a gradient; a clone patch copied through an elliptical stencil would not be the shape the user drew.

**Frame stamp (`papp:RetouchFrameVersion`, #4473).** Before the stamp existed Apple and Web authored spots over the upright image while Windows stored decode-frame (sensor) fractions, and every render read the list as sensor-framed, so on an EXIF-rotated RAW the hosts disagreed about where a spot sits. Every host now authors upright and writes `papp:RetouchFrameVersion="2"` whenever the list is non-empty. An unstamped Maple list predates the stamp and means the legacy sensor frame, so each reader converts it on load:

| Reader                     | Unstamped Maple list (a `papp:` namespace is present)                                                                                                                                                                                                                                                                                                                                      | Unstamped list with no `papp:` namespace (Lightroom) | `papp:RetouchFrameVersion="2"` |
| -------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | ---------------------------------------------------- | ------------------------------ |
| raw-core (`retouch_frame`) | Sensor frame: the list renders exactly as it always has, and the capture stage maps an upright list to the sensor buffer (`orient_spots_to_sensor`, radius rescaled so the disc keeps its pixel size).                                                                                                                                                                                     | Upright                                              | Upright                        |
| Windows (`RetouchState`)   | Legacy: not editable until the RAW's orientation is known, then `XmpRetouch.ToUpright` converts points and radius and the next save stamps it. Unknown entries and attributes are untouched.                                                                                                                                                                                               | Upright                                              | Upright                        |
| Apple, Web                 | Kept as read: flagged legacy (`retouchListIsLegacy` / `retouchFrameLegacy`) and written back unstamped by unrelated saves, because another host may have written it. The first spot edit adopts the list as upright and stamps it. The stamp is a known key, so it is never doubled through passthrough.                                                                                   | Upright                                              | Upright                        |
| Android                    | Kept as read and written back unstamped by unrelated saves; listed and edited upright, converted with the RAW's EXIF orientation (the inverse of `orient_spots_to_sensor`), and the first spot edit rewrites the list upright and stamps it, refusing when the list holds spots it cannot rewrite. An unrelated save stamps an unstamped Lightroom list, since the save adds Maple markup. | Upright                                              | Upright                        |

An unstamped list cannot be attributed to the host that wrote it, so the table is a deliberate convention: a Windows-authored legacy list edited on Apple or Web is adopted as upright without conversion, an Apple- or Web-authored unstamped list opened on Windows is converted as if it were decode-framed, and until Apple or Web re-saves an old file the API, CLI and Linux renders read it as the sensor frame. Linux never edits spots, so its writer re-emits the frame it read: a Lightroom list gains the stamp on the first unrelated save, and a legacy Maple list stays unstamped. The API's partial writers (Batch Metadata and the copy-paste transfer patch) follow the same rule: when one introduces `papp:` markup into a sidecar whose unstamped list was read as upright, it stamps that list. Every reader also ignores an embedded `papp:Workflow` record when deciding whether a document is Maple-authored, so embedding a workflow does not make a Lightroom list legacy. A list with no spots carries no stamp. An unknown stamp value is a hard parse error in `raw-core`; the Swift, TypeScript and C# readers ignore the value. The conversion vectors are pinned in raw-core (`upright_locations_map_back_to_the_known_sensor_point_for_every_orientation`) and in `XmpRetouchTests.ConversionFollowsTheExifOrientation`.

**Number formatting.** Six decimals, like `crs:Crop*` and like Adobe's own retouch output — not the two-decimal precision the local-adjustment sliders use, which would quantize a spot centre to 1 % of the frame, coarser than the dust spots this tool exists for.

**Fixed attributes.** `crs:SourceState="sourceSetExplicitly"`, `crs:Method="circle"`, `crs:MaskValue="1"`, `crs:Flow="1"`, `crs:CenterWeight="0"` and `crs:Seed="0"` are written as constants: Maple always stores the source the user placed (never a re-derived one) and only models the circular brush, so emitting Adobe's own values keeps the document readable in Lightroom without claiming behaviour Maple does not have. On read they are accepted and ignored.

**Source as an offset.** Adobe also writes the source as a delta — `crs:OffsetX`/`crs:OffsetY` from the destination. Every reader accepts either spelling and resolves both to the same stored point; `crs:SourceX`/`crs:SourceY` win when both are present.

**Legacy form.** Older Lightroom versions wrote `crs:RetouchInfo`: an `rdf:Seq` of `centerX = …, centerY = …, radius = …, sourceState = …, sourceX = …, sourceY = …, spotType = …` strings. That form is READ so an old sidecar's spots survive an import, and never written. A list that decodes to no spot (every entry missing a coordinate, radius or modelled spot type) is not Maple's to replace: the Apple, Linux and Web writers keep the container as an unknown node and stamp nothing (the Web writer re-declares the namespaces on the element and keeps its content unchanged). A list with at least one decodable entry converts to the struct container and its undecodable entries are dropped. A document carrying both resolves to the struct container — the same precedence rule local adjustments apply to their own legacy attribute.

**Tolerant reader.** A correction whose `crs:SpotType` this build does not model, or whose mask leaf is not `Mask/CircularGradient` (a Lightroom brush stroke is `Mask/Paint`), is dropped: that loses one spot rather than failing the document. In `raw-core` a _recognized_ leaf carrying a malformed number is a hard parse error, matching the strictness rule the rest of the schema follows; the TypeScript and Swift readers drop that spot instead, matching their own posture everywhere else.

**Render meaning.** The list is a decode-product edit: `stages::retouch` applies it in the fixed as-shot Rec.2020 basis ahead of white balance and DCP colorimetry (the capture stage, see [pipeline](pipeline.md)), before the chroma pre-filter, spots in list order, so a later spot may source from an earlier spot's result. Changing the list invalidates the decoded-image caches exactly as `papp:DeepDenoise` does (see `docs/caching.md`), and no per-tick chain re-runs it.

Windows models the container as immutable repair state while retaining the complete XML subtree (#3888). Editing a known circular spot updates its owned attributes and retains unknown spots, attributes and children; unrelated edits re-emit the retained subtree. Legacy entries are imported when no structured container exists, with their source XML retained for unmodeled data. The Heal/Clone canvas maps the stored upright fractions through the manual perspective homography only (the retouch stage runs ahead of the geometry warp); its parent visual supplies crop, straighten and zoom. Numeric point controls show the stored coordinates directly, and a legacy decode-frame list is converted to the upright frame (see "Frame stamp") before the canvas or controls can edit it. `XmpRetouchTests.cs` and `RetouchAuthoringTests.cs` cover preservation, source-offset precedence, edit snapshots and the native decode boundary. `RetouchExportNativeTests.cs` compares shared canonical repairs, Windows-authored repairs and reopened repairs through the native TIFF export path.

Implementation: `raw-core/src/xmp/retouch/` — `mod.rs` (`RetouchWalker`), `parse.rs`, `serialize.rs` (`serialize_retouch_areas`); `xmp-retouch.ts` (Web), `XMPSerialization+Retouch.swift` (Apple).

## Crop fields

The crop rect is normalized `[0, 1]` edges, origin top-left, with `crs:CropAngle` in degrees (positive = clockwise). The group is emitted only when non-identity, at six decimals:

```
crs:HasCrop="True" crs:CropTop="0.100000" crs:CropLeft="0.050000"
crs:CropBottom="0.900000" crs:CropRight="0.950000" crs:CropConstrainToWarp="0"
crs:CropAngle="2.500000"
```

Two rules govern reading. The four edges are **gated by `crs:HasCrop`** — when the marker is `False` or absent, any `crs:Crop*` edge values are ignored and the identity default stands; each reader does a two-pass walk over the element so attribute order is irrelevant. `crs:CropAngle` is **independent** of that gate, because a pure straighten with no rect trim is valid and emits the angle alone. `crs:HasCrop` and `crs:CropConstrainToWarp` are accepted and consumed but carry no model state.

## Culling fields

| Attribute         | Values                                               | Written when                                     |
| ----------------- | ---------------------------------------------------- | ------------------------------------------------ |
| `xmp:Rating`      | `1`–`5`                                              | rating > 0, or the authored value when unchanged |
| `papp:Flag`       | `pick`, `reject`                                     | flagged                                          |
| `papp:ColorLabel` | `red`, `orange`, `yellow`, `green`, `blue`, `purple` | set                                              |
| `papp:Hidden`     | `true`, `false`                                      | explicitly touched (tri-state; absent ≠ false)   |
| `dc:subject`      | nested `rdf:Bag` of `rdf:li` keywords                | any keyword present                              |

The colour-label vocabulary is matched case-sensitively against that exact six-word list; an out-of-vocabulary value leaves the label unset rather than storing a string no other platform would accept. The Apple, web, Windows and API readers also map Adobe's `xmp:Label` colour words (`Red`…`Purple`, case-sensitive) onto colour labels, with `papp:ColorLabel` winning when both are present.

**`xmp:Rating` and `xmp:Label` belong to the author, not to Maple (#4403).** The Apple, web, Windows and Linux writers, and the API metadata route (#4470), keep both exactly as the source wrote them unless the user changes the matching field in Maple:

- `xmp:Label` is never a flag; only `papp:Flag` carries pick/reject. It survives a save byte-for-byte unless the user changes the colour label _and_ the authored word is one of the six colour words the new label would contradict — then it is dropped and `papp:ColorLabel` carries the new label. A non-colour word (a Lightroom custom label set such as `To Do`, or the `Rejected` reject spelling pre-#2221 Apple builds wrote) is never touched; the matching pre-#2221 Apple pick spelling, `Red`, now reads as a red colour label. Writers never author `xmp:Label` themselves. (Linux has no colour-label control, so there it always passes through.)
- An unchanged `xmp:Rating` keeps its authored bytes, so a Lightroom reject (`-1`) or a `3.0` survives an unrelated edit. Readers treat `-1` as unrated and `3.0` as 3; a reject is not mapped to `papp:Flag`. Only a user rating edit rewrites the attribute, canonically (`1`–`5`, omitted at zero).

Keywords are deduplicated at parse time (first occurrence wins, source order preserved) and blank entries dropped, on every platform, because the UIs iterate the list by value identity.

`papp:IsScreenshot` is written and read only by the API's metadata route; the other implementations carry it through passthrough.

## Metadata block

The IPTC/EXIF batch-metadata fields ride the same document. Simple attributes: `exif:GPSLatitude`, `exif:GPSLongitude`, `exif:GPSAltitude`, `exif:GPSAltitudeRef`, `exif:DateTimeOriginal`, `papp:TimeZone`, `Iptc4xmpCore:Location`, `Iptc4xmpCore:CountryCode`, `photoshop:City`, `photoshop:State`, `photoshop:Country`, `photoshop:Headline`, `photoshop:Instructions`, `photoshop:AuthorsPosition`, `photoshop:Credit`, `photoshop:Source`, `xmpRights:Marked`. Nested lang-alt/seq elements: `dc:title`, `dc:creator`, `dc:description`, `dc:rights`, `xmpRights:UsageTerms`. GPS uses the standard XMP rational encoding (`deg,min.mmmmH`); altitude is `thousandths/1000` with a `0`/`1` sign reference.

An ordinary Web adjustment save preserves the source metadata XML, including language alternatives and multiple creators, through passthrough. Only an explicit metadata replacement removes the modeled metadata attributes and direct children from the source RDF descriptions before emitting the replacement; namespace aliases are resolved by URI, and same-named foreign fields survive. An explicitly empty replacement clears the modeled fields. An authoritative missing-sidecar response clears cached source XML so a later edit cannot restore remotely deleted metadata.

Child elements sit in fixed slots so the order is stable: title/creator/description, then `dc:subject`, then rights/usage terms, then the point tone curves, then preserved unknown nodes last.

## Passthrough

**A Maple writer must not destroy anything it does not understand.** A Lightroom sidecar carries mask groups, history, snapshots and `xmpMM:` document IDs; all of it has to survive a Maple save. (`crs:ToneCurvePV2012*` used to be a passthrough example too — since `#2232` it round-trips structurally instead, onto `display_tone_curve_*`, the same way the `papp:` point curves already did per `#365`.)

Three buckets, each with its own rule:

1. **Unknown attributes on `rdf:Description`** are captured as decoded `(name, value)` pairs and re-emitted through the canonical attribute sort, where the unknown-namespace rank (500) places them after every known attribute. Values are re-escaped on write. Source order is not preserved — it is unrecoverable from an unordered attribute dictionary and moot anyway, since every attribute is re-sorted.
2. **Unknown child elements of `rdf:Description`** are preserved as **verbatim source text** in **original document order**. Order is load-bearing: mask groups, history entries and snapshots are ordered stacks. Only the first line of each node is re-indented onto the canonical ladder; the interior keeps the whitespace its author wrote, which is what makes the region byte-identical across a read-modify-write. The Apple reader uses a source-slicing scanner (`XMPPassthroughScanner.swift`) rather than re-serializing parse events, precisely so a foreign subtree's attribute order is not reshuffled.
3. **Siblings of `rdf:Description` inside `rdf:RDF`, and siblings of `rdf:RDF` inside `x:xmpmeta`**, preserved verbatim and re-indented at their own levels.

Namespace declarations needed by preserved content ride along: a `<xmpMM:History>` subtree re-emitted without its `xmlns:xmpMM` would produce a document a namespace-aware reader rejects. Declarations for prefixes the canonical envelope emits itself are dropped instead, so the output can never carry a duplicate `xmlns:` on one start tag; a default (`xmlns=`) declaration is likewise dropped, since it would change how every unprefixed name in the document resolves.

**Lightroom's profile look (`crs:Look`, #4685) is bucket-2 content on every host.** Its nested `crs:Parameters` block carries the profile's own `crs:ToneCurvePV2012*` curves, `crs:ConvertToGrayscale`, `crs:ProcessVersion` and `crs:LookTable` — the profile's recipe, not the photographer's edit. The raw-core and Swift event readers skip the whole subtree the way they skip `papp:Workflow` (nothing inside it reaches the model), and the Web and Windows DOM readers never descend into it. The fixtures under `test-fixtures/look-profiles/` pin both halves on Rust, Swift and TypeScript: an Adobe Color or Adobe Monochrome look parses to the default model, and the look survives a save.

The "known" set each implementation subtracts is hand-maintained (`XMPKnownFields` in `XMPPassthrough.swift`, `KNOWN_ATTRIBUTES` in `xmp-passthrough.ts`, `ConsumedAttributes` in `XmpParser.cs`) and must include read-only legacy aliases — a name missing from it would be emitted twice, once from the model and once from the passthrough pipe. Apple's suite asserts the serializer's own output is a subset of its known set for exactly this reason. The Apple, Web and Windows document assembly (`XMPCanonical.document`, `canonicalDocument`, `XmpWriter.SortedAttributeParts`) also keeps only the first part for each attribute name, and every writer lists the model's attributes before passthrough, so a gap in the known set can no longer write a name twice: the current edit wins (#5475).

A document that will not parse yields an empty passthrough bucket: malformed bytes are not trustworthy to carry forward, and the caller is about to replace the file either way. One exception: a sidecar whose only defect is a start tag naming the same attribute twice — what Apple builds before #4686 wrote on the second save of a film-look edit (`papp:FilmLook`, unclaimed by `XMPKnownFields`) — is read with the repeats removed, keeping the first copy (the model's, in every writer's output). The Apple parser (`XMPDuplicateAttributes.swift`), the Web reads (`readSidecar` in `xmp-dom-utils.ts`: the parser, the folder load, the Hosted RAW develop, which hands the repaired text to WASM, and the batch preview) and the API thumbnail/preview develop (`xmp-duplicate-attributes.ts`, which the API imports) apply it only after the strict parse fails, and only if the repaired text then parses; any other malformation keeps its error. The file on disk is not rewritten by reading it; the next save writes a clean sidecar. The Windows reader, raw-core's `xmp::parse` and the API's batch settings transfer (`transfer-document.ts`, a write path) still reject such a file.

## Lens framing (`papp:LensFrameVersion`, #6836)

A distortion correction can reach past the recorded picture. Maple used to repeat the last recorded pixels there, which smeared the edges; it now zooms the picture in just enough to hide them (see [lens profiles](lens-profiles.md) § "Framing"). Crops, masks, repair spots and removals are placed as fractions of the corrected picture, so the zoom would move them. The stamp says which framing they were placed on: `1` for the unzoomed one, `2` for the current one.

| Sidecar                                                                      | Framing  | Written back                  |
| ---------------------------------------------------------------------------- | -------- | ----------------------------- |
| `papp:LensFrameVersion="1"`                                                  | Unzoomed | `1`                           |
| `papp:LensFrameVersion="2"`                                                  | Zoomed   | `2` while something is placed |
| Unstamped, with a `papp:` namespace and a crop, mask, repair spot or removal | Unzoomed | `1`                           |
| Any other unstamped sidecar (nothing placed, or Lightroom's)                 | Zoomed   | `2` once something is placed  |

An older sidecar keeps the unzoomed framing for as long as it is stamped `1`, so lifting its crop inside the crop tool never changes the picture. Resetting all adjustments leaves it when no crop is kept. A writer that adds `papp:` markup to an unstamped Lightroom sidecar with placed edits must stamp it `2`, or the next reader takes it for an older Maple one.

Implementations: `LensFrame` in raw-core (also `maple-sidecar`, so Windows and Linux), `XMPSerialization+LensFrame.swift` (Apple), `xmp-lens-frame.ts` (Web) and `XmpLensFrame.kt` (Android).

## Schema versioning

Several independent version numbers appear in or around a sidecar, and they mean different things:

- **`crs:Version` / `crs:ProcessVersion` (`"11.0"`)** — Adobe process-version signalling, written unconditionally, retained from an import.
- **`papp:WbScaleVersion` (`1`–`5`)** — a _semantics_ version; see above. An unknown value is a hard parse error in `raw-core`.
- **`papp:RetouchFrameVersion` (`2`)** — the second _semantics_ version: the frame the repair-spot list is expressed in; see "Repair spots". Absent means the legacy sensor frame. An unknown value is a hard parse error in `raw-core`.
- **`papp:LensFrameVersion` (`1`–`2`)** — the third _semantics_ version: the framing of a lens-corrected picture; see "Lens framing". An unknown value is a hard parse error in `raw-core`.
- **`"schema": 2`** inside the `papp:InpaintRemovals` JSON payload — versioning local to that payload. Any other value makes `raw-core` refuse that removal (it is not applied; the sidecar still parses); an absent key reads as `2`.
- **`papp:SchemaVersion` (`2`)** inside the `papp:Workflow` record — the version of the authoring record itself; see "Edit history, lineage and conflicts". A newer version is a hard error for an older reader and is never erased.

New fields are added by extending `ADJUSTMENT_SCHEMA`, regenerating with `tools/codegen.sh`, and mirroring the key in all writers; because absent attributes read back as the canonical default and defaults are omitted on write, a new field costs nothing in existing sidecars. Removing a field is the harder direction — the reader arm has to stay (as `papp:Look`'s does) or old sidecars stop round-tripping.

Presets are **not** stored in XMP. A preset is a named, schema-versioned _sparse_ adjustment model living in its own `presets` table (`src/api/src/routes/presets.ts`, `src/api/src/presets/preset-validation.ts`); applying one writes the resolved field values into the sidecar like any other slider move. Preset validation follows the same philosophy as passthrough: unknown fields from a newer schema version are accepted and preserved verbatim rather than rejected. Film looks store the versioned simulation ID or the original LUT ID in `papp:FilmLook`. Only legacy IDs require a shipped `.mlut` payload. Omitting `papp:FilmGrain` restores the simulation default of 1.46. An explicit zero suppresses stock texture.

### Workflow storage and XMP bindings (#4035, #4036; workflow UI under #2437)

Selected-variant stores also provide confirmed semantic commit, immutable
snapshot and restore operations (#4045). Each requires the exact complete XMP
last observed by the caller, with explicit `null` for an absent primary. A stale
snapshot or restore fails before publication; ordinary saves and gesture commits
reconcile instead ("Edit history, lineage and conflicts"), except against a
deleted file. A successful response is the complete XML
actually written; reopening reconstructs its snapshots and bounded history.
Commit merges new adjustment XML with the currently stored authoring record.
Apple coordinates cooperating store instances with `NSFileCoordinator`, Hosted
Web uses Web Locks, and Self Hosted serializes writers by resolved sidecar path
and reconciles a stale commit inside that barrier (`POST /api/xmp/variant/commit`).
These coordination contracts do not promise compare-and-swap against unrelated
applications that write outside them. Editor transaction hooks and one-step
Undo remain under #2437.

Self Hosted file operations pair canonical UUID sibling sidecars with the original
for browse, relocate, trash, verified restore, duplicate quarantine, and purge
(#4044). Renaming changes only the primary stem; the variant UUID and XML bytes
stay intact. Video branches retain the full video filename (including a changed
extension). Orphan branches occupy a restore destination, preventing accidental
association with a different original. Foreign version suffixes and backups are
excluded. UUID branch pairing preserves the exact original stem case (#4050), so
a differently cased original cannot claim another asset's branch on a
case-sensitive filesystem. Apple asset-level variant relocation still follows
under #2437.

`raw-core::workflow` declares the versioned variant identity/name, named checkpoint,
and committed semantic history wire records. `tools/codegen.sh` generates the
Apple, Web and API records and bounds from that declaration. Each checkpoint
carries the complete adjustment XMP string, preserving foreign children and
partial white-balance intent instead of copying a second adjustment schema.

Rust validates the complete checkpoint XML and rejects recursive `papp:Workflow`
elements. The generated host parsers guard wire fields, versions, identities,
semantic actions and bounds; they do not replace the Rust checkpoint validator.
History retains at most 32 independent complete checkpoints, retiring oldest
entries earlier when needed to fit the byte bound. Named snapshots are never
silently removed; an oversized new checkpoint/snapshot fails without changing
the existing record. Renderer and cache events are not semantic actions.

The shared `from_xmp` / `embed_in_xmp` converter stores the record as a
`papp:Workflow` resource with named scalar fields and RDF sequences for snapshots
and history. Complete checkpoint XMP is escaped text, so the normal development
reader never mistakes checkpoint adjustments for the current photo. Replacement
preserves surrounding bytes; unsupported versions, unknown owned content,
duplicate records and recursive checkpoints fail before publication. The final
sidecar also has the 256 KiB bound, including XML escaping and the outer document.

Current adjustment readers treat the `papp:Workflow` subtree as opaque (#4043),
including its scoped namespace declaration. Adding authoring metadata to a foreign
unstamped ACR/Lightroom sidecar cannot mark its current WB as legacy Maple scale.
Existing Maple-authorship markers and explicit scale stamps outside that subtree
keep their previous behavior. Checkpoint/history attributes never affect current
development parameters.

Apple's actor and Web's per-asset write chain publish through their existing
atomic sidecar contracts. The API exposes authorized `PATCH /api/xmp/workflow`
and protects workflow records through ordinary primary-sidecar writes. Apple C,
browser WASM, and Bun/N-API call the same Rust converter; host wire parsers remain
additional boundary checks. These operations run at confirmed save, never during
slider rendering. Existing primary sidecar paths stay in use.

`raw-core::workflow::variant_filename` (#4039) maps an already resolved primary
basename to a sibling keyed by its canonical lowercase UUID. `primary` returns
the existing basename byte-for-byte; additional variants use
`<primary stem>.v<UUID>.xmp`. Thus `IMG_1234.xmp` and `IMG_1234.MOV.xmp` keep
independent siblings. Display names never enter filenames. Traversal, invalid
identities, nonportable characters and names exceeding 255 UTF-8 bytes fail;
no truncation or fallback to primary is allowed. Apple `SidecarPath.variantURL`
and the browser/Bun bindings call the same Rust operation.

`SidecarWorkflow::checkpoint_xmp` captures the full current document by removing
only the successfully validated owned Workflow resource. All other bytes remain
unchanged, including foreign metadata, masks and white-balance intent. A document
without that resource is returned byte-for-byte. Future, malformed or rebound
owned resources fail instead of being erased. The Apple, browser WASM and
Bun/N-API bindings share this operation. Native capabilities load separately,
so adding these functions does not invalidate earlier workflow operations in
an older native library.

Sibling storage (#4040) is reconstructed from committed XMP by Apple's
`WorkflowVariantStore`, Web's `WorkflowVariantStoreService`, and the authorized
server endpoints below. Creating a sibling requires a committed source sidecar;
cloning an edited sibling carries its complete current document. Saving one
identity preserves its authoring record through ordinary adjustment writes and
leaves other branches and the original untouched. Discovery reports missing
primary state explicitly. A missing named sibling, mismatched identity, future
schema, or lost write access fails without silently falling back to primary.

- `GET /api/xmp/variants?path=…` discovers the primary and UUID siblings.
- `GET /api/xmp/variant?path=…&variantId=…` reads one exact identity.
- `POST /api/xmp/variants?path=…&sourceVariantId=…` creates from the committed
  source using a generated workflow wire record; source defaults to `primary`.
- `PUT /api/xmp/variant?path=…&variantId=…` saves the selected complete XML.

Apple and server creation publish with create-only filesystem links (on SMB or
exFAT the server instead checks the name is free and renames, inside the
variant's save barrier), so an existing UUID cannot be overwritten by a
concurrent creator. Web coordinates
cooperating tabs with a UUID Web Lock and publishes using the existing writable
File System Access stream-close contract. This is not an OS-wide create-only
operation against other applications. Portable Web writes require a native
writable folder handle; copied-file fallback is read-only. These operations run
outside rendering, using the shared Rust filename and XML validators.

The shared semantic operations (#4042) accept generated `WorkflowHistoryEntry`
and `WorkflowSnapshot` records. Commit and snapshot creation require their
checkpoint to equal the current complete XMP after validated Workflow removal,
allowing only the exact self-closing Description expansion produced by the shared
embedding implementation (#4052); stale or forged input fails. Adjustment fields,
foreign bytes and surrounding whitespace are never normalized. Restore requires an exact checkpoint already stored
in the selected variant's snapshots or retained history and a corresponding
`snapshot-restore` or `history-restore` action. It keeps the current variant
identity and named snapshots while appending one committed restore entry.
Compaction checks both JSON and the final escaped sidecar bound, retiring only
oldest independent history entries. A newest state that cannot fit fails without
publication. Snapshot creation never silently removes other snapshots or history.
In a full Description envelope, insertion changes only the owned Workflow region,
so foreign bytes and existing surrounding whitespace survive restore exactly;
a self-closing Description expands to contain the Workflow resource. The stored
complete checkpoint itself is never rewritten.

The C-FFI, WASM and Bun/N-API implementations call these same pure Rust operations
at the save boundary. Native symbols load separately, preserving all existing
operations when an older installed binary lacks these new capabilities.
Native filesystem and PhotoKit editor transactions now persist one semantic checkpoint per
changed gesture, with explicit Undo/Redo entries (#4046). Preview ticks and no-op
transactions do not enter history. Complete captured checkpoints survive a failed
publication for retry; the shared core compacts the oldest retained entries and
keeps named snapshots. Ordinary and semantic local writes coordinate on the same
sidecar across store instances. PhotoKit uses the same writer at the canonical
App Support sidecar path used by backup companion upload (#4047); asset bytes and
raw-adjacent sidecars are not written.
Hosted Web filesystem editor gestures capture source folder, model and culling at
commit, with explicit Undo/Redo history (#4049). Ordinary primary saves and semantic
history publication share the selected-variant Web Lock and read current source XML
inside it. Failed captured actions remain queued for flush or subsequent preview
save; changing folders cannot redirect a previous gesture's sidecar. Named records
in a primary sidecar and unsupported Workflow records fail without publication.
Server primary ordinary and selected semantic saves share one canonical-path
sequencing barrier (#4051); a stale commit reconciles on the server inside it
(#4983). Ordinary saves retain the latest persisted Workflow
record even if incoming XML carries an older copy. Successful selected-primary
write, commit, snapshot and restore operations publish the library sidecar state
and change feed; named-variant operations leave the primary index unchanged.
Self Hosted Web editor gestures capture their actual source path and authored
model/culling intent (#4053). Confirmed API commits share the ordinary save chain,
and caches ingest the published XML. Native API editors use the same confirmed
primary endpoint for filesystem and catalog references (#4056), retaining failed
captures and recognizing an accepted action after a lost acknowledgement.
Native filesystem, PhotoKit and API primary hydration reject unsupported Workflow
records or mismatched named identities before caching current adjustments (#4057).
Local ordinary saves and explicit primary workflow publication validate identity
again at the coordinated write boundary; a failed save keeps its pending intent
for retry after the sidecar is repaired. Legacy sidecars without Workflow markup
retain their existing read/write behavior. SMB native editor history still needs
connected-share qualification under #2437.

Web primary-branch snapshots/history controls use the same real filesystem/API
stores (#4060). Named snapshots, saved history, restore confirmation and retry
work in writable Hosted folders and Self Hosted libraries. A confirmed restore
enters the existing 32-action Undo ring with two complete checkpoint documents,
including foreign XML and culling/metadata. Undo/Redo publish those documents
through current-source CAS before moving the ring; a failed publication retains
the action and its retry identity. Checkpoints omit Workflow markup, so Undo never
recursively captures history. The adjustment-diff wire version remains unchanged;
complete XML is a local ring payload backed by the shared versioned Workflow schema.
Reopening the editor reloads portable history and snapshots and rebuilds its Undo
ring from the retained history ("Edit history, lineage and conflicts";
`cursor_xmp`, up to the 32-entry cap). On Apple each step is a pair of the
retained complete checkpoints and replays through the same confirmed publication
as a restore, so Undo after a restart reaches the previous retained state and an
outside edit made while the editor was closed is one more undo step. An Apple
editor that appears before its sidecar has loaded (a slow Cloud or File Provider
read) rebuilds the ring when the sidecar lands, unless an edit is recorded before
the history has been read (#5905). Opening an editor records nothing. Copied
single-file imports need their writable source to use these controls. A first
snapshot uses a null-XMP
precondition plus its captured initial checkpoint; the initial primary and snapshot
publish together, without a separate baseline write or invented history entry.
Concurrent first writers have one winner and stale commands cannot replace it.
Apple ordinary saves and gesture commits no longer refuse a sidecar that changed
since the editor last read or published it (#4983): the filesystem and Photos
writer, inside its `NSFileCoordinator` section, runs `reconcile_xmp` with the last
observed document as `base`, publishes the merge with an `external` entry for the
outside state and the gesture's own entry (`writer` `apple`, `parentId` the head of
`base`'s record), and the Cloud store does the same client-side before a conditional
`POST /api/xmp` (`If-Match` the strong ETag, bounded retry on 412) or lets the commit
endpoint reconcile a stale `expectedXmp`, acknowledging the action by `id` and
adopting the XML the server returns. The live editor adopts the merged document the
way a confirmed restore does (no save scheduled, Undo/Redo rebuilt from the new
history), and until it does the store keeps merging later saves against the document
the editor's model still represents, so a stale model never reverts the merge. A
file that disappeared, or a merge that fails, still refuses and keeps the pending
edit queued (`externalConflict`). The SMB writer (#5828) runs the same
reconciliation inside the transform of its exclusive-handle publication, with the
document the editor's model represents as `base`; a sidecar that disappeared from
the share still refuses. Explicit snapshot, restore and Undo/Redo publications
keep their whole-text compare-and-swap. Apple primary snapshot/history controls (#4062)
read and publish through the actual
filesystem, PhotoKit App Support and authenticated API writers. The More menu
opens named snapshots, portable history, explicit restore confirmation, and Refresh.
Complete-XMP restores join each writer's ordinary-save queue, validate the primary
identity and current bytes, and change the model and bounded Undo ring only after
confirmed publication. Undo/Redo retain the action and immutable retry ID through
failed or lost acknowledgements; session navigation invalidates late UI publication.
Restored culling, metadata and foreign XML become the next ordinary write's base.
The shared converter's required expansion of a self-closing Description is ignored
when detecting an unchanged restore on Apple and Web; it does not create a false
history entry or Undo action. Checkpoint payloads retain their original XML.

Cache-aware named variant switching, deletion/recovery and connected SMB
qualification remain acceptance requirements under #2437.
`tools/qualification/workflow-roundtrip.sh` runs the committed XMP corpus through
Rust → generated Swift → generated Web/API TypeScript → Rust and checks identical
final serialization. It writes only its own temporary files.

### Edit history, lineage and conflicts (#4983)

`papp:Workflow` carries the persisted edit history, so a conflict between two writers becomes a history entry instead of a lost write. Schema version **2** adds lineage to each history entry:

| Field      | Meaning                                                                                                                                                                |
| ---------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `parentId` | `id` of the entry whose state the writer based the change on (its compare-and-swap base). Empty when none was recorded.                                                |
| `writer`   | Label of the originating writer (`apple`, `web`, …), at most 64 bytes. Empty when unrecorded, which is always the case for `external` entries and migrated v1 entries. |

Both are optional when a host builds a record or entry (absent reads as empty), are stored exactly as given, and are always written. A host that names no `parentId` records no lineage; the writers in the Apple, Web and API stores always name the head they were based on. The action vocabulary gains `external`: a state produced by something that keeps no history (Lightroom, an older build, a crash after an ordinary save), captured at the moment a conflicting write is reconciled so that it is never overwritten unrecorded. `createdAtMs` is when the entry was recorded.

The head is the last history entry. A **fork** is an entry whose `parentId` is not the id of the entry just before it: both edits sit in the history as consecutive entries, and the divergence is visible from the structure alone.

**Bounds.** Unchanged: 32 entries (the editor's undo window) and the 256 KiB sidecar bound, so large masks can retire entries sooner. Compaction retires the oldest entries first and never the head or a named snapshot. A retired entry can leave a dangling `parentId`, which is valid; a parent still present must come earlier than its child.

**Conflict rule (`reconcile_xmp`).** A writer names the document it was based on (`base`: the last revision it read or published, or empty when it saw no sidecar). If the file still equals `base`, nothing changed concurrently and the writer's document is published as is. Otherwise `raw_core::workflow::SidecarWorkflow::reconcile_xmp(base, current, incoming, now_ms)` runs, one pure operation shared by every host:

1. **Capture.** When `current` is not already the history head's checkpoint, an `external` entry records it. Its id derives from its parent and content, so independent reconcilers record one entry.
2. **Three-way merge** of the primary `rdf:Description`, per property: each attribute and each top-level child element is one property. A property only one side changed takes that side's value; a property both changed takes the incoming writer's value, because the later write is applied on top. The displaced value stays recoverable from the history entry that holds `current`.
3. The writer then commits its own entry with `parentId` set to the head it was based on.

The merge edits only the byte spans of properties that change in `current`; unknown attributes, unknown child elements and every byte outside the Description stay exactly as `current` holds them. Attribute order and layout follow the incoming writer for properties it adds. A merge that is not well-formed, or that strands a prefix from its namespace declaration, fails before publication and the writer keeps its pending edit. An `external` entry can also record another Maple writer's unfinished ordinary save; it costs one retained entry, never data.

**Undo and redo across restarts.** The editor's stacks are a deterministic fold over the retained history (`SidecarWorkflow::cursor`, exposed as `cursor_xmp`): an `undo` or `redo` entry moves the head between the stacks, any other entry pushes the previous head and clears redo. A sidecar that no longer equals the head (an outside edit, a crash) makes the head one more undo step and empties redo. Every host rebuilds the same ring from the returned entry ids, up to the cap.

**Web.** Hosted ordinary saves and gesture commits run under the per-sidecar Web Lock. A save whose sidecar differs from the document the editor last read or published reconciles instead of reporting that the sidecar changed outside Maple: the merged document is published atomically, becomes the editor's new base, and replaces the live model and culling without scheduling another save, so a stale in-memory model cannot overwrite it on the next one. An edit made while that save was in flight stays on top of the adopted document. Captured actions are appended on top of the merged document; the first names the head of the base's record as `parentId`, each next one the entry before it, and all carry `writer` `web`. A failed merge keeps the captured actions queued. Refusal remains only where there is nothing to merge onto, a sidecar removed outside Maple, and for the explicit snapshot, restore and Undo/Redo publications, which keep their strict compare-and-swap. Self Hosted gesture commits name the head of the record they read as `parentId` and take the document the API publishes as authoritative; one the API merged is adopted into the live model the same way. When the editor opens a photo, or selects one of its variants, it reads that sidecar's `cursor_xmp` and rebuilds the ring with the same two-complete-checkpoint entries a confirmed restore records, so Undo and Redo reach every retained state up to the cap. A reload or deep link opens the editor before the library knows the photo's folder or path; the ring is rebuilt as soon as that sidecar resolves, unless an edit was already made (#5388). Preview ticks and no-op transactions never enter the history.

**Linux.** The native shell keeps no edit history of its own, but its `SidecarStore` follows the same conflict rule (#4317): a local save whose sidecar differs from the revision the edit was based on runs `reconcile_xmp` and publishes the merge atomically with its `external` entry instead of refusing; the merged document is re-saved through the Linux writer so the adopted document re-serializes to the published bytes. The editor adopts it when no newer edit is waiting, without scheduling another save, and moves its undo and redo states onto it with the outside change applied (`Merged::rebase`), so a Redo saved after an Undo is Maple's own change, not an unchanged outside document. A save queued before adoption merges against what Linux last meant to publish, so only its own changes land on top of the outside one. A removed sidecar, more than one `rdf:Description`, or a merge the shared code rejects still refuses and keeps the edit. The cloud journal does the same client-side when a conditional `POST /api/xmp` returns 412: it reads the server's version, merges onto it based on the last synchronized version, publishes the result to its private local copy and retries `If-Match` the new strong ETag, at most three times; a server sidecar that was removed still refuses. Before publishing that local copy the journal durably records the server version it is relative to, so a sync resumed after a failed retry or a restart merges against that version and never mistakes the imported server values for local edits; that publication and every local save compare and rename under one process-wide sidecar publication lock. Linux commits no history entries of its own; any `papp:Workflow` record it finds is kept, and only `reconcile_xmp` adds to it.

**Versioning and migration.** A v1 record reads as v2 (`parentId` is the predecessor, `writer` is empty) and becomes v2 on its next commit. An older build reading v2 fails closed exactly as it does for any future schema, and never erases the record. Writers that do not understand `papp:Workflow` (Windows, Lightroom) keep it verbatim as an unknown child; Linux keeps it verbatim on ordinary saves and extends it only through `reconcile_xmp`. `raw-core::workflow` owns the fields and `tools/codegen.sh` regenerates the Swift and TypeScript records and validators; the C-FFI, WASM and N-API bindings expose `reconcile_xmp` and `cursor_xmp` beside the existing converters. `test-fixtures/workflow/contract.json` is the shared v2 corpus and `test-fixtures/workflow/v1-sidecar.xmp` a real v1 sidecar for the migration.

## Test contract

Six claims, tested per platform:

1. **The canonical envelope** — namespace URIs and order, no `x:xmptk`, attribute sort order, the six-space indent ladder.
2. **The number codec** — the table in "Number formatting", case by case.
3. **The cross-engine golden** — Swift and TypeScript each assert their own writer reproduces a byte-identical golden document, from an identical fixture model, duplicated verbatim in `XMPCanonicalFormatTests.swift` and `xmp-canonical.spec.ts`. A divergence on either side fails that side's suite; this is the zero-byte-diff check without a build that runs both languages in one process. Any change to the canonical format updates both copies **and this document** in the same commit.
4. **Write → parse → write is a fixed point** — a canonical sidecar re-saves to identical bytes.
5. **Field-level round trip** — every modeled field survives serialize → parse with its value intact.
6. **Passthrough preservation** — a real Lightroom sidecar (masks, history, snapshots, `xmpMM:` ids) survives a Maple edit with every unknown node byte-identical, and legacy-layout sidecars (old `papp:` URI, unsorted attributes, no `rdf:about`) still parse and upgrade on the next save. `crs:ToneCurvePV2012*` round-trips structurally (§ "Tone curves") rather than through this bucket, and renders.

What the byte-parity claim does **not** cover: whole-document equality for arbitrary round-tripped sidecars. Both writers preserve unknown content, but they capture it differently (a DOM re-serialization on the web, a source slice on Apple), so a document carrying foreign nested fields survives on both without the preserved bytes matching each other. It also excludes `papp:Hidden` (no web writer) and default-valued sliders (Apple emits its core block unconditionally, the web writer omits it).

Windows is held to a weaker but honest bar: `AdjustmentState` is a structural subset of the cross-platform model (no keywords, no metadata block), so its suite asserts a fixed point of _meaning_ — parse → serialize → re-parse yields an equal model — plus passthrough preservation, with attribute passthrough compared order-insensitively and node passthrough compared as an exact ordered sequence.

| Platform   | Test files                                                                                                                                                                                                                                                                                                                                                                                                                                                                  |
| ---------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Rust       | `src/raw-pipeline/raw-core/src/xmp/tests.rs`, `tests_detail.rs`, `tests_effects.rs`, `tests_lens.rs`, `tests_local_adjustments.rs`, `tests_metadata.rs`, `tests_modes.rs`, `tests_payloads.rs`, `tests_profile.rs`, `tests_tone_curves.rs`, `tests_wb_scale.rs`; schema drift in `types/adjustment/schema/tests.rs`                                                                                                                                                         |
| Swift      | `XMPCanonicalFormatTests.swift`, `XMPPassthroughTests.swift`, `XMPSerializationTests.swift`, `ToneCurveXMPTests.swift`, `LocalAdjustmentXMPTests.swift`, `XMPCullFlagTests.swift`, `XMPMetadataTests.swift`, `XMPSerializationBlackWhiteTests.swift`, `XMPSerializationAutoExposureTests.swift`, `XMPSerializationStageKnobTests.swift`, `ColorGradingXMPTests.swift`, `FilmLookXMPTests.swift`, plus the adapter contract suite seeded from `SidecarContractSupport.swift` |
| TypeScript | `xmp-canonical.spec.ts`, `xmp-fields.spec.ts`, `point-tone-curve.spec.ts`, `local-adjustments.spec.ts`, `parametric-tone-curve.spec.ts`, `enum-modes.spec.ts`, `wb-scale-version.spec.ts`, `wb-dng-temperature.spec.ts`, `wb-as-shot-gate.spec.ts`, `black-white.spec.ts`, `color-grading.spec.ts`, `film-look.spec.ts`, `lens-correction.spec.ts`, `s5-effects.spec.ts`, `keywords.spec.ts`, `xmp-metadata*.spec.ts`, `sidecar.store.spec.ts`                              |
| C#         | `XmpCanonicalEnvelopeTests.cs`, `XmpNumberFormatTests.cs`, `XmpRoundTripTests.cs`, `XmpLocalAdjustmentsTests.cs`, `XmpPassthroughTests.cs`, `XmpParserLegacyLayoutTests.cs`, `XmpWbScaleVersionTests.cs`, `SidecarStoreRoundTripTests.cs`, `SidecarCorpusRoundTripTests.cs`                                                                                                                                                                                                 |
| Desktop    | `src/raw-pipeline/maple-sidecar/tests/sidecars.rs`, `sidecar_corpus.rs` (every committed `.xmp` under `test-fixtures/local-adjustments/`, `look-profiles/`, `workflow/` and `xmp-namespaces/`, plus `test-fixtures/sidecars/` when present, survives an unrelated edit and re-saves as a fixed point), `sidecar_reconcile.rs` (outside changes merged through `reconcile_xmp` on real files), `reset.rs`                                                                    |
| API        | `src/api/src/xmp/metadata-parser.test.ts`, `metadata-serializer.test.ts`, `color-label.test.ts`                                                                                                                                                                                                                                                                                                                                                                             |

`SidecarCorpusRoundTripTests.cs` and the Linux `sidecar_corpus.rs` are the suites driven by a shared on-disk corpus — every `.xmp` under `test-fixtures/sidecars/` (golden Maple sidecars, Lightroom sidecars with masks and history, synthetic edge cases). That directory is gitignored, so the test skip-passes with a message when it is absent, mirroring the color harness's "no fixtures, skipping" convention.

```bash
# Rust
cd src/raw-pipeline && cargo test -p raw-core --lib

# Swift
cd src/apple/Packages/MapleCore && swift test

# Web (the XMP suite lives in the shared library project)
cd src/web && bun x ng test maple-editor

# Windows
dotnet test src/windows/Maple.WinUI.Tests/Maple.WinUI.Tests.csproj -c Release

# API
cd src/api && bun test

# Regenerate the Swift/TS mirrors after a schema change (CI job `codegen-drift`)
bash tools/codegen.sh
```

See [testing](testing.md) for the full gate list and [architecture](architecture.md) for where the sidecar sits in the system.
