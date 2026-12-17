// XmpSidecarDocument — the Windows model of one parsed .xmp sidecar.
//
// Mirrors the TypeScript reference (`src/web/projects/maple-editor/src/lib/xmp/`)
// and the canonical contract in `docs/xmp-canonical-format.md`: adjustments,
// culling (rating / flag / color label), version signaling, the WB scale
// stamp, and the passthrough buckets that preserve everything Maple does not
// model across a read-modify-write.

using System;
using System.Collections.Generic;
using System.Globalization;
using Maple.WinUI.Models;

namespace Maple.WinUI.Services.Xmp
{
    /// <summary>One passthrough attribute (`name="value"`, name includes prefix).</summary>
    public readonly record struct XmpAttribute(string Name, string Value);

    /// <summary>One namespace declaration required by passthrough content.</summary>
    public readonly record struct XmpNamespaceDecl(string Prefix, string Uri);

    /// <summary>
    /// One slot in the original child-element order of `rdf:Description`,
    /// captured during parse (#2671) so a rewrite doesn't unconditionally
    /// reorder passthrough content relative to the modeled child blocks.
    /// A slot is either a recognized modeled tag (`ModeledTag` set: a
    /// tone-curve element such as `"papp:SceneLinearToneCurve"`, or since
    /// #358 a local-adjustment container such as
    /// `"crs:GradientBasedCorrections"`) or the index of a
    /// <see cref="XmpSidecarDocument.PassthroughNodes"/> entry
    /// (`PassthroughIndex` set, `ModeledTag` null). A modeled tag with no
    /// recorded slot — never seen in the source document, because there
    /// was no parse at all or the block was added after loading — falls
    /// back to the writer's pre-#2671 default position: before every
    /// recorded slot, in canonical order.
    /// </summary>
    public readonly record struct ChildSlot(string? ModeledTag, int PassthroughIndex)
    {
        public static ChildSlot ForModeled(string tag) => new(tag, -1);
        public static ChildSlot ForPassthrough(int index) => new(null, index);
    }

    /// <summary>Passthrough brush XML plus the original child ordering needed
    /// to restore an undoable Reset All without moving brush layers.</summary>
    public sealed class BrushCorrectionRestoreSnapshot
    {
        internal BrushCorrectionRestoreSnapshot(
            IReadOnlyList<string> containers,
            IReadOnlyList<string> passthroughNodes,
            IReadOnlyList<ChildSlot> childOrder,
            IReadOnlyList<XmpMaskGroupTemplate> maskGroups,
            IReadOnlyList<double> verbatimLayerOrders)
        {
            Containers = containers;
            PassthroughNodes = passthroughNodes;
            ChildOrder = childOrder;
            MaskGroups = maskGroups;
            VerbatimLayerOrders = verbatimLayerOrders;
        }

        public IReadOnlyList<string> Containers { get; }
        internal IReadOnlyList<string> PassthroughNodes { get; }
        internal IReadOnlyList<ChildSlot> ChildOrder { get; }
        internal IReadOnlyList<XmpMaskGroupTemplate> MaskGroups { get; }
        internal IReadOnlyList<double> VerbatimLayerOrders { get; }

    }

    /// <summary>
    /// One parsed sidecar. Fields Maple models live in <see cref="Adjustments"/>
    /// and the culling properties; everything else the source document carried
    /// rides the passthrough lists and re-emits verbatim on save.
    /// </summary>
    public sealed class XmpSidecarDocument
    {
        public AdjustmentState Adjustments { get; set; } = new();

        /// <summary>`xmp:Rating` 1..5; null = unrated (0 is never written — Adobe convention).</summary>
        public int? Rating { get; set; }

        /// <summary>`papp:Flag` — "pick" / "reject"; null = unflagged (attribute omitted).</summary>
        public string? Flag { get; set; }

        /// <summary>`papp:ColorLabel` — red/orange/yellow/green/blue/purple; null = unset.</summary>
        public string? ColorLabel { get; set; }

        /// <summary>
        /// `xmp:Rating` / `xmp:Label` exactly as the source authored them, and the
        /// colour label the source resolved to (#4403). The writer keeps them
        /// untouched unless <see cref="Rating"/> or <see cref="ColorLabel"/> changed,
        /// so a Lightroom reject (`-1`) or a `3.0` survives an unrelated edit.
        /// </summary>
        public string? AuthoredRating { get; set; }
        public string? AuthoredLabel { get; set; }
        public string? AuthoredColorLabel { get; set; }

        /// <summary>`crs:Version` — imported sidecars retain their original string.</summary>
        public string Version { get; set; } = "11.0";

        /// <summary>`crs:ProcessVersion` — imported sidecars retain their original string.</summary>
        public string ProcessVersion { get; set; } = "11.0";

        /// <summary>
        /// The model's existing `papp:WbScaleVersion` stamp. Complete V2–V4
        /// pairs normalize to V5 on read. Partial imports retain their original
        /// scale in ImportedWhiteBalance until the actual RAW can resolve them;
        /// the writer uses that original intent until a WB action replaces it.
        /// </summary>
        public int WbScaleVersion
        {
            get => Adjustments.WhiteBalanceScaleVersion;
            set => Adjustments.WhiteBalanceScaleVersion = value;
        }

        /// <summary>`papp:RetouchFrameVersion="2"` was present: the repair list is upright (#4473).</summary>
        public bool RetouchFrameStamped { get; set; }

        /// <summary>Unknown attributes on `rdf:Description`, re-emitted sorted canonically.</summary>
        public List<XmpAttribute> PassthroughAttributes { get; set; } = new();

        /// <summary>Namespace declarations the passthrough attributes need.</summary>
        public List<XmpNamespaceDecl> PassthroughNamespaces { get; set; } = new();

        /// <summary>Unknown child elements of `rdf:Description`, verbatim XML, source order.</summary>
        public List<string> PassthroughNodes { get; set; } = new();

        /// <summary>
        /// Original relative order (#2671) of <see cref="PassthroughNodes"/>
        /// entries against the modeled child blocks — see
        /// <see cref="ChildSlot"/>. Empty for a document that was never
        /// parsed (a fresh in-memory model), which is also the correct
        /// input for the writer's fallback ordering.
        /// </summary>
        public List<ChildSlot> ChildOrder { get; set; } = new();
        /// <summary>Original group containers with stable modeled slots and opaque XML.</summary>
        internal List<XmpMaskGroupTemplate> MaskGroups { get; } = new();
        /// <summary>`papp:LayerOrder` keys of corrections re-emitted verbatim, in document order.</summary>
        internal List<double> VerbatimLayerOrders { get; } = new();

        /// <summary>Siblings of `rdf:Description` inside `rdf:RDF`, verbatim XML.</summary>
        public List<string> PassthroughRdfNodes { get; set; } = new();

        /// <summary>Siblings of `rdf:RDF` inside `x:xmpmeta`, verbatim XML.</summary>
        public List<string> PassthroughXmpmetaNodes { get; set; } = new();
    }

    /// <summary>One numeric adjustment field: XMP key plus model accessors.</summary>
    internal sealed record XmpNumericField(
        string Key,
        Func<AdjustmentState, double> Get,
        Action<AdjustmentState, double> Set);

    /// <summary>
    /// Shared schema: field table, namespace URIs, canonical-prefix mapping,
    /// number codec and XML escaping. Single source for parser + writer so the
    /// two cannot drift.
    /// </summary>
    internal static class XmpSchema
    {
        public const string RdfNs = "http://www.w3.org/1999/02/22-rdf-syntax-ns#";
        public const string XNs = "adobe:ns:meta/";
        public const string XmpNs = "http://ns.adobe.com/xap/1.0/";
        public const string CrsNs = "http://ns.adobe.com/camera-raw-settings/1.0/";
        public const string PappNs = "http://ns.justmaple.app/photo/1.0/";
        public const string PappNsLegacy = "http://ns.justmaple.app/1.0/";
        public const string MapleNs = "https://maple.app/ns/1.0/";
        public const string XmlnsNs = "http://www.w3.org/2000/xmlns/";

        /// <summary>Recognized prefix → URIs (first entry is canonical). Mirrors `xmp-dom-utils.ts`.</summary>
        public static readonly IReadOnlyList<(string Prefix, string[] Uris)> KnownNamespaces = new[]
        {
            ("rdf", new[] { RdfNs }),
            ("xmp", new[] { XmpNs }),
            ("crs", new[] { CrsNs }),
            ("papp", new[] { PappNs, PappNsLegacy }),
            ("maple", new[] { MapleNs }),
            ("dc", new[] { "http://purl.org/dc/elements/1.1/" }),
            ("exif", new[] { "http://ns.adobe.com/exif/1.0/" }),
            ("photoshop", new[] { "http://ns.adobe.com/photoshop/1.0/" }),
            ("Iptc4xmpCore", new[] { "http://iptc.org/std/Iptc4xmpCore/1.0/xmlns/" }),
            ("xmpRights", new[] { "http://ns.adobe.com/xap/1.0/rights/" }),
        };

        /// <summary>Canonical prefix for a namespace URI, or null when unrecognized.</summary>
        public static string? CanonicalPrefixFor(string uri)
        {
            foreach (var (prefix, uris) in KnownNamespaces)
            {
                if (Array.IndexOf(uris, uri) >= 0) return prefix;
            }
            return null;
        }

        public static bool IsPappUri(string uri) => uri == PappNs || uri == PappNsLegacy;

        /// <summary>
        /// Attribute sort rank (`docs/xmp-canonical-format.md` § "Attribute
        /// ordering"): namespace priority, unknown namespaces last.
        /// </summary>
        public static int PrefixPriority(string qualifiedName)
        {
            var colon = qualifiedName.IndexOf(':');
            if (colon < 0) return 500;
            return qualifiedName[..colon] switch
            {
                "xmp" => 0,
                "crs" => 1,
                "papp" => 2,
                "dc" => 3,
                "exif" => 4,
                "photoshop" => 5,
                "Iptc4xmpCore" => 6,
                "xmpRights" => 7,
                _ => 500,
            };
        }

        /// <summary>
        /// Canonical numeric wire codec (`numericSerializer` in TS,
        /// `XMPSerializer.fmtNum` in Swift): integers bare, non-integers
        /// rounded to two decimals with trailing zeros dropped. Rounding is
        /// half-toward-positive-infinity to match JavaScript's `Math.round`.
        /// </summary>
        public static string FormatNumber(double v)
        {
            if (!double.IsFinite(v)) return "0";
            if (v == Math.Floor(v) && Math.Abs(v) < 1e15)
            {
                return ((long)v).ToString(CultureInfo.InvariantCulture);
            }
            var rounded = Math.Floor(v * 100.0 + 0.5) / 100.0;
            return rounded == Math.Floor(rounded)
                ? ((long)rounded).ToString(CultureInfo.InvariantCulture)
                : rounded.ToString(CultureInfo.InvariantCulture);
        }

        /// <summary>Attribute-value escaping: `&amp;`, `&lt;`, `&gt;`, `&quot;`.</summary>
        public static string EscapeAttr(string value) => value
            .Replace("&", "&amp;")
            .Replace("<", "&lt;")
            .Replace(">", "&gt;")
            .Replace("\"", "&quot;");

        /// <summary>Element-text escaping for `rdf:li` content: `&amp;`, `&lt;`, `&gt;`.</summary>
        public static string EscapeText(string value) => value
            .Replace("&", "&amp;")
            .Replace("<", "&lt;")
            .Replace(">", "&gt;");

        private static XmpNumericField F(
            string key, Func<AdjustmentState, double> get, Action<AdjustmentState, double> set) =>
            new(key, get, set);

        /// <summary>Canonical defaults — the omit-on-write sentinel for every numeric field.</summary>
        public static readonly AdjustmentState Defaults = new();

        /// <summary>
        /// Wire domain of a tone-curve control-point coordinate: PV2012's
        /// [0, 255] (raw-core `xmp/tone_curves.rs` `WIRE_SCALE`). The model
        /// (`CurvePoint`) is [0, 1]; the parser divides by this on read and
        /// the writer multiplies on write, so the scale is applied at this
        /// boundary only — exactly where raw-core, Swift and TypeScript
        /// apply it (#3234).
        /// </summary>
        public const double CurveWireScale = 255.0;

        /// <summary>
        /// Numeric field table, mirroring `ADJUSTMENT_FIELDS` in `xmp-fields.ts`
        /// (same keys, same model mapping). Emit order is irrelevant — the
        /// writer sorts attributes canonically.
        /// </summary>
        public static readonly IReadOnlyList<XmpNumericField> NumericFields = new[]
        {
            F("papp:FilmStrength", a => a.FilmStrength, (a, v) => a.FilmStrength = v),
            F("papp:FilmGrain", a => a.FilmGrain, (a, v) => a.FilmGrain = v),
            F("crs:Temperature", a => a.Temperature, (a, v) => a.Temperature = v),
            F("crs:Tint", a => a.Tint, (a, v) => a.Tint = v),
            F("crs:Exposure2012", a => a.Exposure, (a, v) => a.Exposure = v),
            F("papp:Brightness", a => a.Brightness, (a, v) => a.Brightness = v),
            F("crs:Contrast2012", a => a.Contrast, (a, v) => a.Contrast = v),
            F("crs:Highlights2012", a => a.Highlights, (a, v) => a.Highlights = v),
            F("crs:Shadows2012", a => a.Shadows, (a, v) => a.Shadows = v),
            F("crs:Whites2012", a => a.Whites, (a, v) => a.Whites = v),
            F("crs:Blacks2012", a => a.Blacks, (a, v) => a.Blacks = v),
            F("crs:ParametricHighlights", a => a.ParametricHighlights, (a, v) => a.ParametricHighlights = v),
            F("crs:ParametricLights", a => a.ParametricLights, (a, v) => a.ParametricLights = v),
            F("crs:ParametricDarks", a => a.ParametricDarks, (a, v) => a.ParametricDarks = v),
            F("crs:ParametricShadows", a => a.ParametricShadows, (a, v) => a.ParametricShadows = v),
            // Split points (#3223): non-zero per-field defaults (25/50/75),
            // handled by the same compare-against-`Defaults` omit rule.
            F("crs:ParametricShadowSplit", a => a.ParametricShadowSplit, (a, v) => a.ParametricShadowSplit = v),
            F("crs:ParametricMidtoneSplit", a => a.ParametricMidtoneSplit, (a, v) => a.ParametricMidtoneSplit = v),
            F("crs:ParametricHighlightSplit", a => a.ParametricHighlightSplit, (a, v) => a.ParametricHighlightSplit = v),
            F("crs:Vibrance", a => a.Vibrance, (a, v) => a.Vibrance = v),
            F("crs:Saturation", a => a.Saturation, (a, v) => a.Saturation = v),
            F("papp:Richness", a => a.Richness, (a, v) => a.Richness = v),
            F("crs:Clarity2012", a => a.Clarity, (a, v) => a.Clarity = v),
            F("crs:Texture", a => a.Texture, (a, v) => a.Texture = v),
            F("crs:Dehaze", a => a.Dehaze, (a, v) => a.Dehaze = v),
            F("crs:Sharpness", a => a.SharpenAmount, (a, v) => a.SharpenAmount = v),
            F("crs:SharpenRadius", a => a.SharpenRadius, (a, v) => a.SharpenRadius = v),
            F("crs:SharpenDetail", a => a.SharpenDetail, (a, v) => a.SharpenDetail = v),
            F("crs:SharpenEdgeMasking", a => a.SharpenMasking, (a, v) => a.SharpenMasking = v),
            F("papp:CaptureSharpeningAmount", a => a.CaptureSharpeningAmount, (a, v) => a.CaptureSharpeningAmount = v),
            F("papp:CaptureSharpeningSigma", a => a.CaptureSharpeningSigma, (a, v) => a.CaptureSharpeningSigma = v),
            F("crs:LuminanceSmoothing", a => a.NrLuminance, (a, v) => a.NrLuminance = v),
            F("crs:ColorNoiseReduction", a => a.NrColor, (a, v) => a.NrColor = v),
            F("papp:ChromaPrefilter", a => a.ChromaPrefilter, (a, v) => a.ChromaPrefilter = v),
            F("papp:DeepDenoise", a => a.DeepDenoise, (a, v) => a.DeepDenoise = v),
            F("crs:PostCropVignetteAmount", a => a.VignetteAmount, (a, v) => a.VignetteAmount = v),
            F("crs:PostCropVignetteFeather", a => a.VignetteFeather, (a, v) => a.VignetteFeather = v),
            F("crs:GrainAmount", a => a.GrainAmount, (a, v) => a.GrainAmount = v),
            F("crs:GrainSize", a => a.GrainSize, (a, v) => a.GrainSize = v),
            F("crs:GrainFrequency", a => a.GrainRoughness, (a, v) => a.GrainRoughness = v),
            F("crs:SplitToningShadowHue", a => a.SplitToneShadowHue, (a, v) => a.SplitToneShadowHue = v),
            F("crs:SplitToningShadowSaturation", a => a.SplitToneShadowSaturation, (a, v) => a.SplitToneShadowSaturation = v),
            F("crs:SplitToningHighlightHue", a => a.SplitToneHighlightHue, (a, v) => a.SplitToneHighlightHue = v),
            F("crs:SplitToningHighlightSaturation", a => a.SplitToneHighlightSaturation, (a, v) => a.SplitToneHighlightSaturation = v),
            F("crs:SplitToningBalance", a => a.SplitToneBalance, (a, v) => a.SplitToneBalance = v),
            F("crs:ColorGradeShadowLum", a => a.ColorGradeShadowLuminance, (a, v) => a.ColorGradeShadowLuminance = v),
            F("crs:ColorGradeMidtoneHue", a => a.ColorGradeMidtoneHue, (a, v) => a.ColorGradeMidtoneHue = v),
            F("crs:ColorGradeMidtoneSat", a => a.ColorGradeMidtoneSaturation, (a, v) => a.ColorGradeMidtoneSaturation = v),
            F("crs:ColorGradeMidtoneLum", a => a.ColorGradeMidtoneLuminance, (a, v) => a.ColorGradeMidtoneLuminance = v),
            F("crs:ColorGradeHighlightLum", a => a.ColorGradeHighlightLuminance, (a, v) => a.ColorGradeHighlightLuminance = v),
            F("crs:ColorGradeGlobalHue", a => a.ColorGradeGlobalHue, (a, v) => a.ColorGradeGlobalHue = v),
            F("crs:ColorGradeGlobalSat", a => a.ColorGradeGlobalSaturation, (a, v) => a.ColorGradeGlobalSaturation = v),
            F("crs:ColorGradeGlobalLum", a => a.ColorGradeGlobalLuminance, (a, v) => a.ColorGradeGlobalLuminance = v),
            F("papp:ColorGradeBlending", a => a.ColorGradeBlending, (a, v) => a.ColorGradeBlending = v),
            F("papp:ColorGradeShadowEdge", a => a.ColorGradeShadowEdge, (a, v) => a.ColorGradeShadowEdge = v),
            F("papp:ColorGradeHighlightEdge", a => a.ColorGradeHighlightEdge, (a, v) => a.ColorGradeHighlightEdge = v),
            F("crs:HueAdjustmentRed", a => a.HueAdjustmentRed, (a, v) => a.HueAdjustmentRed = v),
            F("crs:HueAdjustmentOrange", a => a.HueAdjustmentOrange, (a, v) => a.HueAdjustmentOrange = v),
            F("crs:HueAdjustmentYellow", a => a.HueAdjustmentYellow, (a, v) => a.HueAdjustmentYellow = v),
            F("crs:HueAdjustmentGreen", a => a.HueAdjustmentGreen, (a, v) => a.HueAdjustmentGreen = v),
            F("crs:HueAdjustmentAqua", a => a.HueAdjustmentAqua, (a, v) => a.HueAdjustmentAqua = v),
            F("crs:HueAdjustmentBlue", a => a.HueAdjustmentBlue, (a, v) => a.HueAdjustmentBlue = v),
            F("crs:HueAdjustmentPurple", a => a.HueAdjustmentPurple, (a, v) => a.HueAdjustmentPurple = v),
            F("crs:HueAdjustmentMagenta", a => a.HueAdjustmentMagenta, (a, v) => a.HueAdjustmentMagenta = v),
            F("crs:SaturationAdjustmentRed", a => a.SaturationAdjustmentRed, (a, v) => a.SaturationAdjustmentRed = v),
            F("crs:SaturationAdjustmentOrange", a => a.SaturationAdjustmentOrange, (a, v) => a.SaturationAdjustmentOrange = v),
            F("crs:SaturationAdjustmentYellow", a => a.SaturationAdjustmentYellow, (a, v) => a.SaturationAdjustmentYellow = v),
            F("crs:SaturationAdjustmentGreen", a => a.SaturationAdjustmentGreen, (a, v) => a.SaturationAdjustmentGreen = v),
            F("crs:SaturationAdjustmentAqua", a => a.SaturationAdjustmentAqua, (a, v) => a.SaturationAdjustmentAqua = v),
            F("crs:SaturationAdjustmentBlue", a => a.SaturationAdjustmentBlue, (a, v) => a.SaturationAdjustmentBlue = v),
            F("crs:SaturationAdjustmentPurple", a => a.SaturationAdjustmentPurple, (a, v) => a.SaturationAdjustmentPurple = v),
            F("crs:SaturationAdjustmentMagenta", a => a.SaturationAdjustmentMagenta, (a, v) => a.SaturationAdjustmentMagenta = v),
            F("crs:LuminanceAdjustmentRed", a => a.LuminanceAdjustmentRed, (a, v) => a.LuminanceAdjustmentRed = v),
            F("crs:LuminanceAdjustmentOrange", a => a.LuminanceAdjustmentOrange, (a, v) => a.LuminanceAdjustmentOrange = v),
            F("crs:LuminanceAdjustmentYellow", a => a.LuminanceAdjustmentYellow, (a, v) => a.LuminanceAdjustmentYellow = v),
            F("crs:LuminanceAdjustmentGreen", a => a.LuminanceAdjustmentGreen, (a, v) => a.LuminanceAdjustmentGreen = v),
            F("crs:LuminanceAdjustmentAqua", a => a.LuminanceAdjustmentAqua, (a, v) => a.LuminanceAdjustmentAqua = v),
            F("crs:LuminanceAdjustmentBlue", a => a.LuminanceAdjustmentBlue, (a, v) => a.LuminanceAdjustmentBlue = v),
            F("crs:LuminanceAdjustmentPurple", a => a.LuminanceAdjustmentPurple, (a, v) => a.LuminanceAdjustmentPurple = v),
            F("crs:LuminanceAdjustmentMagenta", a => a.LuminanceAdjustmentMagenta, (a, v) => a.LuminanceAdjustmentMagenta = v),
            F("crs:GrayMixerRed", a => a.GrayMixerRed, (a, v) => a.GrayMixerRed = v),
            F("crs:GrayMixerOrange", a => a.GrayMixerOrange, (a, v) => a.GrayMixerOrange = v),
            F("crs:GrayMixerYellow", a => a.GrayMixerYellow, (a, v) => a.GrayMixerYellow = v),
            F("crs:GrayMixerGreen", a => a.GrayMixerGreen, (a, v) => a.GrayMixerGreen = v),
            F("crs:GrayMixerAqua", a => a.GrayMixerAqua, (a, v) => a.GrayMixerAqua = v),
            F("crs:GrayMixerBlue", a => a.GrayMixerBlue, (a, v) => a.GrayMixerBlue = v),
            F("crs:GrayMixerPurple", a => a.GrayMixerPurple, (a, v) => a.GrayMixerPurple = v),
            F("crs:GrayMixerMagenta", a => a.GrayMixerMagenta, (a, v) => a.GrayMixerMagenta = v),
            F("crs:LensProfileDistortionScale", a => a.LensCorrectionDistortion, (a, v) => a.LensCorrectionDistortion = v),
            F("crs:LensProfileChromaticAberrationScale", a => a.LensCorrectionCa, (a, v) => a.LensCorrectionCa = v),
            F("crs:LensProfileVignettingScale", a => a.LensCorrectionVignetting, (a, v) => a.LensCorrectionVignetting = v),
            // Manual geometry (#3410): Adobe's own keys, read and written
            // unrescaled so a Lightroom-authored keystone survives a
            // Maple round-trip. `PerspectiveScale`'s default is 100, which the
            // generic omit rule handles on its own (it compares against
            // `XmpSchema.Defaults`, a fresh `AdjustmentState`).
            F("crs:PerspectiveVertical", a => a.PerspectiveVertical, (a, v) => a.PerspectiveVertical = v),
            F("crs:PerspectiveHorizontal", a => a.PerspectiveHorizontal, (a, v) => a.PerspectiveHorizontal = v),
            F("crs:PerspectiveRotate", a => a.PerspectiveRotate, (a, v) => a.PerspectiveRotate = v),
            F("crs:PerspectiveScale", a => a.PerspectiveScale, (a, v) => a.PerspectiveScale = v),
            F("crs:PerspectiveAspect", a => a.PerspectiveAspect, (a, v) => a.PerspectiveAspect = v),
            F("crs:PerspectiveX", a => a.PerspectiveX, (a, v) => a.PerspectiveX = v),
            F("crs:PerspectiveY", a => a.PerspectiveY, (a, v) => a.PerspectiveY = v),
            // Profile-free defringe (#3411). The four hue edges have non-zero
            // canonical defaults (30/70, 40/60); `Defaults` above is a real
            // AdjustmentState, so omit-on-write compares against those rather
            // than against zero. `crs:AutoLateralCA` is a toggle, so it lives
            // in the writer's enum block instead of this numeric table.
            F("crs:DefringePurpleAmount", a => a.DefringePurpleAmount, (a, v) => a.DefringePurpleAmount = v),
            F("crs:DefringePurpleHueLo", a => a.DefringePurpleHueLo, (a, v) => a.DefringePurpleHueLo = v),
            F("crs:DefringePurpleHueHi", a => a.DefringePurpleHueHi, (a, v) => a.DefringePurpleHueHi = v),
            F("crs:DefringeGreenAmount", a => a.DefringeGreenAmount, (a, v) => a.DefringeGreenAmount = v),
            F("crs:DefringeGreenHueLo", a => a.DefringeGreenHueLo, (a, v) => a.DefringeGreenHueLo = v),
            F("crs:DefringeGreenHueHi", a => a.DefringeGreenHueHi, (a, v) => a.DefringeGreenHueHi = v),
        };

        /// <summary>
        /// Point-curve element tags in canonical emit order: the four
        /// scene-linear `papp:` curves (#365) followed by the four
        /// display-referred `crs:ToneCurvePV2012*` curves (#2232). A
        /// different quantity from the scene-linear family — applied
        /// post-AgX, independently per R/G/B channel — but structurally
        /// the same nested-`rdf:Seq` shape, so both families share this one
        /// table and the parser/writer machinery that walks it.
        /// </summary>
        public static readonly IReadOnlyList<(string Tag, Func<AdjustmentState, List<CurvePoint>> Curve)> ToneCurveElements =
            new (string, Func<AdjustmentState, List<CurvePoint>>)[]
            {
                ("papp:SceneLinearToneCurve", a => a.ToneCurveLuma),
                ("papp:SceneLinearToneCurveRed", a => a.ToneCurveRed),
                ("papp:SceneLinearToneCurveGreen", a => a.ToneCurveGreen),
                ("papp:SceneLinearToneCurveBlue", a => a.ToneCurveBlue),
                ("crs:ToneCurvePV2012", a => a.DisplayToneCurveLuma),
                ("crs:ToneCurvePV2012Red", a => a.DisplayToneCurveRed),
                ("crs:ToneCurvePV2012Green", a => a.DisplayToneCurveGreen),
                ("crs:ToneCurvePV2012Blue", a => a.DisplayToneCurveBlue),
                ("papp:ColorCurveHueVsHue", a => a.ColorCurveHueVsHue),
                ("papp:ColorCurveHueVsSat", a => a.ColorCurveHueVsSat),
                ("papp:ColorCurveHueVsLuma", a => a.ColorCurveHueVsLuma),
                ("papp:ColorCurveLumaVsSat", a => a.ColorCurveLumaVsSat),
                ("papp:ColorCurveSatVsSat", a => a.ColorCurveSatVsSat),
                ("papp:ColorCurveSatVsLuma", a => a.ColorCurveSatVsLuma),
            };

        /// <summary>The six-color label vocabulary (#1657).</summary>
        public static readonly IReadOnlyList<string> ColorLabels =
            Maple.WinUI.Generated.ColorLabelVocabulary.Values;
    }
}
