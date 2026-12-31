use super::{canvas::*, editor::*, protocol::*, skins::*, stats::*};
fn sample_flash() -> [u8; 32] {
    let mut flash = [0u8; 32];
    let s = b"\x5a\xa5\x1aMCVKC030360*0960S000000001";
    flash[..s.len()].copy_from_slice(s);
    flash
}
fn flash_reply(flash: &[u8; 32], cmd: &[u8]) -> [u8; 8] {
    assert_eq!(&cmd[..3], &[0xf5, 0, 0x1f]);
    let offset = (cmd[3] - 0xe0) as usize;
    flash[offset..offset + 8].try_into().unwrap()
}
#[test]
fn cold_sequence() {
    let flash = sample_flash();
    let panel = identify(|cmd| Ok(flash_reply(&flash, cmd))).unwrap();
    let mut trace = vec![];
    cold(panel, |cmd| {
        trace.push(cmd.to_vec());
        if cmd[0] == 0xf5 {
            let i = (cmd[3] - 0xe0) as usize;
            return Ok(flash[i..i + 8].try_into()?);
        }
        Ok([0; 8])
    })
    .unwrap();
    assert_eq!(trace.len(), 77);
    assert_eq!(trace.iter().filter(|c| c[0] == 0xf5).count(), 8);
    for (i, c) in trace[22..54].iter().enumerate() {
        assert_eq!(c, &[0xb5, 0xc0, (i * 4) as u8]);
    }
    assert_eq!(trace[68], [0xa6, 1, 1, 0x68, 3, 0xc0, 0x22, 0]);
    assert_eq!(trace[70], [0xa6, 2, 0xa0, 0, 1, 0x68, 3, 0xc0]);
    assert_eq!(trace[71], [0xb5, 0xc5, 0x57]);
    for c in trace.iter().map(|c| c.as_slice()).chain(AFTER) {
        assert_eq!(reads(c), c[0] == 181 || c[0] == 245);
    }
}
#[test]
fn wrong_panel_never_programs_timing() {
    let panel = identify(|cmd| Ok(flash_reply(&sample_flash(), cmd))).unwrap();
    let mut calls = 0;
    assert!(
        cold(panel, |_| {
            calls += 1;
            Ok([0; 8])
        })
        .is_err()
    );
    assert_eq!(calls, 13);
}
#[test]
fn preflight_filters_model_size_header_and_truncated_records() {
    for bad in [0, 2, 9, 10, 12, 14, 16, 18, 28] {
        let mut flash = sample_flash();
        flash[bad] = 0;
        let mut offsets = vec![];
        let result = identify(|cmd| {
            offsets.push(cmd[3]);
            Ok(flash_reply(&flash, cmd))
        });
        assert!(result.is_err_and(|e| e.is::<Refused>()));
        assert_eq!(offsets, [0xe0, 0xe8, 0xf0, 0xf8]);
    }
    let mut calls = 0;
    assert!(
        identify(|_| {
            calls += 1;
            anyhow::bail!("disconnected")
        })
        .is_err()
    );
    assert_eq!(calls, 1);
}
#[test]
fn different_units_work_but_cannot_replace_each_other_mid_initialization() {
    let mut flash = sample_flash();
    let first = identify(|cmd| Ok(flash_reply(&flash, cmd))).unwrap();
    flash[28] = b'2';
    let second = identify(|cmd| Ok(flash_reply(&flash, cmd))).unwrap();
    assert!(first != second);
    for pass in [1, 2] {
        let mut reads = 0;
        let result = cold(first, |cmd| {
            assert_ne!(cmd[0..2], [0xa6, 1]);
            if cmd[0] == 0xf5 {
                reads += 1;
                let record = if reads > (pass - 1) * 4 {
                    flash
                } else {
                    sample_flash()
                };
                return Ok(flash_reply(&record, cmd));
            }
            Ok([0; 8])
        });
        assert_eq!(reads, 4 * pass);
        assert!(result.is_err_and(|e| e.is::<Refused>()));
    }
}
#[test]
fn partition_and_short_write() {
    let f = vec![1; LENGTH];
    let mut sizes = vec![];
    transfer(&f, |d| {
        sizes.push(d.len());
        Ok(d.len() as i32)
    })
    .unwrap();
    assert_eq!(sizes, [vec![65536; 10], vec![35856, 0]].concat());
    let mut n = 0;
    assert!(
        transfer(&f, |_| {
            n += 1;
            Ok(600)
        })
        .is_err()
    );
    assert_eq!(n, 1);
    assert!(transfer(&f, |d| Ok(if d.is_empty() { -1 } else { d.len() as i32 })).is_err());
}
#[test]
fn wire_order_and_colors() {
    let mut f = Canvas::frame(0);
    f.rect(0, 358, 1, 2, 0xff0000);
    f.rect(959, 0, 1, 2, 0xffffff);
    let mut d = vec![0x55; LENGTH];
    pack(f.bytes(), &mut d, false);
    assert_eq!(&d[..8], &[255, 0, 0, 0, 0, 22, 131, 192]);
    assert_eq!(&d[8..16], &[90, 82, 240, 82, 128, 16, 128, 16]);
    assert_eq!(&d[LENGTH - 8..], &[255, 192, 0, 0, 0, 0, 0, 0]);
    pack(f.bytes(), &mut d, true);
    assert_eq!(&d[8..12], &[128, 235, 128, 235]);
    assert_eq!(&d[LENGTH - 12..LENGTH - 8], &[90, 82, 240, 82]);
    let mut full = vec![0; LENGTH];
    pack_calibrated(
        f.bytes(),
        &mut full,
        true,
        crate::color::ColorProfile {
            full_range: true,
            ..Default::default()
        },
    );
    assert_eq!(&full[8..12], &[128, 255, 128, 255]);
    let mut warm = vec![0; LENGTH];
    pack_calibrated(f.bytes(), &mut warm, true, crate::color::PRESETS[1].1);
    assert_ne!(&warm[8..12], &d[8..12]);
}
#[test]
fn idle_worker_should_not_render() {
    use std::{
        sync::{Arc, Mutex},
        thread,
        time::Duration,
    };
    let h = super::engine::Hub::new(Theme::default(), false);
    let jobs = h.start(Some(Arc::new(Mutex::new(
        super::engine::Measurements::default(),
    ))));
    thread::sleep(Duration::from_millis(100));
    h.stop();
    for j in jobs {
        j.join().unwrap();
    }
    assert_eq!(h.get().drawn, 0);
    assert_eq!(h.get().sent, 0);
}
#[test]
fn controls_and_render_boundaries() {
    let mut e = Editor::new();
    for view in [
        View::Home,
        View::Devices,
        View::Gallery,
        View::Resident,
        View::Temperature,
        View::Color,
    ] {
        e.view = view;
        for (a, x, y, w, h) in e.buttons() {
            assert_eq!(e.action_at(x + w / 2, y + h / 2), Some(a));
        }
        assert_eq!(e.action_at(80, 100), None);
    }
    let mut b = Canvas::frame(0);
    for (id, _) in variants() {
        let r = Renderer::new(Theme {
            id,
            light: 100,
            art: None,
            desk: Default::default(),
            mode: Mode::Auto,
        });
        for s in [
            Stats::default(),
            Stats {
                cpu: Some(100),
                gpu: Some(100),
                temp: Some(124),
                vram: Some(100),
                ram: Some(100),
                power: Some(450),
                core: Some(3100),
                cpu_temp: Some(100),
                cpu_w: Some(210),
                mem_clock: Some(14001),
                vram_total: Some(12288),
                vram_used: Some(12288),
                ..Stats::default()
            },
        ] {
            r.render(&mut b, s, Time::now());
            assert_eq!(b.bytes().len(), 960 * 360 * 4);
        }
    }
    for face in [NUM, DIN] {
        assert_eq!(
            b.text("11:11", 0, 100, 90, face, 600, 0, -1),
            b.text("00:00", 0, 100, 90, face, 600, 0, -1)
        );
    }
}

#[test]
fn motion_settles_and_preserves_missing_values() {
    use super::motion::{Motion, SPAN_MS};
    let a = Stats {
        cpu: Some(2),
        gpu: Some(100),
        temp: Some(45),
        ..Stats::default()
    };
    let b = Stats {
        cpu: Some(100),
        gpu: Some(0),
        power: Some(80),
        ..Stats::default()
    };
    let mut last = 0;
    for ms in 0..SPAN_MS {
        let s = Motion::at(a, b, ms).values();
        assert!(s.cpu.unwrap() >= last && s.cpu.unwrap() <= 100);
        last = s.cpu.unwrap();
        assert_eq!(s.temp, None);
        assert_eq!(s.power, Some(80));
    }
    assert_eq!(Motion::at(a, b, SPAN_MS).values(), b);
    assert_eq!(Motion::at(a, b, SPAN_MS + 900).values(), b);
}
#[test]
fn sensor_merge_is_lossless() {
    let mut s = Stats {
        cpu_temp: Some(40),
        cpu: Some(9),
        rx: Some(12),
        ram_used: Some(6400),
        ..Stats::default()
    };
    let orig = s;
    let gpu = Stats {
        gpu: Some(92),
        vram_used: Some(8331),
        temp: Some(69),
        core: Some(2210),
        ..Stats::default()
    };
    s.set_gpu(gpu);
    assert_eq!(s.shown(9).vram_used, gpu.vram_used);
    assert_eq!(s.shown(9).cpu_temp, orig.cpu_temp);
    assert_eq!(s.shown(0).vram_used, None);
    s.set_gpu(Stats::default());
    assert_eq!(s, orig);
}
#[test]
fn hwinfo_fallback_never_overrides_direct_sensors() {
    let mut s = Stats {
        cpu_temp: Some(55),
        temp: Some(64),
        cooling: super::external::Cooling {
            shared_data_ready: true,
            cpu: Some(71),
            cpu_w: Some(88),
            gpu_temp: Some(72),
            gpu_load: Some(65),
            gpu_power: Some(150),
            ..Default::default()
        },
        ..Stats::default()
    };
    s.apply_hwinfo_fallback();
    assert_eq!(s.cpu_temp, Some(55));
    assert_eq!(s.temp, Some(64));
    assert_eq!(s.cpu_w, Some(88));
    assert_eq!(s.gpu, Some(65));
    assert_eq!(s.power, Some(150));
}
#[test]
fn smooth_and_still_have_identical_final_pixels() {
    use super::motion::Motion;
    let start = Stats {
        cpu: Some(9),
        temp: Some(50),
        gpu: Some(70),
        ..Stats::default()
    };
    let end = Stats {
        cpu: Some(10),
        temp: Some(51),
        gpu: Some(5),
        ..Stats::default()
    };
    let r = Renderer::new(Theme {
        id: 9,
        light: 100,
        art: None,
        desk: Default::default(),
        mode: Mode::Auto,
    });
    let mut a = Canvas::frame(0);
    let mut b = Canvas::frame(0);
    r.render(&mut a, end, Time::default());
    r.animate(&mut b, Motion::at(start, end, 175), Time::default());
    assert!(a.bytes() != b.bytes());
    r.animate(&mut b, Motion::at(start, end, 360), Time::default());
    assert!(a.bytes() == b.bytes());
}
