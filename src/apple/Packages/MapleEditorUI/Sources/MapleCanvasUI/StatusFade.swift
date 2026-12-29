// StatusFade.swift — keeps the clock and battery readable over a bright
// photo that runs beneath them. Preview and the editor draw the same one.

import MapleUI
import SwiftUI

public struct StatusFade: View {
  @Environment(\.statusRegions) private var windowRegions

  public init() {}

  public var body: some View {
    GeometryReader { geometry in
      ZStack(alignment: .topLeading) {
        if geometry.safeAreaInsets.top > 0 { strip }
        ForEach(
          Self.belowStrip(geometry.statusRegions(window: windowRegions)), id: \.minX
        ) { region in
          let shade = region.insetBy(dx: -Self.reach / 2, dy: -Self.reach / 2)
          RoundedRectangle(cornerRadius: Self.reach)
            .fill(MuiTokens.bg.opacity(0.6))
            .frame(width: shade.width, height: shade.height)
            .blur(radius: Self.reach / 2)
            .offset(x: shade.minX, y: shade.minY)
        }
      }
    }
    .allowsHitTesting(false)
    .accessibilityHidden(true)
  }

  private static let reach: CGFloat = 24

  /// The Duo's clock and battery stand in a corner, taller than the strip.
  static func belowStrip(_ regions: [CGRect]) -> [CGRect] {
    regions.filter { $0.maxY > TransitTokens.space[1] }
  }

  private var strip: some View {
    Color.clear
      .frame(height: TransitTokens.space[1])
      .background {
        LinearGradient(
          stops: [
            .init(color: MuiTokens.bg.opacity(0.86), location: 0),
            .init(color: MuiTokens.bg.opacity(0.55), location: 0.55),
            .init(color: MuiTokens.bg.opacity(0), location: 1),
          ],
          startPoint: .top, endPoint: .bottom
        )
        .ignoresSafeArea(edges: [.top, .horizontal])
      }
  }
}
