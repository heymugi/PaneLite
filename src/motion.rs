use crate::stats::{Stats, Value};
pub const FRAME_MS: u64 = 40;
pub const SPAN_MS: u64 = 360;
#[derive(Clone, Copy)]
pub struct Motion {
    pub from: Stats,
    pub to: Stats,
    pub t: f32,
}
impl Motion {
    pub fn still(s: Stats) -> Self {
        Self {
            from: s,
            to: s,
            t: 1.,
        }
    }
    pub fn at(from: Stats, to: Stats, elapsed: u64) -> Self {
        let u = (elapsed as f32 / SPAN_MS as f32).clamp(0., 1.);
        Self {
            from,
            to,
            t: u * u * (3. - 2. * u),
        }
    }
    pub fn blend(&self, a: Value, b: Value) -> f32 {
        let end = b.unwrap_or(0) as f32;
        match (a, b) {
            (Some(x), Some(_)) => x as f32 + (end - x as f32) * self.t,
            _ => end,
        }
    }
    pub fn values(&self) -> Stats {
        if self.t >= 1. {
            return self.to;
        }
        let mut data = self.to;
        macro_rules! glide{($($key:ident),*)=>{$(
   data.$key=self.to.$key.map(|_|self.blend(self.from.$key,self.to.$key).round()as u32);
  )*}}
        glide!(
            cpu, ram, gpu, temp, power, vram, core, cpu_temp, cpu_w, ia_w, p_temp, e_temp, vid,
            cpu_mhz, p_mhz, e_mhz, p_load, e_load, ram_used, commit, vram_used, mem_clock,
            mem_busy, mem_temp, fan, rpm, rpm2, encode, decode, rx, tx, disk_read, disk_write
        );
        data
    }
}
impl Stats {
    pub fn shown(self, id: usize) -> Self {
        let mut s = Self::default();
        macro_rules! show {($($key:ident),*)=>{{$(
   s.$key=self.$key;
  )*}}}
        match id {
            0 => show!(
                cpu, cpu_mhz, cpu_temp, cpu_w, p_load, e_load, p_mhz, e_mhz, gpu, temp, power,
                core, rpm, fan, mem_clock, mem_busy, ram, ram_used, ram_total, ram_speed, vram,
                vram_total, rx, tx, disk_read, disk_write
            ),
            1 | 3 => show!(
                cpu, cpu_mhz, cpu_temp, cpu_w, p_load, e_load, p_mhz, e_mhz, gpu, temp, power,
                core, rpm, fan, mem_clock, mem_busy, ram, ram_used, ram_total, ram_speed, vram,
                vram_used, vram_total, rx, tx, disk_read, disk_write
            ),
            12..=19 => show!(
                cpu, cpu_mhz, cpu_temp, cpu_w, p_load, e_load, p_mhz, e_mhz, gpu, temp, power,
                core, rpm, fan, mem_clock, mem_busy, ram, ram_used, ram_total, vram, vram_used,
                vram_total, rx, tx, disk_read, disk_write
            ),
            id if crate::panorama::active(id) => show!(
                cpu, gpu, cpu_mhz, cpu_temp, cpu_w, core, temp, power, p_mhz, e_mhz, p_load,
                e_load, p_temp, e_temp, mem_clock, mem_busy, mem_temp, rpm, fan, ram, ram_used,
                ram_total, ram_speed, vram, vram_used, vram_total, rx, tx, disk_read, disk_write
            ),
            _ => unreachable!("invalid theme"),
        }
        if matches!(id, 0 | 1 | 12..=19) {
            s.cooling.cpu_fan = self.cooling.cpu_fan;
        }
        s
    }
}

#[test]
fn cpu_fan_reaches_both_cpu_columns_without_substituting_pump_speed() {
    let mut input = Stats::default();
    input.cooling.cpu_fan = Some(1270);
    input.cooling.pump = Some(2300);
    for id in [0, 1] {
        assert_eq!(input.shown(id).cooling.cpu_rpm(), "1270 RPM");
        assert_eq!(input.shown(id).cooling.pump, None);
    }
    input.cooling.cpu_fan = Some(0);
    assert_eq!(input.shown(0).cooling.cpu_rpm(), "0 RPM");
}
