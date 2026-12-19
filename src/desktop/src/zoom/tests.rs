use super::*;

#[test]
fn the_badge_reads_whole_percentages() {
    assert_eq!(percent_label(0.184), "18%");
    assert_eq!(percent_label(1.0), "100%");
}
