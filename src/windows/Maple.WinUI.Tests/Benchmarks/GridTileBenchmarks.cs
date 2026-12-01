using Maple.WinUI.Services;
using System.Runtime.CompilerServices;
using Xunit;
using Xunit.Abstractions;

namespace Maple.WinUI.Tests;

[Collection(Bench.CollectionName)]
[Trait("Category", "Benchmark")]
public sealed class GridTileBenchmarks(ITestOutputHelper output)
{
    private const int FixtureTiles = 20;

    [BenchmarkFact(native: true)]
    public async Task Grid_tile_png_fixture_converted_by_the_display_image_cache()
    {
        RuntimeHelpers.RunClassConstructor(typeof(RawFfiLayoutTests).TypeHandle);
        var root = Path.Combine(Bench.FixtureDirectory, "tiles");
        if (Directory.Exists(root)) Directory.Delete(root, recursive: true);
        Directory.CreateDirectory(root);
        var pngDirectory = Path.Combine(root, "png-512");
        var avifs = Enumerable.Range(0, FixtureTiles).Select(seed => DisplayImageCacheConcurrencyTests.WriteAvifTile(root, seed)).ToArray();
        var convert = new List<double>();
        foreach (var avif in avifs)
            convert.Add(await Bench.MeasureAsync(async () => Assert.NotNull(await DisplayImageCache.PrepareAsync(avif, 512, default, pngDirectory))));
        var pngs = Directory.GetFiles(pngDirectory, "*.png");
        Assert.Equal(FixtureTiles, pngs.Length);
        Bench.Line(output, $"tiles: {FixtureTiles} synthetic photographic-noise 640x427 AVIF at {avifs.Average(path => new FileInfo(path).Length) / 1024:0} KiB average became 512 px lossless PNG at {pngs.Average(path => new FileInfo(path).Length) / 1024:0} KiB average (DisplayImageCache.PrepareAsync, one at a time)");
        Bench.Stats(output, "tiles: AVIF to 512 px PNG per tile", convert);
    }
}
