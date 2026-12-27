import Foundation

/// What a photo's file and its edits look like on disk, to tell whether either
/// has changed. It blocks on the disk, so call it through `FileReads`.
public enum FileState {
  public static func of(_ url: URL) -> String { LocalDerivativeSourceStamp.signature(for: url) }
}
