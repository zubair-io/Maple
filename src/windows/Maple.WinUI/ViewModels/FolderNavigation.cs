using System;
using System.Collections.Generic;

namespace Maple.WinUI.ViewModels
{
    public static class FolderNavigation
    {
        public static void Synchronize(
            IEnumerable<FolderNode> folderTree, string? selectedLocalFolder, Action<FolderNode> loadLocalChildren)
        {
            foreach (var node in folderTree)
            {
                node.IsSelected = !node.IsPlaceholder && string.Equals(
                    node.Path, selectedLocalFolder, StringComparison.OrdinalIgnoreCase);
                if (!node.IsPlaceholder && selectedLocalFolder != null &&
                    selectedLocalFolder.StartsWith(node.Path.TrimEnd('\\', '/') + "\\", StringComparison.OrdinalIgnoreCase))
                {
                    node.IsExpanded = true;
                    loadLocalChildren(node);
                }
                Synchronize(node.Children, selectedLocalFolder, loadLocalChildren);
            }
        }
    }
}
