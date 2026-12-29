use omnipotent_almanac::{Model, nearest, solar, stations};
use omnipotent_format::geo::Point;

fn ticon(lat: f64, lon: f64) -> Model {
    let data = include_bytes!("../../../assets/data/tides-global.bin");
    let table = stations(data).unwrap();
    let (station, _) = nearest(&table, Point::new(lat, lon).unwrap()).unwrap();
    assert_eq!(table.columns().len(), station.harmonics.len());
    Model::at(&table, &station).unwrap()
}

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
    let model = ticon(42.35389, -71.05028);
    for day in [10956, 47482] {
        assert!(solar(day, 0., 0.).is_none());
        assert!(model.events(day).is_none());
    }
}

#[test]
fn field_notes_uses_the_selected_ticon_gauge() {
    // Regression values from the TICON-4 Field Notes fixture, UTC 2026-06-21.
    let events = ticon(42.35389, -71.05028).events(20625).unwrap();
    let times: Vec<_> = events.iter().map(|e| (e.minute, e.high)).collect();
    assert_eq!(
        times,
        [(159, false), (535, true), (909, false), (1291, true)]
    );
    let seattle = ticon(47.601944, -122.339167).events(20625).unwrap();
    assert!(seattle.iter().any(|e| e.high && e.minute == 355));
}
