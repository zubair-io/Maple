extension FilmCatalog {
    /// The same display names with separate versioned sidecar IDs.
    public static let simulations: [FilmLookEntry] = zip(featuredIDs, simulationIDs).compactMap { pair in
        guard let look = all.first(where: { $0.id == pair.0 }) else { return nil }
        return FilmLookEntry(id: pair.1, name: look.name, category: look.category)
    }
}
