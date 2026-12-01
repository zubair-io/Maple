// MuiFilmstripTile.swift — Maple UI Molecules-L2 (unified-component-
// catalog.md §3). One filmstrip thumbnail: a placeholder fill, the image
// over it when there is one, and an inset stroke on the active tile.

import SwiftUI

public struct MuiFilmstripTileShape: Sendable {
  let size: CGSize
  let cornerRadius: CGFloat
  let fill: Color
  let strokeWidth: CGFloat
  /// The image fades in when it arrives.
  let fadesIn: Bool

  /// The 44 pt square of the horizontal row.
  public static let row = MuiFilmstripTileShape(
    size: CGSize(width: 44, height: 44), cornerRadius: 2, fill: MuiTokens.surfaceAlt,
    strokeWidth: 1.5, fadesIn: true)

  /// The landscape tile of the vertical rail.
  public static func rail(size: CGSize, fill: Color) -> MuiFilmstripTileShape {
    MuiFilmstripTileShape(size: size, cornerRadius: 5, fill: fill, strokeWidth: 2, fadesIn: false)
  }
}

public struct MuiFilmstripTile<Content: View>: View {
  let isActive: Bool
  let shape: MuiFilmstripTileShape
  let content: Content

  public init(isActive: Bool, shape: MuiFilmstripTileShape, @ViewBuilder content: () -> Content) {
    self.isActive = isActive
    self.shape = shape
    self.content = content()
  }

  public var body: some View {
    ZStack {
      RoundedRectangle(cornerRadius: shape.cornerRadius)
        .fill(shape.fill)

      content

      if isActive {
        RoundedRectangle(cornerRadius: shape.cornerRadius)
          .strokeBorder(MuiTokens.primary, lineWidth: shape.strokeWidth)
      }
    }
    .frame(width: shape.size.width, height: shape.size.height)
    // Clip the fill-scaled thumbnail to the rounded tile so it doesn't
    // bleed past the tile's edges.
    .clipShape(RoundedRectangle(cornerRadius: shape.cornerRadius))
  }
}

/// A decoded thumbnail, scaled to fill its tile.
public struct MuiFilmstripTileImage: View {
  let image: CGImage?
  let fadesIn: Bool

  public var body: some View {
    if let image {
      if fadesIn {
        filled(image).transition(.opacity)
      } else {
        filled(image)
      }
    }
  }

  private func filled(_ image: CGImage) -> some View {
    Image(decorative: image, scale: 1)
      .resizable()
      .aspectRatio(contentMode: .fill)
  }
}

extension MuiFilmstripTile where Content == MuiFilmstripTileImage {
  /// A tile for a host that decodes its own thumbnails.
  public init(image: CGImage?, isActive: Bool, shape: MuiFilmstripTileShape) {
    self.init(isActive: isActive, shape: shape) {
      MuiFilmstripTileImage(image: image, fadesIn: shape.fadesIn)
    }
  }
}
