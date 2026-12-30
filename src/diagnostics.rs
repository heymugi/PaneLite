use crate::{canvas::*, device, editor::Editor, engine::*, protocol::*, skins::*, stats::*};
use anyhow::{Result, ensure};
use std::{
    fs,
    io::Write,
    path::Path,
    sync::{Arc, Mutex},
    thread,
    time::{Duration as D, Instant},
};
use windows_sys::Win32::System::{ProcessStatus::*, Threading::*};
fn optional_gpu(out: &mut fs::File) -> Result<Option<Nvidia>> {
    report_gpu(out, Nvidia::open())
}
fn report_gpu(out: &mut impl Write, result: Result<Nvidia>) -> Result<Option<Nvidia>> {
    match result {
        Ok(gpu) => Ok(Some(gpu)),
        Err(err) => {
            writeln!(out, "NVML 不可用，GPU 专项读数留空。{err}")?;
            Ok(None)
        }
    }
}
#[test]
fn no_nvml_is_reported_without_blocking_diagnostics() -> Result<()> {
    let mut report = vec![];
    let gpu = report_gpu(&mut report, Err(anyhow::anyhow!("missing library")))?;
    assert!(gpu.is_none());
    assert!(String::from_utf8(report)?.contains("missing library"));
    Ok(())
}
fn sample(out: &mut fs::File) -> Result<Stats> {
    let mut sys = System::default();
    sys.read();
    let card = optional_gpu(out)?;
    thread::sleep(D::from_millis(420));
    let mut s = sys.read();
    if let Some(card) = card {
        s.set_gpu(card.read());
    }
    s.cooling = crate::external::read(true);
    s.apply_hwinfo_fallback();
    Ok(s)
}
fn preview(path: &Path, out: &mut fs::File) -> Result<()> {
    let mut history = crate::panorama::History::default();
    let mut sys = System::default();
    let gpu = optional_gpu(out)?;
    sys.read();
    let mut s = Stats::default();
    let start = Instant::now();
    for i in 1..=32 {
        thread::sleep(D::from_secs(i).saturating_sub(start.elapsed()));
        s = sys.read();
        if let Some(gpu) = &gpu {
            s.set_gpu(gpu.read());
        }
        history.append(s);
        writeln!(out, "第 {i} 秒  CPU {:?}%  GPU {:?}%", s.cpu, s.gpu)?;
    }
    s.cooling = crate::external::read(true);
    s.apply_hwinfo_fallback();
    let t = Time::now();
    writeln!(out, "本机采样 {s:?} {t:?}")?;
    let mut e = Editor::new();
    e.view = crate::editor::View::Gallery;
    for &(id, name) in &THEMES {
        let mut r = Renderer::new(Theme {
            id,
            art: None,
            desk: Default::default(),
            light: 100,
        });
        let mut b = Canvas::frame(0);
        r.history = history;
        r.render(&mut b, s, t);
        b.save(path.join(format!("{name}.png")))?;
        if id == crate::panorama::FIRST {
            let mut z = e.hub.get();
            z.stats = s;
            z.preview = Some(b);
            z.history = history;
        }
    }
    e.paint();
    e.canvas.as_ref().unwrap().save(path.join("桌面端.png"))?;
    Ok(())
}
fn process() -> Result<(f64, f64, f64)> {
    unsafe {
        let mut t = std::mem::zeroed();
        let mut x = t;
        let mut k = t;
        let mut u = t;
        let p = GetCurrentProcess();
        ensure!(
            GetProcessTimes(p, &mut t, &mut x, &mut k, &mut u) != 0,
            "读取 CPU 失败"
        );
        let mut m: PROCESS_MEMORY_COUNTERS_EX = std::mem::zeroed();
        ensure!(
            K32GetProcessMemoryInfo(
                p,
                (&mut m as *mut PROCESS_MEMORY_COUNTERS_EX).cast(),
                size_of_val(&m) as u32
            ) != 0,
            "读取内存失败"
        );
        Ok((
            (ticks(k) + ticks(u)) as f64 / 1e7,
            m.WorkingSetSize as f64 / 1048576.,
            m.PrivateUsage as f64 / 1048576.,
        ))
    }
}
fn cycles() -> Result<u64> {
    let mut n = 0;
    unsafe {
        ensure!(
            windows_sys::Win32::System::WindowsProgramming::QueryProcessCycleTime(
                GetCurrentProcess(),
                &mut n
            ) != 0,
            "读取进程周期失败"
        );
    }
    Ok(n)
}
fn measured(out: &mut fs::File, blocked: bool, motion: bool) -> Result<()> {
    let h = Hub::new(
        Theme {
            id: crate::panorama::FIRST,
            light: 100,
            ..Theme::default()
        },
        false,
    );
    h.change(|s| s.motion = motion);
    writeln!(
        out,
        "一屏总览 · 1 秒采样 · 动效 {} · 不启动管理员助手",
        if motion { "开" } else { "关" }
    )?;
    let m = Arc::new(Mutex::new(Measurements {
        blocked,
        ..Measurements::default()
    }));
    let jobs = h.start(Some(m.clone()));
    h.change(|s| s.switch(true));
    let timeout = Instant::now() + D::from_secs(5);
    while h.get().sent == 0 && Instant::now() < timeout {
        thread::sleep(D::from_millis(15));
    }
    ensure!(h.get().sent > 0, "模拟首帧超时");
    let t = Instant::now();
    let (cpu, mut ws, mut private) = process()?;
    let start_cycles = cycles()?;
    let mut peak = ws;
    let seconds = if blocked { 9 } else { 35 };
    for _ in 0..seconds {
        thread::sleep(D::from_secs(1));
        (_, ws, private) = process()?;
        peak = ws.max(peak);
        // 阻塞测试每秒强制产生一次新帧，排除机器空闲导致的去重。
        if blocked {
            h.change(|s| s.revision += 1);
        }
    }
    let dt = t.elapsed().as_secs_f64();
    let used = process()?.0 - cpu;
    let cycle_count = cycles()? - start_cycles;
    h.stop();
    for j in jobs {
        j.join().map_err(|_| anyhow::anyhow!("模拟线程错误"))?;
    }
    let z = m.lock().unwrap();
    let s = h.get();
    let max = z.gaps.iter().copied().fold(0., f64::max);
    writeln!(
        out,
        "无 GUI / 真实采样 / 模拟 USB / {:.2}s，单核 CPU {:.3}% ({:.2} ms)，工作集 {:.2} MiB，采样峰值 {:.2} MiB，私有 {:.2} MiB",
        dt,
        used * 100. / dt,
        used * 1000.,
        ws,
        peak,
        private
    )?;
    writeln!(
        out,
        "进程周期 {cycle_count}。GetProcessTimes 为粗粒度计数，零读数不代表零开销。"
    )?;
    writeln!(
        out,
        "绘制 {}，完整发送 {}，覆盖待发 {}，保活 {} 次，最大间隔 {:.2} ms（含重连）",
        s.drawn,
        s.sent,
        s.replaced,
        z.beats.len(),
        max
    )?;
    if blocked {
        let (begin, end) = z.stalled.ok_or_else(|| anyhow::anyhow!("未触发阻塞"))?;
        let during: Vec<_> = z
            .beats
            .iter()
            .filter(|x| **x >= begin && **x <= end)
            .collect();
        let max = during
            .windows(2)
            .map(|w| w[1].duration_since(*w[0]).as_secs_f64() * 1000.)
            .fold(0., f64::max);
        writeln!(
            out,
            "实际阻塞 {:.2} ms + 第 3 帧 ZLP 返回 -7，自动恢复 {}，阻塞中保活 {} 次，最大间隔 {:.2} ms",
            end.duration_since(begin).as_secs_f64() * 1000.,
            z.recovered,
            during.len(),
            max
        )?;
        ensure!(
            z.recovered && s.replaced > 0 && during.len() >= 8,
            "模拟阻塞恢复未达预期"
        );
    }
    ensure!(z.beats.len() > 10, "模拟保活未启动");
    Ok(())
}
fn frames(out: &mut fs::File) -> Result<()> {
    let mut s = sample(out)?;
    let t = Time::now();
    let mut buf = vec![0; LENGTH];
    let mut b = Canvas::frame(0);
    for &(id, name) in &THEMES {
        let mut r = Renderer::new(Theme {
            id,
            art: None,
            desk: Default::default(),
            light: 100,
        });
        let mut times = Vec::new();
        for i in 0..220 {
            s.cpu = Some(i % 101);
            s.gpu = Some(100 - i % 101);
            if tracks_history(id) {
                r.history.append(s);
            }
            let start = Instant::now();
            r.render(&mut b, s, t);
            pack(b.bytes(), &mut buf, false);
            std::hint::black_box(&buf);
            if i >= 20 {
                times.push(start.elapsed().as_secs_f64() * 1000.);
            }
        }
        times.sort_by(f64::total_cmp);
        writeln!(
            out,
            "{name} 绘制 + UYVY 200 帧，平均 {:.3} ms，P95 {:.3} ms，最大 {:.3} ms",
            times.iter().sum::<f64>() / 200.,
            times[189],
            times[199]
        )?;
    }
    Ok(())
}
pub fn run(cmd: &str, path: &Path) -> Result<()> {
    fs::create_dir_all(path)?;
    let mut out = fs::File::create(path.join(format!("{}.txt", cmd.trim_start_matches('-'))))?;
    let res = (|| -> Result<()> {
        match cmd {
            "--service-check" => crate::thermal::service_check(&mut out)?,
            "--resident-check" => resident_check(path, &mut out)?,
            "--sensor-test" => {
                crate::thermal::wait_ready()?;
                preview(path, &mut out)?;
                for _ in 0..3 {
                    thread::sleep(D::from_millis(1050));
                    writeln!(out, "CPU 助手 {:?}", crate::thermal::read())?;
                }
            }
            "--preview" => preview(path, &mut out)?,
            "--bench" => measured(&mut out, false, true)?,
            "--eco" => measured(&mut out, false, false)?,
            "--motion" => animation(path, &mut out)?,
            "--stress" => measured(&mut out, true, true)?,
            "--frames" => frames(&mut out)?,
            "--hwinfo-dump" => crate::external::dump_sm2(&mut out)?,
            "--identify" => {
                device::check_model()?;
                writeln!(
                    out,
                    "已通过 HID Feature 确认 MCVKC03 360×960，未初始化或写帧。"
                )?;
            }
            "--probe" => {
                writeln!(
                    out,
                    "PaneLite {} · 仅检测接口，不验证面板型号。",
                    env!("CARGO_PKG_VERSION")
                )?;
                if optional_gpu(&mut out)?.is_some() {
                    writeln!(out, "NVML 可用")?;
                }
                device::probe()?;
                writeln!(
                    out,
                    "唯一控制器，MI_00 HID 与 MI_03 libusb0 驱动及枚举通过。未申请 MI_03，未发送 HID Feature 或帧。"
                )?;
                device::idle()?;
                writeln!(out, "未发现已知冲突进程。")?;
            }
            _ => anyhow::bail!("无效参数"),
        }
        Ok(())
    })();
    if let Err(e) = &res {
        writeln!(out, "检查失败 {e}")?;
    }
    res
}

fn animation(path: &Path, out: &mut fs::File) -> Result<()> {
    use crate::motion::{FRAME_MS, Motion, SPAN_MS};
    let mut b = Canvas::frame(0);
    let mut r = Renderer::new(Theme {
        id: crate::panorama::FIRST,
        light: 100,
        art: None,
        desk: Default::default(),
    });
    let samples = [
        (14, 31, 42, 48),
        (16, 30, 43, 49),
        (53, 82, 57, 66),
        (77, 97, 68, 74),
        (36, 65, 57, 63),
        (15, 33, 43, 49),
    ];
    let data = samples.map(|(cpu, gpu, tc, tg)| Stats {
        cpu: Some(cpu),
        gpu: Some(gpu),
        cpu_temp: Some(tc),
        temp: Some(tg),
        cpu_mhz: Some(3900 + cpu * 11),
        core: Some(2220 + gpu * 6),
        cpu_w: Some(18 + cpu),
        power: Some(16 + gpu * 2),
        ram_total: Some(32558),
        ram_used: Some(20000 + cpu * 70),
        ram: Some((20000 + cpu * 70) * 100 / 32558),
        vram_total: Some(12227),
        vram_used: Some(5800 + gpu * 54),
        vram: Some((5800 + gpu * 54) * 100 / 12227),
        p_mhz: Some(4700),
        e_mhz: Some(3600),
        p_load: Some(cpu + 3),
        e_load: Some(cpu / 2),
        p_temp: Some(tc + 1),
        e_temp: Some(tc - 5),
        ram_speed: Some(3600),
        rpm: Some(800 + gpu * 10),
        mem_busy: Some(gpu / 3),
        mem_clock: Some(13801),
        fan: Some(15 + gpu / 3),
        rx: Some(cpu * 270),
        tx: Some(gpu * 12),
        disk_read: Some(cpu * 125),
        disk_write: Some(123),
        ..Stats::default()
    });
    let _card = Nvidia::open().ok();
    // Only the labelled demo uses this synthetic lead-in. Live history always starts empty.
    for (cpu, gpu) in [
        (18, 54),
        (19, 48),
        (23, 45),
        (27, 41),
        (25, 39),
        (28, 36),
        (27, 35),
        (20, 34),
        (16, 35),
        (14, 34),
        (25, 39),
        (24, 47),
        (30, 51),
        (47, 53),
        (38, 58),
        (31, 59),
        (28, 76),
        (25, 81),
        (26, 69),
        (21, 67),
        (20, 53),
        (23, 44),
        (23, 43),
        (26, 38),
        (33, 39),
        (35, 37),
        (25, 31),
        (19, 33),
        (19, 34),
        (14, 31),
        (14, 31),
    ] {
        r.history.append(Stats {
            cpu: Some(cpu),
            gpu: Some(gpu),
            ..Stats::default()
        });
    }
    let frames = (SPAN_MS / FRAME_MS) * data.len() as u64;
    let mut e = png::Encoder::new(
        std::io::BufWriter::new(fs::File::create(path.join("动效演示-模拟负载.png"))?),
        960,
        360,
    );
    e.set_color(png::ColorType::Rgba);
    e.set_depth(png::BitDepth::Eight);
    e.set_animated(frames as u32, 0)?;
    let mut w = e.write_header()?;
    let mut count = 0;
    for (i, from) in data.iter().enumerate() {
        let to = data[(i + 1) % data.len()];
        r.history.append(to);
        for frame in 0..SPAN_MS / FRAME_MS {
            let state = Motion::at(*from, to, frame * FRAME_MS);
            let time = Time {
                hour: 18,
                minute: 24,
                second: 23 + i as u16,
                day: 30,
                month: 12,
                weekday: 3,
            };
            r.animate(&mut b, state, time);
            if i == 3 && frame == 0 {
                b.save(path.join("一屏总览-模拟负载.png"))?;
                let mut ui = Editor::new();
                {
                    let mut s = ui.hub.get();
                    s.stats = *from;
                    s.history = r.history;
                    s.preview = Some(Canvas(b.0.clone()));
                }
                ui.paint();
                ui.canvas
                    .as_ref()
                    .unwrap()
                    .save(path.join("桌面端-模拟负载.png"))?;
            }
            w.set_frame_delay(
                if frame == 0 {
                    (1000 - SPAN_MS + FRAME_MS) as u16
                } else {
                    FRAME_MS as u16
                },
                1000,
            )?;
            w.write_image_data(b.bytes())?;
            count += 1;
        }
    }
    w.finish()?;
    ensure!(count == frames, "动效帧数错误");
    writeln!(
        out,
        "模拟负载，原生渲染 960 × 360 APNG，{count} 帧，循环 6 秒。变化段 25 帧/秒，每次 360 ms。"
    )?;
    Ok(())
}

/// No window, no USB writes, and no changes to launch preferences. Exercise the
/// production state transitions using only the simulated output driver.
fn resident_check(path: &Path, out: &mut fs::File) -> Result<()> {
    use crate::{resident, thermal};
    let mut e = Editor::new();
    match resident::login_state() {
        Ok(state) => {
            e.login_state = state;
            e.login = state == resident::LoginState::Current;
            if state == resident::LoginState::OtherVkLight {
                writeln!(out, "登录项检测提示：存在旧版自启项，可在设置页一键接管。")?;
            } else if state == resident::LoginState::Conflict {
                writeln!(out, "登录项检测提示：同名登录项指向其他程序，已保留原值。")?;
            }
        }
        Err(err) => writeln!(out, "登录项检测提示：{err}")?,
    }
    e.options = resident::Options::load()?;
    e.service = thermal::installed().map_err(|n| anyhow::anyhow!("读取服务状态失败 {n}"))?;
    writeln!(
        out,
        "当前登录项 {}，自动推屏 {}，静默托盘 {}，关闭留托盘 {}，已安装温度服务 {}",
        e.login, e.options.auto_push, e.options.tray, e.options.close_to_tray, e.service
    )?;
    if e.service {
        thermal::service_check(out)?;
    }
    let data = sample(out)?;
    let mut preview = Canvas::frame(0);
    let theme = e.hub.get().theme.clone();
    Renderer::new(theme).render(&mut preview, data, Time::now());
    e.hub.change(|s| {
        s.stats = data;
        s.preview = Some(preview);
    });
    e.view = crate::editor::View::Home;
    e.paint();
    e.canvas.as_ref().unwrap().save(path.join("硬件概览.png"))?;
    e.dirty = true;
    e.view = crate::editor::View::Devices;
    e.paint();
    e.canvas.as_ref().unwrap().save(path.join("设备管理.png"))?;
    e.dirty = true;
    e.view = crate::editor::View::Gallery;
    e.paint();
    e.canvas.as_ref().unwrap().save(path.join("屏显入口.png"))?;
    e.dirty = true;
    e.ui_light = true;
    e.view = crate::editor::View::Home;
    e.paint();
    e.canvas
        .as_ref()
        .unwrap()
        .save(path.join("硬件概览-亮色.png"))?;
    e.dirty = true;
    e.view = crate::editor::View::Devices;
    e.paint();
    e.canvas
        .as_ref()
        .unwrap()
        .save(path.join("设备管理-亮色.png"))?;
    e.dirty = true;
    e.view = crate::editor::View::Gallery;
    e.paint();
    e.canvas
        .as_ref()
        .unwrap()
        .save(path.join("主题瀑布流-亮色.png"))?;
    e.ui_light = false;
    e.dirty = true;
    e.view = crate::editor::View::Resident;
    e.paint();
    e.canvas.as_ref().unwrap().save(path.join("常驻设置.png"))?;
    e.dirty = true;
    e.view = crate::editor::View::Temperature;
    e.paint();
    e.canvas
        .as_ref()
        .unwrap()
        .save(path.join("CPU 温度服务.png"))?;
    e.dirty = true;
    e.view = crate::editor::View::Color;
    e.paint();
    e.canvas
        .as_ref()
        .unwrap()
        .save(path.join("副屏色彩校准.png"))?;
    let h = e.hub.clone();
    e.show(false);
    let measurements = Arc::new(Mutex::new(Measurements::default()));
    let jobs = h.start(Some(measurements.clone()));
    let wait = |condition: fn(&State) -> bool| -> Result<()> {
        let limit = Instant::now() + D::from_secs(10);
        while !condition(&h.get()) {
            ensure!(Instant::now() < limit, "常驻状态转换超时");
            thread::sleep(D::from_millis(15));
        }
        Ok(())
    };
    let result = (|| -> Result<()> {
        h.reconnect(true);
        wait(|s| !s.probing)?;
        ensure!(!h.get().push && h.get().drawn == 0, "检测不应推屏或绘制");
        h.change(|s| s.switch(true));
        wait(|s| s.sent > 0 && s.last_ping.is_some())?;
        h.power(true);
        let sent = h.get().sent;
        thread::sleep(D::from_millis(500));
        ensure!(h.get().sent == sent, "休眠后仍在推送");
        h.power(false);
        wait(|s| s.last_frame.is_some() && s.last_ping.is_some())?;
        ensure!(h.get().sent > sent, "唤醒未重建会话");
        writeln!(out, "模拟推屏在休眠暂停，唤醒后新会话首帧与保活已恢复。")?;
        measurements.lock().unwrap().offline = true;
        h.change(|s| s.revision += 1);
        wait(|s| s.parked)?;
        let paused = h.get().drawn;
        thread::sleep(D::from_millis(300));
        ensure!(h.get().drawn == paused, "托盘等待重连期间不应持续绘制");
        wait(|s| s.parked && s.retries >= 4)?;
        writeln!(out, "模拟连续 4 次连接失败后仍保留推屏请求。")?;
        measurements.lock().unwrap().offline = false;
        h.reconnect(false);
        wait(|s| s.status == "正在推屏" && s.last_ping.is_some())?;
        writeln!(
            out,
            "模拟断线后进入退避，接入通知触发重连，无窗口预览开销。"
        )?;
        h.change(|s| s.switch(false));
        h.power(true);
        h.power(false);
        h.reconnect(false);
        let idle = h.get().drawn;
        let frames = h.get().sent;
        let (cpu, _, _) = process()?;
        let start = cycles()?;
        thread::sleep(D::from_secs(3));
        let (end, ws, private) = process()?;
        let s = h.get();
        ensure!(
            !s.push && s.sent == frames && s.drawn == idle && s.preview.is_none(),
            "停止状态被错误恢复"
        );
        writeln!(
            out,
            "停止推屏后模拟唤醒和接入，3 秒隐藏待机新增 0 帧，CPU 时间 {:.2} ms，进程周期 {}，工作集 {:.2} MiB，私有 {:.2} MiB。",
            (end - cpu) * 1000.,
            cycles()? - start,
            ws,
            private
        )?;
        Ok(())
    })();
    h.stop();
    for j in jobs {
        j.join().map_err(|_| anyhow::anyhow!("常驻验证线程异常"))?;
    }
    result
}
