use omnipotent_almanac::{boston, solar};

#[test]
fn boston_solstices_match_usno_utc_days() {
    // USNO rstt/oneday for Boston 42.35389, -71.05028, tz=0, June and December 21, 2026.
    // Boston's June sunset belongs to the following UTC date, not the local day.
    for (day, rise, set) in [(20625, 548, 24), (20808, 730, 1275)] {
        let events = solar(day, 42.35389, -71.05028).unwrap();
        assert!(events.rise.unwrap().abs_diff(rise) <= 2);
        assert!(events.set.unwrap().abs_diff(set) <= 2);
    }
}

#[test]
fn polar_day_and_night_are_not_midnight_events() {
    for (latitude, above) in [(90., true), (-90., false)] {
        let sun = solar(20625, latitude, 0.).unwrap();
        assert_eq!((sun.rise, sun.set), (None, None));
        assert_eq!(sun.above_at_midnight, above);
    }
}

#[test]
fn reject_invalid_inputs() {
    for (lat, lon) in [(f64::NAN, 0.), (91., 0.), (0., -181.), (0., f64::INFINITY)] {
        assert!(solar(20625, lat, lon).is_none());
    }
    for day in [10956, 47482] {
        assert!(solar(day, 0., 0.).is_none());
        assert!(boston(day).is_none());
    }
}

#[test]
fn boston_extremes_match_noaa_predictions_within_five_minutes() {
    // NOAA CO-OPS datagetter: product=predictions, station=8443970, datum=MLLW,
    // time_zone=gmt, interval=hilo. Reference minutes, not measured water levels.
    for (day, first_high, times) in [
        (20167, false, [94, 464, 849, 1221]),  // 2025-03-20
        (20512, true, [61, 415, 798, 1186]),   // 2026-02-28
        (20625, false, [159, 535, 911, 1294]), // 2026-06-21
        (20808, true, [45, 408, 781, 1173]),   // 2026-12-21
        (21084, false, [173, 542, 904, 1276]), // 2027-09-23
    ] {
        let events = boston(day).unwrap();
        assert!(events[4].is_none());
        for (i, expected) in times.into_iter().enumerate() {
            let event = events[i].unwrap();
            assert_eq!(event.high, first_high ^ (i % 2 == 1));
            assert!(event.minute.abs_diff(expected) <= 5, "{day} {event:?}");
        }
    }
}
