// RawJpegStackGateTests — when a Browse listing folds RAW+JPEG pairs (#5848):
// a local folder follows the device-local Settings switch, and an active
// format filter turns folding off.

using System.Linq;
using System.Text.Json;
using Maple.WinUI.Services;
using Maple.WinUI.ViewModels;
using Xunit;

namespace Maple.WinUI.Tests
{
    public class RawJpegStackGateTests
    {
        [Theory]
        [InlineData(true, true, false, true)]
        [InlineData(true, false, false, false)]
        [InlineData(false, true, false, false)]
        [InlineData(true, true, true, false)]
        public void FoldsInALocalFolderWhenTheSwitchIsOnAndNoFormatFilterIsActive(
            bool localFolder, bool localSwitch, bool formatFilter, bool expected) =>
            Assert.Equal(expected, RawJpegStackFold.ShouldFold(localFolder, localSwitch, formatFilter));

        [Theory]
        [InlineData("All", false)]
        [InlineData("JPG", true)]
        [InlineData("CR3", true)]
        public void OnlyAFormatOtherThanAllCountsAsAnActiveFormatFilter(string format, bool active) =>
            Assert.Equal(active, RawJpegStackFold.IsFormatFilterActive(format));

        [Fact]
        public void TheLocalSwitchDefaultsToOn_AlsoForASettingsFileWrittenBeforeItExisted()
        {
            Assert.True(new AppSettings().ShowRawJpegStacks);
            Assert.True(JsonSerializer.Deserialize<AppSettings>("{\"BrowseSort\":\"Name\"}")!.ShowRawJpegStacks);
            Assert.False(JsonSerializer.Deserialize<AppSettings>("{\"ShowRawJpegStacks\":false}")!.ShowRawJpegStacks);
        }

        [Fact]
        public void WithTheLocalSwitchOff_EveryFileKeepsItsOwnTileAndNoLinkRemains()
        {
            var photos = new[]
            {
                new PhotoItem { FilePath = "/shoot/IMG_1.CR3", FileName = "IMG_1.CR3", Format = "CR3" },
                new PhotoItem { FilePath = "/shoot/IMG_1.JPG", FileName = "IMG_1.JPG", Format = "JPG" },
            };
            RawJpegStackFold.Apply(photos, RawJpegStackFold.ShouldFold(true, true, false));
            Assert.NotNull(photos[0].StackCompanion);

            var tiles = RawJpegStackFold.Apply(photos, RawJpegStackFold.ShouldFold(true, false, false));

            Assert.Equal(2, tiles.Count);
            Assert.All(photos, photo => Assert.Null(photo.StackCompanion));
            Assert.All(photos, photo => Assert.Null(photo.StackPrimary));
            Assert.Equal(new[] { "CR3", "JPG" }, photos.Select(photo => photo.FormatBadge));
        }
    }
}
