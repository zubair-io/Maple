// EditSession+Unedited.swift — where each tool reads as unedited. One
// answer for the edited counts, the modified dots and per-tool reset.

import Foundation

extension EditSession {
  /// The display value at which `tool` reads as unedited. White balance
  /// rests at the photo's as-shot pair, which is what a fresh open seeds
  /// and what Reset All restores; every other tool at its canonical default.
  public func neutralDisplayValue(for tool: Tool) -> Double {
    guard let cct = asShotCCT, let tint = asShotTint else {
      return ToolValueMapping.defaultDisplayValue(for: tool)
    }
    switch tool {
    case .temp: return cct
    case .tint: return tint
    default: return ToolValueMapping.defaultDisplayValue(for: tool)
    }
  }

  /// Whether `tool` carries an edit in the current model.
  public func hasEdits(_ tool: Tool) -> Bool {
    switch tool {
    case .crop: return !model.crop.isIdentity
    case .filmLook: return !model.filmLook.isEmpty
    case .mask: return !model.localAdjustments.isEmpty
    case .heal: return !model.retouchSpots.isEmpty
    default: break
    }
    guard tool.isWired else { return false }
    let subs = tool.subParams
    if !subs.isEmpty {
      return subs.contains { abs(model[keyPath: $0.keyPath] - $0.defaultDisplayValue) > 1e-6 }
    }
    guard ToolValueMapping.displayRange(for: tool) != nil else { return false }
    let value = ToolValueMapping.currentDisplayValue(model, tool: tool)
    return abs(value - neutralDisplayValue(for: tool)) > 1e-6
  }

  /// Whether any tool in `group` carries an edit.
  public func hasEdits(in group: ToolGroup) -> Bool {
    hasEdits(among: Tool.tools(in: group))
  }

  public func hasEdits(among tools: [Tool]) -> Bool {
    tools.contains { hasEdits($0) }
  }

  /// How many tools in `group` carry an edit.
  public func editedToolCount(in group: ToolGroup) -> Int {
    Tool.tools(in: group).filter { hasEdits($0) }.count
  }

  /// White balance moved back onto the as-shot pair by a slider is As Shot
  /// again, not a manual pick that happens to share its numbers.
  func withAsShotProvenance(_ candidate: AdjustmentModel) -> AdjustmentModel {
    guard let cct = asShotCCT, let tint = asShotTint, candidate.wbSource == .manual,
      candidate.partialWhiteBalance == nil,
      candidate.temperature == cct, candidate.tint == tint
    else { return candidate }
    var restored = candidate
    restored.wbSource = .asShot
    restored.whiteBalancePreset = .custom
    return restored
  }
}
