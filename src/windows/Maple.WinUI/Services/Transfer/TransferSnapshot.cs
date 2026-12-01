using System.IO;
using System.Text;
using System.Threading;
using System.Threading.Tasks;
using Maple.WinUI.Services.Xmp;

namespace Maple.WinUI.Services.Transfer;

public sealed record TransferSnapshot(XmpSidecarDocument Document, string? ExpectedHash)
{
    /// <summary>Read the exact local revision used by preview; only a genuinely
    /// absent sidecar uses defaults.</summary>
    public static async Task<TransferSnapshot> ReadAsync(string path, CancellationToken cancellation)
    {
        var bytes = await Task.Run(() => SidecarStore.ReadSnapshot(path), cancellation);
        var hash = SidecarStore.SnapshotHash(bytes);
        var xml = bytes == null ? null : Decode(bytes);
        cancellation.ThrowIfCancellationRequested();
        var document = xml == null ? new XmpSidecarDocument() : XmpParser.Parse(xml)
            ?? throw new InvalidDataException("The existing sidecar cannot be read. It has not been replaced.");
        return new(document, hash);
    }

    private static string Decode(byte[] bytes)
    {
        using var stream = new MemoryStream(bytes);
        using var reader = new StreamReader(stream, new UTF8Encoding(false, true), true);
        return reader.ReadToEnd();
    }
}
