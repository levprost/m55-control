use super::*;
#[test]
fn maps_only_supported_hardware_stages_to_color_properties() {
    assert_eq!(indicator_property(1), Some(0x2f));
    assert_eq!(indicator_property(3), Some(0x31));
    assert_eq!(indicator_property(5), Some(0x33));
    assert_eq!(indicator_property(0), None);
    assert_eq!(indicator_property(6), None);
}

#[test]
fn writes_hardware_indicator_presets_in_bgr_order() {
    assert_eq!(
        indicator_request(0x31, [255, 0, 0]),
        [1, 0x31, 0, 0, 0, 255]
    );
    assert_eq!(
        indicator_request(0x31, [0, 255, 0]),
        [1, 0x31, 0, 0, 255, 0]
    );
    assert_eq!(
        indicator_request(0x2f, [0, 0, 255]),
        [1, 0x2f, 0, 255, 0, 0]
    );
}

#[test]
fn reads_hardware_indicator_as_rgb_and_preserves_rollback_bytes() {
    assert_eq!(indicator_rgb([0, 0, 255]), [255, 0, 0]);
    let original = [0x56, 0x34, 0x12];
    let rgb = indicator_rgb(original);
    assert_eq!(rgb, [0x12, 0x34, 0x56]);
    assert_eq!(indicator_request(0x31, rgb)[3..], original);
}

fn mouse() -> [Reply; 64] {
    let mut data = [[0; 3]; 64];
    data[0x1e] = [3, 0, 0];
    for id in [0x1a, 0x28, 0x21, 0x22] {
        data[id] = [184, 11, 0];
    }
    data[0x31] = [0, 255, 0];
    data
}

fn reply(data: &mut [Reply; 64], packet: &[u8]) -> Result<Reply> {
    let slot = &mut data[packet[1] as usize];
    match *packet {
        [2, _] => Ok(*slot),
        [1, _, 0, lo, hi] => {
            *slot = [lo, hi, 0];
            Ok([0; 3])
        }
        [1, _, 0, b, g, r] => {
            *slot = [b, g, r];
            Ok([0; 3])
        }
        _ => panic!("unexpected HID command"),
    }
}

#[test]
fn saves_both_axes_and_color_even_if_live_dpi_already_matches() {
    let mut data = mouse();
    data[0x21] = [32, 3, 0];
    data[0x22] = [32, 3, 0];
    let mut expected = data;
    expected[0x1a] = [32, 3, 0];
    expected[0x28] = [32, 3, 0];
    expected[0x31] = [0, 0, 255];
    apply(&mut |p| reply(&mut data, p), 3, 800, [255, 0, 0]).unwrap();
    assert_eq!(data, expected);
    apply(
        &mut |p| {
            assert_eq!(p[0], 2, "unchanged settings must not be rewritten");
            reply(&mut data, p)
        },
        3,
        800,
        [255, 0, 0],
    )
    .unwrap();
}

#[test]
fn refuses_a_stale_stage_and_avoids_unverified_stage_writes() {
    let mut data = mouse();
    assert!(apply(&mut |p| reply(&mut data, p), 2, 800, [255, 0, 0]).is_err());
    assert_eq!(data, mouse());
    for stage in [4, 5] {
        let mut data = mouse();
        data[0x1e][0] = stage;
        let mut expected = data;
        expected[0x21] = [32, 3, 0];
        expected[0x22] = [32, 3, 0];
        apply(&mut |p| reply(&mut data, p), stage.into(), 800, [255, 0, 0]).unwrap();
        assert_eq!(data, expected);
    }
}

#[test]
fn restores_stage_and_live_values_after_lost_write_reply() {
    for fault in [0x1a, 0x28, 0x31, 0x21, 0x22] {
        let mut data = mouse();
        let mut lost = false;
        let result = apply(
            &mut |p| {
                let response = reply(&mut data, p)?;
                if p[..2] == [1, fault] && !lost {
                    lost = true;
                    return Err("timeout".into());
                }
                Ok(response)
            },
            3,
            800,
            [255, 0, 0],
        );
        assert!(lost && result.is_err());
        assert_eq!(data, mouse());
    }
}

#[test]
fn detects_a_silently_ignored_stage_write() {
    let mut data = mouse();
    let result = apply(
        &mut |p| {
            if p[..2] == [1, 0x28] {
                return Ok([0; 3]);
            }
            reply(&mut data, p)
        },
        3,
        800,
        [255, 0, 0],
    );
    assert!(result.is_err());
    assert_eq!(data, mouse());
}

#[test]
fn restores_old_stage_without_changing_new_live_dpi() {
    let mut data = mouse();
    let mut expected = data;
    expected[0x1e] = [2, 0, 0];
    expected[0x21] = [220, 5, 0];
    expected[0x22] = [220, 5, 0];
    let result = apply(
        &mut |p| {
            if p == [1, 0x31, 0, 0, 0, 255] {
                for id in [0x1e, 0x21, 0x22] {
                    data[id] = expected[id];
                }
            }
            reply(&mut data, p)
        },
        3,
        800,
        [255, 0, 0],
    );
    assert!(result.is_err());
    assert_eq!(data, expected);
}

#[test]
fn first_two_slots_use_distinct_properties() {
    for (stage, x, y, led) in [(1, 0x18, 0x24, 0x2f), (2, 0x19, 0x26, 0x30)] {
        let mut data = mouse();
        data[0x1e][0] = stage;
        let mut expected = data;
        expected[x] = [184, 11, 0];
        expected[y] = [184, 11, 0];
        expected[led] = [0, 255, 0];
        apply(
            &mut |p| reply(&mut data, p),
            stage.into(),
            3000,
            [0, 255, 0],
        )
        .unwrap();
        assert_eq!(data, expected);
    }
}
