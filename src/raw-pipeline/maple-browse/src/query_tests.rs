use crate::query::{
    facet_counts, matches, parse, prepare, with_facet, Facet, Flag, Kind, PhotoFacts,
};

fn photo(name: &str) -> PhotoFacts {
    PhotoFacts {
        name: name.into(),
        stars: 0,
        flag: Flag::None,
        label: None,
        kind: Kind::Raw,
        edited: false,
        camera: "Fujifilm X-T5".into(),
        folder: "Lisbon in March".into(),
    }
}

fn library() -> Vec<PhotoFacts> {
    vec![
        PhotoFacts {
            stars: 3,
            flag: Flag::Pick,
            label: Some("red".into()),
            kind: Kind::Pair,
            ..photo("DSCF4111.RAF")
        },
        PhotoFacts {
            stars: 4,
            edited: true,
            ..photo("DSCF4127.RAF")
        },
        PhotoFacts {
            flag: Flag::Reject,
            camera: "DJI Mavic 3 Pro".into(),
            ..photo("DJI_0621.DNG")
        },
        PhotoFacts {
            stars: 5,
            kind: Kind::Heic,
            camera: "iPhone 15 Pro".into(),
            ..photo("IMG_10189.HEIC")
        },
    ]
}

#[test]
fn facets_and_words_parse_apart() {
    let q = parse("rating:3 Flag:pick  harbour kind:raw");
    assert_eq!(q.value(Facet::Rating), Some("3"));
    assert_eq!(q.value(Facet::Flag), Some("pick"));
    assert_eq!(q.value(Facet::Kind), Some("raw"));
    assert_eq!(q.text, vec!["harbour"]);
}

#[test]
fn color_is_label_and_the_last_token_wins() {
    let q = parse("color:green label:Blue");
    assert_eq!(q.value(Facet::Label), Some("blue"));
    assert_eq!(q.facets.len(), 1);
}

#[test]
fn quoted_values_and_words_keep_their_spaces() {
    let q = parse(r#"camera:"Mavic 3" "in march""#);
    assert_eq!(q.value(Facet::Camera), Some("mavic 3"));
    assert_eq!(q.written, vec![(Facet::Camera, "Mavic 3".to_string())]);
    assert_eq!(q.text, vec!["in march"]);
}

#[test]
fn unknown_keys_and_empty_values_are_words() {
    let q = parse("iso:400 rating:");
    assert!(q.facets.is_empty());
    assert_eq!(q.text, vec!["iso:400", "rating:"]);
}

#[test]
fn an_unclosed_quote_runs_to_the_space() {
    let q = parse(r#"camera:"X-T5 pick"#);
    assert_eq!(q.value(Facet::Camera), Some("x-t5"));
    assert_eq!(q.text, vec!["pick"]);
}

#[test]
fn with_facet_replaces_appends_and_clears() {
    assert_eq!(
        with_facet("harbour color:red rating:3", Facet::Label, Some("green")),
        "harbour rating:3 label:green"
    );
    assert_eq!(
        with_facet("rating:3", Facet::Camera, Some("Mavic 3")),
        r#"rating:3 camera:"Mavic 3""#
    );
    assert_eq!(
        with_facet("rating:3 flag:pick", Facet::Rating, None),
        "flag:pick"
    );
    assert_eq!(with_facet("", Facet::Flag, Some("pick")), "flag:pick");
}

#[test]
fn rating_is_a_floor_and_none_is_unrated() {
    let photos = library();
    let prepared = prepare(&photos);
    let names = |q: &str| -> Vec<String> {
        let query = parse(q);
        photos
            .iter()
            .zip(&prepared)
            .filter(|(_, p)| matches(&query, p, None))
            .map(|(photo, _)| photo.name.clone())
            .collect()
    };
    assert_eq!(names("rating:4"), ["DSCF4127.RAF", "IMG_10189.HEIC"]);
    assert_eq!(names("rating:>=5"), ["IMG_10189.HEIC"]);
    assert_eq!(names("rating:none"), ["DJI_0621.DNG"]);
}

#[test]
fn every_facet_and_word_must_hold() {
    let photos = library();
    let prepared = prepare(&photos);
    let count = |q: &str| {
        prepared
            .iter()
            .filter(|p| matches(&parse(q), p, None))
            .count()
    };
    assert_eq!(count("kind:raw"), 3);
    assert_eq!(count("kind:pair"), 1);
    assert_eq!(count("kind:heic"), 1);
    assert_eq!(count("flag:none"), 2);
    assert_eq!(count("label:red flag:pick"), 1);
    assert_eq!(count("label:none"), 3);
    assert_eq!(count("edited:yes"), 1);
    assert_eq!(count("edited:no rating:3"), 2);
    assert_eq!(count("camera:x-t5"), 0);
    assert_eq!(count(r#"camera:"fujifilm x-t5""#), 2);
    assert_eq!(count("x-t5"), 2);
    assert_eq!(count("lisbon dscf"), 2);
    assert_eq!(count("mavic"), 1);
    assert_eq!(count("camera:z8"), 0);
}

#[test]
fn counts_use_the_rest_of_the_query() {
    let photos = library();
    let q = parse("rating:3 flag:pick");
    assert_eq!(
        facet_counts(&q, &prepare(&photos), Facet::Flag),
        [
            ("any".into(), 3),
            ("pick".into(), 1),
            ("none".into(), 2),
            ("reject".into(), 0)
        ]
    );
    assert_eq!(
        facet_counts(&q, &prepare(&photos), Facet::Rating),
        [
            ("any".into(), 1),
            ("none".into(), 0),
            ("1".into(), 1),
            ("3".into(), 1),
            ("4".into(), 0),
            ("5".into(), 0)
        ]
    );
}

#[test]
fn camera_counts_come_from_the_photos() {
    let counts = facet_counts(&parse(""), &prepare(&library()), Facet::Camera);
    assert_eq!(
        counts,
        [
            ("any".into(), 4),
            ("Fujifilm X-T5".into(), 2),
            ("DJI Mavic 3 Pro".into(), 1),
            ("iPhone 15 Pro".into(), 1)
        ]
    );
}

#[test]
fn a_quote_in_a_value_is_dropped() {
    assert_eq!(
        with_facet("", Facet::Camera, Some(r#"EOS "R""#)),
        r#"camera:"EOS R""#
    );
}
