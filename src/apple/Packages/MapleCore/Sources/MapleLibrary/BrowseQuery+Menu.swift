/// The filter menu's two halves of one query (#6904): the marked choices,
/// which are the presets whose tokens the query holds, and the text, which
/// is everything else. Each half changes without touching the other.
extension BrowseQuery {
  /// The presets `query` holds; empty when All is current.
  public static func choices(in query: String) -> [GridFilter] {
    let facets = facets(in: query)
    return GridFilter.allCases.filter { filter in
      filter.token.map { facets[$0.facet.rawValue] == $0.value } ?? false
    }
  }

  /// `query` without its choices.
  public static func text(in query: String) -> String {
    choices(in: query).reduce(query) { rest, choice in
      choice.token.map { setting($0.facet, to: nil, in: rest) } ?? rest
    }
  }

  /// `query` with `filter` as its only choice, its text kept.
  public static func choosing(_ filter: GridFilter, in query: String) -> String {
    let text = text(in: query)
    return filter.token.map { setting($0.facet, to: $0.value, in: text) } ?? text
  }

  /// `query` once its text is edited from `old` to `text`, its choices kept.
  /// A facet either text names belongs to the text, so a typed `rating:4`
  /// goes when it is erased.
  public static func typing(_ text: String, over old: String, in query: String) -> String {
    let typed = facets(in: old).merging(facets(in: text)) { $1 }
    return choices(in: query).reduce(text) { rest, choice in
      guard let token = choice.token, typed[token.facet.rawValue] == nil else { return rest }
      return setting(token.facet, to: token.value, in: rest)
    }
  }

  private static func facets(in query: String) -> [String: String] {
    query.isEmpty ? [:] : run(query, over: [], withCounts: false)?.facets ?? [:]
  }
}
