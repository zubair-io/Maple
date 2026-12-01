// RevealInFileManagerLogic.cs — pure argument-building behind "Show in
// Explorer" (#2658, mirrors the Apple sibling's "Reveal in Finder").
// WinUI-free so it links into Maple.WinUI.Tests via this directory's
// `Services\FileOperations\*.cs` wildcard Compile Include.
//
// Multi-select: unlike macOS's `activateFileViewerSelecting`, which takes
// an array and highlights every item in one Finder window, Explorer's
// `/select,"<path>"` command line only accepts ONE path per process launch
// — there's no batch equivalent short of the `IShellFolder`/
// `SHOpenFolderAndSelectItems` COM API, which is a lot of P/Invoke surface
// for a "reveal" convenience action. The grid reveals the FIRST photo in
// the active selection (one Explorer window, one highlighted item) rather
// than spawning one Explorer process per selected photo.
namespace Maple.WinUI.Services.FileOperations
{
    public static class RevealInFileManagerLogic
    {
        /// The `explorer.exe` command-line argument for `/select,"path"`.
        /// Double-quoted around the (trailing-separator-trimmed) raw path,
        /// with no further escaping — Windows paths can't themselves
        /// contain `"`, so there's no argument-injection surface to guard
        /// against here, and the quotes are exactly what lets `explorer
        /// .exe`'s own comma-splitting parser treat an embedded `,` (a
        /// legal filename character, e.g. `My, Photos\a.dng`) as part of
        /// the path instead of a second switch separator.
        ///
        /// Trailing separator handling (review finding): a path ending in
        /// `\` — the shape `FolderPicker` legitimately returns for a
        /// whole-drive library root like `E:\`, and something the FOLDERS
        /// tree's "Show in Explorer" item can hit directly — must NOT be
        /// quoted as-is. Win32's `CommandLineToArgvW` (what every Windows
        /// process, including `explorer.exe`, uses to split its own
        /// command line) treats a run of backslashes immediately before a
        /// `"` specially: an ODD count means the last backslash escapes
        /// the quote rather than closing the string. One trailing `\`
        /// before the closing `"` is exactly that odd case — the closing
        /// quote is swallowed as a literal character, the argument never
        /// terminates, and the rest of the command line misparses. Every
        /// non-drive-root path is trimmed and quoted (`\\nas\Share\` ->
        /// `"\\nas\Share"`, still an unambiguous absolute path once
        /// trimmed).
        ///
        /// Bare drive designator special case (second review round): naive
        /// trimming of a drive root — `E:\` -> `E:` — is wrong by the
        /// Win32 path-semantics book even though it dodges the quoting
        /// bug: `E:` alone is DRIVE-RELATIVE (it resolves against the
        /// current directory Windows is tracking for drive E, not
        /// necessarily its root), not the same thing as `E:\`. A bare
        /// drive letter + colon can never legally contain a space or a
        /// comma, though, so it needs no quoting at all — emitting it
        /// UNQUOTED with its trailing `\` intact (`/select,E:\`) keeps it
        /// an unambiguous absolute root reference, and with no closing
        /// quote in the picture there's no backslash-escapes-the-quote
        /// ambiguity to worry about either.
        public static string SelectArgument(string path)
        {
            var trimmed = path.TrimEnd('\\');
            return trimmed.Length == 2 && trimmed[1] == ':'
                ? $"/select,{trimmed}\\"
                : $"/select,\"{trimmed}\"";
        }
    }
}
