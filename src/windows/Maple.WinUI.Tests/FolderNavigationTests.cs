using Maple.WinUI.ViewModels;
using Xunit;

namespace Maple.WinUI.Tests;

public class FolderNavigationTests
{
    [Fact]
    public void TileNavigationExpandsAncestorsAndSelectsLoadedChild()
    {
        var root = new FolderNode { Path = @"C:\Photos" };
        var child = new FolderNode { Path = @"C:\Photos\Trip" };
        var leaf = new FolderNode { Path = @"C:\Photos\Trip\Day 1" };
        root.Children.Add(child);
        child.Children.Add(leaf);
        FolderNavigation.Synchronize([root], leaf.Path, _ => { });
        Assert.True(root.IsExpanded);
        Assert.True(child.IsExpanded);
        Assert.True(leaf.IsSelected);
        Assert.False(root.IsSelected);
        Assert.False(leaf.IsExpanded);
    }

    [Fact]
    public void LazyCompletionUsesLatestTargetAndDoesNotSelectStaleFolder()
    {
        var root = new FolderNode { Path = @"C:\Photos" };
        var requested = new List<FolderNode>();
        FolderNavigation.Synchronize([root], @"C:\Photos\Old", requested.Add);
        Assert.Contains(root, requested);
        var old = new FolderNode { Path = @"C:\Photos\Old" };
        var current = new FolderNode { Path = @"C:\Photos\New" };
        root.Children.Add(old);
        root.Children.Add(current);
        FolderNavigation.Synchronize([root], current.Path, _ => { });
        Assert.False(old.IsSelected);
        Assert.True(current.IsSelected);
    }

    [Fact]
    public void LocalPathIsCaseInsensitiveButRequiresDirectoryBoundary()
    {
        var root = new FolderNode { Path = @"C:\Photos" };
        FolderNavigation.Synchronize([root], @"c:\photos2\Trip",
            _ => throw new Exception("Unrelated root expanded"));
        Assert.False(root.IsExpanded);
        FolderNavigation.Synchronize([root], @"c:\PHOTOS", _ => { });
        Assert.True(root.IsSelected);
    }

    [Fact]
    public void TimelineClearsFolderSelectionWithoutCollapsingTree()
    {
        var local = new FolderNode { IsSelected = true, IsExpanded = true };
        FolderNavigation.Synchronize([local], null, _ => { });
        Assert.False(local.IsSelected);
        Assert.True(local.IsExpanded);
    }
}
