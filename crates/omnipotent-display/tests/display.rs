use omnipotent_display::{
    Activity, BYTES, Display, Edition, HEIGHT, Icon, STRIDE, Screen, WIDTH, waveshare::Panel,
};

const YELLOW: Edition = Edition::BlackYellow;
const RED: Edition = Edition::RedWhite;
const ACCESS: Screen<'static> = Screen {
    battery: Some(76),
    used: Some(62),
    ..Screen::new(Icon::Radio, "ACCESS POINT", "ON AIR", "Wi-Fi online")
};

#[test]
fn replay_matches_complete_frames_and_noop_is_empty() {
    let mut display = Display::new();
    let mut replay = [0xff; BYTES];
    for icon in [
        Icon::Moon,
        Icon::Radio,
        Icon::Books,
        Icon::Mail,
        Icon::Sun,
        Icon::Battery,
    ] {
        for edition in [YELLOW, RED] {
            for battery in [
                None,
                Some(0),
                Some(1),
                Some(9),
                Some(10),
                Some(99),
                Some(100),
            ] {
                let screen = Screen {
                    icon: Some(icon),
                    battery,
                    ..ACCESS
                };
                display.render(&screen, edition);
                for r in display.regions() {
                    assert!(r.width > 0 && r.height > 0);
                    assert!(usize::from(r.x + r.width) <= STRIDE);
                    for y in r.y..r.y + r.height {
                        let start = y as usize * STRIDE + r.x as usize;
                        let span = start..start + r.width as usize;
                        replay[span.clone()].copy_from_slice(&display.pixels()[span]);
                    }
                }
                let mut reference = Display::new();
                reference.render(&screen, edition);
                assert_eq!(&replay, reference.pixels());
                display.commit();
                assert!(display.render(&screen, edition).is_empty());
            }
        }
    }
}

#[test]
fn local_change_and_interrupted_transfer() {
    let mut display = Display::new();
    display.render(&ACCESS, YELLOW);
    display.commit();
    let low = Screen {
        battery: Some(75),
        ..ACCESS
    };
    let update = display.render(&low, YELLOW);
    assert!(update.len() > 1);
    assert!(update.iter().all(|r| r.y >= 96 && r.x + r.width <= 37));
    let retry = display.render(&low, YELLOW);
    assert_eq!(retry.len(), 1);
    assert_eq!(retry[0].width as usize * retry[0].height as usize, BYTES);
    display.commit();
    display.invalidate();
    assert!(!display.render(&low, YELLOW).is_empty());
}

#[test]
fn panel_native_order_and_refresh_handshake() {
    let mut display = Display::new();
    let mut panel = Panel::new();
    for edition in [YELLOW, RED] {
        display.render(&ACCESS, edition);
        let [(cmd, bytes), refresh] = panel.prepare(&ACCESS, edition).unwrap();
        assert_eq!(cmd, 0x10);
        assert_eq!(refresh, (0x12, &[0][..]));
        assert_eq!(bytes.len(), BYTES);
        for (index, &byte) in bytes.iter().enumerate() {
            for j in 0..4 {
                let x = WIDTH - 1 - (index * 4 + j) / HEIGHT;
                let y = (index * 4 + j) % HEIGHT;
                let pigment = (display.pixels()[y * STRIDE + x / 4] >> (6 - x % 4 * 2)) & 3;
                assert_eq!((byte >> (6 - j * 2)) & 3, [1, 0, 2, 3][pigment as usize]);
            }
        }
        assert!(panel.prepare(&ACCESS, edition).is_some());
        panel.commit();
        assert!(panel.prepare(&ACCESS, edition).is_none());
    }
}

#[test]
fn live_signals_stay_in_the_right_column_and_text_is_monochrome() {
    let mut display = Display::new();
    for activity in [
        Activity::Starting,
        Activity::Ready,
        Activity::Transfer,
        Activity::Installed,
        Activity::Interrupted,
        Activity::Search,
        Activity::Reading,
        Activity::Unavailable,
    ] {
        let screen = Screen {
            footer: "Battery / Local only",
            used: Some(51),
            ..Screen::new(
                Icon::Live(activity),
                "Device",
                "A long title that must stop before the signal",
                "Test — ñ 水",
            )
        };
        for edition in [YELLOW, RED] {
            display.render(&screen, edition);
            let mut accent = false;
            let mut text = false;
            for row in display.pixels().chunks_exact(STRIDE) {
                for x in 0..WIDTH {
                    let pixel = (row[x / 4] >> (6 - x % 4 * 2)) & 3;
                    if x < 180 {
                        assert!(pixel <= 1);
                        text |= pixel == 1;
                    } else {
                        accent |= pixel == if edition == RED { 3 } else { 2 };
                    }
                }
            }
            assert!(text && accent);
            display.commit();
            assert!(display.render(&screen, edition).is_empty());
        }
    }
}

#[test]
fn memory_budget() {
    assert!(core::mem::size_of::<Display>() + STRIDE < 10 * 1024);
    assert!(core::mem::size_of::<Panel>() + STRIDE < 10 * 1024);
}
