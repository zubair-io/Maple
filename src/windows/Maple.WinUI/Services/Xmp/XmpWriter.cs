// XmpWriter — canonical sidecar serializer for the Windows shell.
//
// Emits the byte-canonical document shape pinned by
// `docs/xmp-canonical-format.md` and implemented by the TypeScript
// `XmpSerializerService` / `xmp-canonical.ts`: fixed envelope, LF line
// endings, two-space indentation ladder, the three core namespace
// declarations in fixed order, attributes sorted by namespace priority then
// name, explicit Profile intent, other develop fields omitted at default,
// and passthrough re-emitted verbatim.

using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using Maple.WinUI.Models;

namespace Maple.WinUI.Services.Xmp
{
    public static class XmpWriter
    {
        /// <summary>Indent of `rdf:Description`'s namespace declarations, attributes and children.</summary>
        private const string ChildIndent = "      ";

        public static string Serialize(XmpSidecarDocument doc)
        {
            var parts = new List<string>
            {
                $"crs:Version=\"{XmpSchema.EscapeAttr(doc.Version)}\"",
                $"crs:ProcessVersion=\"{XmpSchema.EscapeAttr(doc.ProcessVersion)}\"",
                "crs:HasSettings=\"True\"",
            };

            var emittedKeys = AppendNumericFields(parts, doc.Adjustments);
            if (emittedKeys.Contains("crs:Temperature") || emittedKeys.Contains("crs:Tint"))
            {
                var scale = doc.Adjustments.ImportedWhiteBalance?.Version ?? doc.WbScaleVersion;
                parts.Add($"papp:WbScaleVersion=\"{scale.ToString(CultureInfo.InvariantCulture)}\"");
            }

            AppendEnumFields(parts, doc.Adjustments);
            if (doc.Adjustments.Retouch is { IsLegacyFrame: false, Spots.Count: > 0 })
            {
                parts.Add($"{XmpRetouch.FrameVersionKey}=\"2\"");
            }
            XmpWhiteBalance.AppendAttributes(parts, doc.Adjustments);
            AppendCropFields(parts, doc.Adjustments);
            AppendCullingFields(parts, doc);

            foreach (var attr in doc.PassthroughAttributes)
            {
                parts.Add($"{attr.Name}=\"{XmpSchema.EscapeAttr(attr.Value)}\"");
            }

            var children = BuildChildren(doc);
            return AssembleDocument(doc, parts, children);
        }

        // ── Attribute groups ────────────────────────────────────────────────

        /// <summary>
        /// Numeric sliders, emitted only when non-default. The comparison is
        /// between serialized wire forms, not raw doubles, so near-default
        /// values that round to the default wire string are omitted too
        /// (mirrors the web writer, PR #2192).
        /// </summary>
        private static HashSet<string> AppendNumericFields(List<string> parts, AdjustmentState state)
        {
            var emitted = new HashSet<string>();
            var wbPairAuthored = XmpSchema.NumericFields
                .Where(field => field.Key is "crs:Temperature" or "crs:Tint")
                .Any(field => XmpSchema.FormatNumber(field.Get(state)) != XmpSchema.FormatNumber(field.Get(XmpSchema.Defaults)));
            foreach (var field in XmpSchema.NumericFields)
            {
                var wbAxis = field.Key is "crs:Temperature" or "crs:Tint";
                var imported = state.ImportedWhiteBalance;
                var value = wbAxis && imported != null
                    ? field.Key == "crs:Temperature" ? imported.Temperature : imported.Tint
                    : field.Get(state);
                if (value == null) continue;
                // Richness uses symmetric ties. Preserve the legacy codec for every other slider.
                var wire = XmpSchema.FormatNumber(field.Key == "papp:Richness"
                    ? Math.Round(value.Value, 2, MidpointRounding.AwayFromZero)
                    : value.Value);
                var defaultWire = XmpSchema.FormatNumber(field.Get(XmpSchema.Defaults));
                var authoredAxis = wbAxis && (imported != null || state.WhiteBalancePreset == "Auto" || wbPairAuthored);
                if (wire == defaultWire && !authoredAxis) continue;
                parts.Add($"{field.Key}=\"{wire}\"");
                emitted.Add(field.Key);
            }
            return emitted;
        }

        /// <summary>Enum fields — each emitted only when non-default, canonical wire spelling.</summary>
        private static void AppendEnumFields(List<string> parts, AdjustmentState state)
        {
            if (state.HighlightRecovery != HighlightRecoveryMode.ChromaticAdaptation)
            {
                parts.Add($"papp:HighlightRecoveryMode=\"{state.HighlightRecovery}\"");
            }
            if (state.AutoExposure != ToggleMode.On)
            {
                parts.Add("papp:AutoExposure=\"Off\"");
            }
            if (state.Look != LookMode.Default)
            {
                parts.Add($"papp:Look=\"{state.Look}\"");
            }
            // Persist the selected intent even when it is the default (#2441).
            parts.Add($"papp:Profile=\"{state.Profile}\"");
            if (state.Demosaic != nameof(DemosaicChoice.Auto))
                parts.Add($"papp:Demosaic=\"{XmpSchema.EscapeAttr(state.Demosaic)}\"");
            if (!string.IsNullOrEmpty(state.FilmLook))
                parts.Add($"papp:FilmLook=\"{XmpSchema.EscapeAttr(state.FilmLook)}\"");
            if (!string.IsNullOrEmpty(state.LensProfile))
            {
                // Free-form reference, escaped like every other string
                // attribute; omitted when empty (docs/xmp-canonical-format.md).
                parts.Add($"papp:LensProfile=\"{XmpSchema.EscapeAttr(state.LensProfile)}\"");
            }
            if (state.HotPixelSuppression != ToggleMode.Off)
            {
                parts.Add("papp:HotPixelSuppression=\"On\"");
            }
            if (state.LensProfileEnable == ToggleMode.Off)
            {
                // ACR's "0" spelling so Lightroom reads it back (#376).
                parts.Add("crs:LensProfileEnable=\"0\"");
            }
            if (state.AutoLateralCa == ToggleMode.On)
            {
                // ACR's "Remove Chromatic Aberration" checkbox, same "1"/"0"
                // spelling as LensProfileEnable above (#3411).
                parts.Add("crs:AutoLateralCA=\"1\"");
            }
            if (state.WbMethod != WbMethod.Cat16)
            {
                parts.Add($"papp:WbMethod=\"{state.WbMethod}\"");
            }
            if (state.ToneCurveMode != ToneCurveMode.PerChannel)
            {
                parts.Add($"papp:ToneCurveMode=\"{state.ToneCurveMode}\"");
            }
            if (state.BlackWhite == ToggleMode.On)
            {
                parts.Add("crs:ConvertToGrayscale=\"True\"");
            }
        }

        /// <summary>Crop wire form (docs/xmp-canonical-format.md § Crop fields):
        /// crs:HasCrop gates the six-decimal rect; the angle is emitted alone
        /// for a pure straighten and parsed unconditionally on read.</summary>
        private static void AppendCropFields(List<string> parts, AdjustmentState state)
        {
            var crop = state.Crop;
            var emitRect = !crop.RectIsIdentity && crop.RectIsValid;
            if (emitRect)
            {
                parts.Add("crs:HasCrop=\"True\"");
                parts.Add($"crs:CropTop=\"{FmtCrop(crop.Top)}\"");
                parts.Add($"crs:CropLeft=\"{FmtCrop(crop.Left)}\"");
                parts.Add($"crs:CropBottom=\"{FmtCrop(crop.Bottom)}\"");
                parts.Add($"crs:CropRight=\"{FmtCrop(crop.Right)}\"");
                parts.Add("crs:CropConstrainToWarp=\"0\"");
            }
            if (crop.Angle != 0)
            {
                parts.Add($"crs:CropAngle=\"{FmtCrop(crop.Angle)}\"");
            }
        }

        private static string FmtCrop(double v) => v.ToString("0.000000", CultureInfo.InvariantCulture);

        private static void AppendCullingFields(List<string> parts, XmpSidecarDocument doc)
        {
            var keepRating = doc.AuthoredRating is { } authored
                && (XmpParser.ParseRating(authored) ?? 0) == (doc.Rating ?? 0);
            if (keepRating)
            {
                parts.Add($"xmp:Rating=\"{XmpSchema.EscapeAttr(doc.AuthoredRating!)}\"");
            }
            else if (doc.Rating is > 0)
            {
                var rating = Math.Min(doc.Rating.Value, 5);
                parts.Add($"xmp:Rating=\"{rating.ToString(CultureInfo.InvariantCulture)}\"");
            }
            if (doc.AuthoredLabel is { } label
                && (doc.ColorLabel == doc.AuthoredColorLabel || XmpParser.ColorLabelFromXmpLabel(label) is null))
            {
                parts.Add($"xmp:Label=\"{XmpSchema.EscapeAttr(label)}\"");
            }
            if (doc.Flag is "pick" or "reject")
            {
                parts.Add($"papp:Flag=\"{doc.Flag}\"");
            }
            if (!string.IsNullOrEmpty(doc.ColorLabel))
            {
                parts.Add($"papp:ColorLabel=\"{XmpSchema.EscapeAttr(doc.ColorLabel)}\"");
            }
        }

        // ── Nested children ─────────────────────────────────────────────────

        /// <summary>
        /// Interleaves the modeled child blocks — the eight tone curves and,
        /// since #358, the two local-adjustment containers — back into
        /// passthrough content at their original source position (#2671),
        /// via <see cref="XmpSidecarDocument.ChildOrder"/>. A modeled tag
        /// that is now identity (no points, no layers of that kind) emits
        /// nothing at its slot — "identity is silence" — while every other
        /// recorded slot still runs in source order. A block with no
        /// recorded slot (never parsed, or added since) falls back to the
        /// pre-#2671 default: before every recorded slot, in canonical order
        /// (curves, then the linear and radial containers) — the same
        /// output a document with no passthrough content produced before
        /// this fix. Two defensive rules keep a `ChildOrder` that is
        /// missing, stale, or out of sync with <see cref="XmpSidecarDocument.PassthroughNodes"/>
        /// (nothing stops a caller from mutating that list directly, and
        /// nothing required doing so before this PR) from losing content or
        /// crashing the save: every `PassthroughNodes` entry not visited by
        /// a recorded slot is appended afterward rather than dropped, and a
        /// recorded tag the modeled set doesn't recognize is looked up with
        /// `TryGetValue` rather than the indexer.
        /// </summary>
        private static string BuildChildren(XmpSidecarDocument doc)
        {
            var layerOrders = XmpLayerOrder.Assign(doc.Adjustments.LocalAdjustments, doc.VerbatimLayerOrders,
                preservePassthroughBrushPositions: true);
            var modeledBlocks = XmpSchema.ToneCurveElements
                .Select(e => (e.Tag, Block: ToneCurveBlock(e.Tag, e.Curve(doc.Adjustments))))
                .Concat(XmpMaskGroupTemplate.Blocks(doc, layerOrders, ChildIndent))
                .ToList();
            modeledBlocks.Add((XmpRetouch.Tag, doc.Adjustments.Retouch.Xml is { } repairs ? ChildIndent + repairs : null));
            var blocksByTag = modeledBlocks.ToDictionary(b => b.Tag, b => b.Block);

            var recordedTags = new HashSet<string>();
            var visitedPassthroughIndexes = new HashSet<int>();
            var blocks = new List<string>();
            var lastBrushBlockPosition = -1;
            foreach (var slot in doc.ChildOrder)
            {
                if (slot.ModeledTag is { } tag)
                {
                    // Same duplicate guard as the passthrough branch below:
                    // HashSet.Add returns false for a tag already recorded,
                    // so a stale/out-of-sync ChildOrder repeating the same
                    // modeled tag doesn't emit that block twice — only
                    // the first occurrence writes (Copilot review on
                    // #3113).
                    if (!recordedTags.Add(tag)) continue;
                    if (blocksByTag.TryGetValue(tag, out var block) && block is not null) blocks.Add(block);
                }
                else if (slot.PassthroughIndex >= 0 && slot.PassthroughIndex < doc.PassthroughNodes.Count)
                {
                    // HashSet.Add returns false for an index already seen —
                    // a stale/out-of-sync ChildOrder that repeats the same
                    // PassthroughIndex must not duplicate that node in the
                    // output; only the first occurrence emits (Copilot
                    // review on #3113).
                    if (!visitedPassthroughIndexes.Add(slot.PassthroughIndex)) continue;
                    // Preserved unknown node: first line re-indented onto
                    // the canonical ladder, interior whitespace kept as
                    // authored.
                    blocks.Add($"{ChildIndent}{doc.PassthroughNodes[slot.PassthroughIndex]}");
                    if (XmpLayerOrder.IsBrushContainer(doc.PassthroughNodes[slot.PassthroughIndex]))
                        lastBrushBlockPosition = blocks.Count - 1;
                }
            }

            // Never silently drop a passthrough node just because
            // ChildOrder didn't record its position.
            for (var i = 0; i < doc.PassthroughNodes.Count; i++)
            {
                if (!visitedPassthroughIndexes.Contains(i))
                {
                    blocks.Add($"{ChildIndent}{doc.PassthroughNodes[i]}");
                    if (XmpLayerOrder.IsBrushContainer(doc.PassthroughNodes[i]))
                        lastBrushBlockPosition = blocks.Count - 1;
                }
            }

            var freshBlocks = modeledBlocks
                .Where(b => !recordedTags.Contains(b.Tag))
                .Select(b => b.Block)
                .Where(b => b is not null)
                .Select(b => b!);
            var (beforeBrush, afterBrush) = freshBlocks.Aggregate(
                (Before: new List<string>(), After: new List<string>()), (result, block) =>
                {
                    var tag = modeledBlocks.First(entry => entry.Block == block).Tag;
                    if (XmpLayerOrder.FreshBlockFollowsUnkeyedBrushes(
                        doc.Adjustments.LocalAdjustments, doc.VerbatimLayerOrders, tag))
                        result.After.Add(block);
                    else
                        result.Before.Add(block);
                    return result;
                });
            blocks.InsertRange(0, beforeBrush);
            var orderedAfterBrush = afterBrush
                .OrderBy(block => layerOrders.Where(entry => XmpLayerOrder.ContainerTagFor(entry.Layer.Mask) ==
                        modeledBlocks.First(candidate => candidate.Block == block).Tag)
                    .Select(entry => entry.Order).OfType<double>().DefaultIfEmpty(double.MaxValue).Min())
                .ToArray();
            blocks.InsertRange(lastBrushBlockPosition < 0 ? 0 : lastBrushBlockPosition + 1 + beforeBrush.Count,
                orderedAfterBrush);

            return string.Join("\n", blocks);
        }

        /// <summary>
        /// One `papp:SceneLinearToneCurve*` / `crs:ToneCurvePV2012*` block
        /// (#365, #2232), or null for an identity (empty) curve — "identity
        /// is silence". Coordinates live on the model in `[0, 1]` and are
        /// rescaled into the `[0, 255]` wire domain here, then go through
        /// the canonical number codec (raw-core `tone_curves.rs::fmt_coord`).
        /// </summary>
        private static string? ToneCurveBlock(string tag, List<CurvePoint> points)
        {
            if (points.Count == 0) return null;
            return string.Join("\n", new[]
                {
                    $"{ChildIndent}<{tag}>",
                    $"{ChildIndent}  <rdf:Seq>",
                }
                .Concat(points.Select(p =>
                    $"{ChildIndent}    <rdf:li>{WireCoord(p.X)}, {WireCoord(p.Y)}</rdf:li>"))
                .Concat(new[]
                {
                    $"{ChildIndent}  </rdf:Seq>",
                    $"{ChildIndent}</{tag}>",
                }));
        }

        /// <summary>Model coordinate `[0, 1]` → wire text in `[0, 255]`.</summary>
        private static string WireCoord(double v) =>
            XmpSchema.FormatNumber(v * XmpSchema.CurveWireScale);

        // ── Document assembly ───────────────────────────────────────────────

        /// <summary>
        /// Canonical attribute order: namespace priority (xmp, crs, papp, dc,
        /// exif, photoshop, Iptc4xmpCore, xmpRights, then unknown) and
        /// alphabetical by fully-qualified name within each namespace. One part
        /// per name, the first winning: model parts precede passthrough, so a
        /// name the consumed set misses keeps the edit and is never written
        /// twice (#4686, #5475).
        /// </summary>
        private static List<string> SortedAttributeParts(IEnumerable<string> parts) =>
            parts.DistinctBy(AttributeName)
                 .OrderBy(p => XmpSchema.PrefixPriority(AttributeName(p)))
                 .ThenBy(AttributeName, StringComparer.Ordinal)
                 .ToList();

        private static string AttributeName(string part) => part[..part.IndexOf('=')];

        private static string AssembleDocument(
            XmpSidecarDocument doc, List<string> parts, string children)
        {
            var namespaces = new List<(string Prefix, string Uri)>
            {
                ("xmp", XmpSchema.XmpNs),
                ("crs", XmpSchema.CrsNs),
                ("papp", XmpSchema.PappNs),
            };
            var declared = new HashSet<string> { "x", "rdf", "xmp", "crs", "papp" };
            foreach (var ns in doc.PassthroughNamespaces
                         .OrderBy(n => n.Prefix, StringComparer.Ordinal))
            {
                if (declared.Add(ns.Prefix)) namespaces.Add((ns.Prefix, ns.Uri));
            }

            var head = namespaces
                .Select(ns => $"{ChildIndent}xmlns:{ns.Prefix}=\"{XmpSchema.EscapeAttr(ns.Uri)}\"")
                .Concat(SortedAttributeParts(parts).Select(p => $"{ChildIndent}{p}"));
            var body = children.Length == 0 ? "/>" : $">\n{children}\n    </rdf:Description>";

            var lines = new List<string>
            {
                // The `begin` value is a literal U+FEFF byte-order mark,
                // written as an explicit escape so an editor pass can never
                // silently strip it (mirrors xmp-canonical.ts).
                "<?xpacket begin=\"\uFEFF\" id=\"W5M0MpCehiHzreSzNTczkc9d\"?>",
                "<x:xmpmeta xmlns:x=\"adobe:ns:meta/\">",
                "  <rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\">",
                "    <rdf:Description rdf:about=\"\"",
                $"{string.Join("\n", head)}{body}",
            };
            // Preserved rdf:RDF / x:xmpmeta siblings: first line re-indented
            // onto the canonical ladder, interior kept as authored.
            lines.AddRange(doc.PassthroughRdfNodes.Select(n => $"    {n}"));
            lines.Add("  </rdf:RDF>");
            lines.AddRange(doc.PassthroughXmpmetaNodes.Select(n => $"  {n}"));
            lines.Add("</x:xmpmeta>");
            lines.Add("<?xpacket end=\"w\"?>");
            return string.Join("\n", lines);
        }

        /// <summary>
        /// Stable identity for model comparisons and rendered derivatives.
        /// Windows keeps Maple brush XML passthrough-owned, so its source
        /// container is intentionally absent from a synthetic document built
        /// from an AdjustmentState. Include the brush render model separately
        /// without changing the bytes written back to the sidecar.
        /// </summary>
        public static string Fingerprint(AdjustmentState model)
        {
            var xml = Serialize(new XmpSidecarDocument { Adjustments = model });
            var brushes = XmpBrushCorrections.RenderFingerprint(model);
            return brushes.Length == 0 ? xml : xml + "\n" + brushes;
        }
    }
}
