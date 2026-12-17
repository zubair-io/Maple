use maple_sidecar::SidecarStore;

#[test]
fn film_grain_round_trips_and_resets_on_disk() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("film.xmp");
    for id in raw_core::portra400::stocks::IDS {
        for grain in [0.0, 1.8, 2.92, 1.46] {
            let (mut store, mut doc) = SidecarStore::open_sidecar(path.clone()).unwrap();
            doc.model.film_look = id.into();
            doc.model.film_grain = grain;
            store.save(&doc).unwrap();
            let xml = std::fs::read_to_string(&path).unwrap();
            assert_eq!(xml.contains("papp:FilmGrain="), grain != 1.46);
            let (_, reopened) = SidecarStore::open_sidecar(path.clone()).unwrap();
            assert_eq!(reopened.model.film_look, id);
            assert_eq!(reopened.model.film_grain, grain);
        }
    }
}
