#if os(iOS)
  import MapleLibrary
  import MapleTheme
  import SwiftUI

  /// The pinch on the phone's folder screen: photos in their own shapes step
  /// through Small, Medium and Large, the sizes More lists; plain tiles change
  /// their number of columns. An iPad has neither.
  struct PhoneGridPinch: ViewModifier {
    let vm: BrowseViewModel
    let pinch: ColumnPinch
    @Binding var storedColumns: Int
    let count: Int
    let isPhone: Bool
    @Environment(\.standardTileSize) private var standardSize
    /// The magnification the last step was taken at.
    @GestureState private var stepped: CGFloat = 1

    private static let step: CGFloat = 1.35

    func body(content: Content) -> some View {
      if isPhone {
        content
          .modifier(
            ColumnPinchScroll(
              pinch: pinch, storedColumns: $storedColumns, count: count,
              isEnabled: !vm.knowsShapes)
          )
          .simultaneousGesture(sizeGesture, including: vm.knowsShapes ? .all : .subviews)
      } else {
        content
      }
    }

    private var sizeGesture: some Gesture {
      MagnifyGesture(minimumScaleDelta: 0.05).updating($stepped) { value, last, _ in
        let change = value.magnification / last
        guard change >= Self.step || change <= 1 / Self.step else { return }
        last = value.magnification
        let size = vm.arrangement.size ?? standardSize
        let next = size.stepped(larger: change > 1)
        guard next != size else { return }
        Task {
          vm.setArrangement(vm.arrangement.sized(next))
          UISelectionFeedbackGenerator().selectionChanged()
        }
      }
    }
  }
#endif
