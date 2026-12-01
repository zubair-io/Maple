using System.Globalization;
using Maple.WinUI.Services.Metadata;
using Maple.WinUI.ViewModels;
using Xunit;

namespace Maple.WinUI.Tests;

public sealed class InspectorFocalLengthTests : IDisposable
{
    private readonly CultureInfo _originalCulture = CultureInfo.CurrentCulture;

    public InspectorFocalLengthTests()
    {
        CultureInfo.CurrentCulture = CultureInfo.GetCultureInfo("en-US");
    }

    public void Dispose() => CultureInfo.CurrentCulture = _originalCulture;

    [Theory]
    [InlineData(null, "—")]
    [InlineData(0.0, "—")]
    [InlineData(-35.0, "—")]
    [InlineData(double.NaN, "—")]
    [InlineData(double.PositiveInfinity, "—")]
    [InlineData(35.0, "35 mm")]
    [InlineData(24.75, "24,75 mm")]
    [InlineData(0.004, "0,004 mm")]
    [InlineData(0.0004, "0,0004 mm")]
    public void FocalLengthHasUnitsAndHonestAbsentState(double? value, string expected)
    {
        var previous = CultureInfo.CurrentCulture;
        try
        {
            CultureInfo.CurrentCulture = CultureInfo.GetCultureInfo("fr-FR");
            Assert.Equal(expected, new PhotoItem { FocalLengthMm = value }.FocalLengthDisplay);
        }
        finally { CultureInfo.CurrentCulture = previous; }
    }

    [Theory]
    [InlineData("en-US", 0.0049, 0.0049)]
    [InlineData("fr-FR", 0.0049, 0.0049)]
    [InlineData("ar-SA", 0.0049, 0.0049)]
    [InlineData("en-US", 0.005, 0.01)]
    [InlineData("fr-FR", 0.005, 0.01)]
    [InlineData("ar-SA", 0.005, 0.01)]
    public void SmallPositiveFocalLengthDoesNotBecomeZeroAcrossLocales(string culture, double value, double expected)
    {
        CultureInfo.CurrentCulture = CultureInfo.GetCultureInfo(culture);
        var display = new PhotoItem { FocalLengthMm = value }.FocalLengthDisplay;
        Assert.EndsWith(" mm", display);
        Assert.Equal(expected, double.Parse(display[..^3], CultureInfo.CurrentCulture));
    }

    [Fact]
    public void AsyncFocalHydrationNotifiesDisplayedValue()
    {
        var photo = new PhotoItem();
        var changed = new List<string?>();
        photo.PropertyChanged += (_, e) => changed.Add(e.PropertyName);
        photo.FocalLengthMm = 85;
        Assert.Contains(nameof(PhotoItem.FocalLengthDisplay), changed);
        Assert.Equal("85 mm", photo.FocalLengthDisplay);
    }

    [Fact]
    public void LocalTiffRationalReachesDisplayWithoutDevelopingOrWritingOriginal()
    {
        var path = Path.Combine(Path.GetTempPath(), "maple-focal-" + Guid.NewGuid().ToString("N") + ".dng");
        // One real little-endian TIFF IFD with EXIF FocalLength RATIONAL 99/4.
        byte[] bytes = [0x49, 0x49, 42, 0, 8, 0, 0, 0, 1, 0,
            0x0a, 0x92, 5, 0, 1, 0, 0, 0, 26, 0, 0, 0, 0, 0, 0, 0,
            99, 0, 0, 0, 4, 0, 0, 0];
        try
        {
            File.WriteAllBytes(path, bytes);
            var exif = ExifReader.Read(path);
            Assert.NotNull(exif);
            Assert.Equal("24.75 mm", new PhotoItem { FocalLengthMm = exif.FocalLengthMm }.FocalLengthDisplay);
            Assert.Equal(bytes, File.ReadAllBytes(path));
            Assert.False(File.Exists(Path.ChangeExtension(path, ".xmp")));
        }
        finally { File.Delete(path); }
    }
}
