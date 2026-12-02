// SPDX-License-Identifier: GPL-2.0-or-later
#![allow(missing_docs)]

use sidewinder_core::{DefError, Side, Transport};
use sidewinder_devices::{BUILTIN_SOURCES, LoadError, builtin, find_by_usb, parse};

const V4_PRO_75: &str = include_str!("../data/razer-blackwidow-v4-pro-75.toml");
const HUNTSMAN_ELITE: &str = include_str!("../data/razer-huntsman-elite.toml");

#[test]
fn every_builtin_definition_loads() {
    for text in BUILTIN_SOURCES {
        parse(text).expect("built-in definition must be valid");
    }
    assert!(!builtin().is_empty());
}

#[test]
fn v4_pro_75_matrix_matches_the_live_openrgb_dump() {
    // Fixture: names read from a running OpenRGB SDK server on the real
    // keyboard. Gap cells are empty strings. Order is the wire-protocol order.
    let expected: Vec<String> =
        serde_json::from_str(include_str!("fixtures/blackwidow-v4-pro-75-sdk-leds.json")).unwrap();
    let def = parse(V4_PRO_75).unwrap();
    let table: Vec<&str> = def
        .led_table()
        .into_iter()
        .map(|cell| cell.unwrap_or(""))
        .collect();
    assert_eq!(table.len(), 108);
    assert_eq!(table, expected);
}

#[test]
fn v4_pro_75_has_nine_underglow_leds_per_side() {
    let def = parse(V4_PRO_75).unwrap();
    for side in [Side::Left, Side::Right] {
        let mut indices: Vec<u8> = def
            .underglow
            .iter()
            .filter(|led| led.side == side)
            .map(|led| led.index)
            .collect();
        indices.sort_unstable();
        assert_eq!(indices, (0..9).collect::<Vec<u8>>(), "{side:?}");
    }
}

#[test]
fn v4_pro_75_rows_span_the_standard_75_percent_width() {
    let def = parse(V4_PRO_75).unwrap();
    let widths: Vec<f32> = def
        .rows
        .iter()
        .map(|row| row.keys.iter().map(|key| key.w).sum())
        .collect();
    // Row 0 stops at F12; the top-right area is not keys. Rows 1..=5 are 16u.
    assert_eq!(widths[0], 13.0);
    for (row, width) in widths.iter().enumerate().skip(1) {
        assert_eq!(*width, 16.0, "row {row}");
    }
    assert_eq!(def.layout_extent(), (16.0, 6.0));
}

#[test]
fn right_hand_column_is_one_physical_column() {
    // Delete, Page Up, Page Down and Insert share a matrix column and the same
    // x, in rows 1..=4. (The old React UI had them one row too high.)
    let def = parse(V4_PRO_75).unwrap();
    let column: Vec<(u8, f32)> = def
        .key_rects()
        .filter(|rect| matches!(rect.key.label.as_str(), "Del" | "PgUp" | "PgDn" | "Ins"))
        .map(|rect| (rect.row, rect.x))
        .collect();
    assert_eq!(column, vec![(1, 15.0), (2, 15.0), (3, 15.0), (4, 15.0)]);
}

#[test]
fn both_usb_ids_resolve_to_the_same_model() {
    let (wired, wired_id) = find_by_usb(0x1532, 0x02B3).unwrap();
    let (wireless, wireless_id) = find_by_usb(0x1532, 0x02B4).unwrap();
    assert_eq!(wired.id, wireless.id);
    assert_eq!(wired_id.transport, Transport::Wired);
    assert_eq!(wireless_id.transport, Transport::Wireless);
    assert!(find_by_usb(0x1532, 0x0001).is_none());
}

#[test]
fn oled_display_is_recorded_for_later() {
    let def = parse(V4_PRO_75).unwrap();
    let oled = def.displays.iter().find(|d| d.id == "oled").unwrap();
    assert_eq!((oled.width, oled.height, oled.bpp), (232, 64, 4));
}

fn with_replaced(from: &str, to: &str) -> String {
    assert!(
        V4_PRO_75.contains(from),
        "test needs `{from}` to exist in the definition"
    );
    V4_PRO_75.replacen(from, to, 1)
}

fn invalid(text: &str) -> DefError {
    match parse(text) {
        Err(LoadError::Invalid { source, .. }) => source,
        other => panic!("expected an Invalid error, got {other:?}"),
    }
}

#[test]
fn rejects_two_leds_in_one_cell() {
    // Move F1 onto Escape's cell.
    let text = with_replaced(r#"{ label = "F1", col = 2,"#, r#"{ label = "F1", col = 1,"#);
    assert!(matches!(
        invalid(&text),
        DefError::CellCollision { row: 0, col: 1, .. }
    ));
}

#[test]
fn rejects_a_key_outside_the_matrix() {
    let text = with_replaced(
        r#"{ label = "F1", col = 2,"#,
        r#"{ label = "F1", col = 18,"#,
    );
    assert!(matches!(
        invalid(&text),
        DefError::OutOfMatrix {
            row: 0,
            col: 18,
            ..
        }
    ));
}

#[test]
fn rejects_a_repeated_led_name() {
    let text = with_replaced(r#"openrgb = "Key: F2""#, r#"openrgb = "Key: F1""#);
    assert_eq!(invalid(&text), DefError::DuplicateLed("Key: F1".into()));
}

#[test]
fn rejects_more_key_rows_than_the_matrix_has() {
    let text = with_replaced("rows = 6\ncols = 18", "rows = 5\ncols = 18");
    assert_eq!(
        invalid(&text),
        DefError::RowCount {
            expected: 5,
            found: 6
        }
    );
}

#[test]
fn rejects_a_negative_gap() {
    let text = with_replaced(
        r#"{ label = "F2", col = 3, w = 1,"#,
        r#"{ label = "F2", col = 3, w = 1, gap = -0.5,"#,
    );
    assert_eq!(invalid(&text), DefError::BadGap("F2".into()));
}

#[test]
fn rejects_unknown_fields() {
    let text = with_replaced(
        r#"vendor = "razer""#,
        "vendor = \"razer\"\ncolour = \"red\"",
    );
    assert!(matches!(parse(&text), Err(LoadError::Parse(_))));
}

#[test]
fn presence_is_read_from_the_usb_device_list() {
    let device = &sidewinder_devices::builtin()[0];
    let dir = std::env::temp_dir().join(format!("sw-usb-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let add = |name: &str, vid: &str, pid: &str| {
        let d = dir.join(name);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("idVendor"), format!("{vid}\n")).unwrap();
        std::fs::write(d.join("idProduct"), format!("{pid}\n")).unwrap();
    };
    assert!(
        !sidewinder_devices::is_connected(device, &dir),
        "no list, no keyboard"
    );
    add("1-1", "1532", "0f62"); // another Razer device
    add("1-2", "046d", "02b3"); // right product id, wrong vendor
    assert!(!sidewinder_devices::is_connected(device, &dir));
    add("1-3", "1532", "02b3");
    assert!(sidewinder_devices::is_connected(device, &dir));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn huntsman_elite_keyboard_zone_matches_openrgbs_layout() {
    // Fixture: the keyboard zone computed with OpenRGB's own layout code (the
    // same method reproduces the V4 Pro 75% dump), 6 x 22, gaps as "".
    let expected: Vec<String> = serde_json::from_str(include_str!(
        "fixtures/huntsman-elite-openrgb-keyboard-zone.json"
    ))
    .unwrap();
    let def = parse(HUNTSMAN_ELITE).unwrap();
    let table: Vec<&str> = def
        .led_table()
        .into_iter()
        .map(|cell| cell.unwrap_or(""))
        .collect();
    // OpenRGB lists the 3 x 22 underglow zone after the keyboard zone, and the
    // frame must cover it: 198 cells, the last 66 not keys.
    assert_eq!(table.len(), 198);
    assert_eq!(table[..132], expected[..]);
    assert!(table[132..].iter().all(|name| name.is_empty()));
}

#[test]
fn huntsman_elite_blocks_line_up_like_a_full_size_board() {
    let def = parse(HUNTSMAN_ELITE).unwrap();
    // Every row of the main block is 15u, then the navigation block, then the
    // number pad, 23u in all with the 0.5u gaps; the pad starts at 19u.
    assert_eq!(def.layout_extent(), (23.0, 6.0));
    let x = |label: &str, row: u8| {
        def.key_rects()
            .find(|rect| rect.row == row && rect.key.label == label)
            .map(|rect| rect.x)
            .unwrap()
    };
    assert_eq!(x("Num", 1), 19.0);
    assert_eq!(x("7", 2), 19.0);
    assert_eq!(x("4", 3), 19.0);
    assert_eq!(x("1", 4), 19.0);
    assert_eq!(x("0", 5), 19.0);
    assert_eq!(x("Prev", 0), 19.0);
    // Up sits over Down.
    assert_eq!(x("Up", 4), x("Down", 5));
    assert_eq!(x("Ins", 1), x("Left", 5));
}

#[test]
fn each_usb_id_picks_its_own_keyboard() {
    let (v4, _) = find_by_usb(0x1532, 0x02B3).unwrap();
    let (elite, id) = find_by_usb(0x1532, 0x0226).unwrap();
    assert_eq!(elite.id, "razer-huntsman-elite");
    assert_eq!(id.transport, Transport::Wired);
    assert_ne!(v4.id, elite.id);
}

#[test]
fn detect_follows_the_keyboard_on_the_bus() {
    let dir = std::env::temp_dir().join(format!("sw-detect-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(
        sidewinder_devices::detect(&dir).id,
        builtin()[0].id,
        "nothing attached: the first definition"
    );
    let plug = |name: &str, pid: &str| {
        let d = dir.join(name);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("idVendor"), "1532\n").unwrap();
        std::fs::write(d.join("idProduct"), format!("{pid}\n")).unwrap();
    };
    plug("1-1", "0226");
    assert_eq!(sidewinder_devices::detect(&dir).id, "razer-huntsman-elite");
    std::fs::remove_dir_all(&dir).unwrap();
}
