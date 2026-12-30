//! 零外部依赖生成 Windows x64 COFF 资源对象（应用图标、文件版本信息与 PerMonitorV2 清单）。
use std::{env, fs, path::PathBuf};

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=Cargo.toml");
    println!("cargo:rerun-if-env-changed=VKLIGHT_FAN_STAGE");

    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows")
        || env::var("CARGO_CFG_TARGET_ARCH").as_deref() != Ok("x86_64")
    {
        return;
    }

    let out = PathBuf::from(env::var_os("OUT_DIR").expect("OUT_DIR missing"));
    let version = env::var("CARGO_PKG_VERSION").unwrap_or_else(|_| "0.0.0".into());
    let nums = parse_version(&version);
    let icon_dib = make_icon_dib_32();
    let group_icon = make_group_icon_32(icon_dib.len() as u32);
    let manifest = br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <trustInfo xmlns="urn:schemas-microsoft-com:asm.v3">
    <security>
      <requestedPrivileges>
        <requestedExecutionLevel level="asInvoker" uiAccess="false"/>
      </requestedPrivileges>
    </security>
  </trustInfo>
  <application xmlns="urn:schemas-microsoft-com:asm.v3">
    <windowsSettings>
      <dpiAware xmlns="http://schemas.microsoft.com/SMI/2005/WindowsSettings">true/pm</dpiAware>
      <dpiAwareness xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">PerMonitorV2, PerMonitor</dpiAwareness>
    </windowsSettings>
  </application>
</assembly>
"#;

    let main_ver = make_version_info(
        nums,
        &version,
        "PaneLite",
        "PaneLite - High-Performance Lightweight Display Controller",
        "PaneLite.exe",
        "panelite",
    );
    let main_obj = out.join("vklight-rsrc.obj");
    fs::write(
        &main_obj,
        build_rsrc_coff(&[
            (3, 1, &icon_dib),
            (14, 1, &group_icon),
            (16, 1, &main_ver),
            (24, 1, manifest),
        ]),
    )
    .expect("write vklight-rsrc.obj");
    println!("cargo:rustc-link-arg-bin=vklight={}", main_obj.display());

    let sensor_ver = make_version_info(
        nums,
        &version,
        "PaneLite",
        "PaneLite CPU & Fan Read-Only Sensor Helper",
        "PaneLite-Sensors.exe",
        "panelite-sensors",
    );
    let sensor_obj = out.join("vklight-sensors-rsrc.obj");
    fs::write(
        &sensor_obj,
        build_rsrc_coff(&[
            (3, 1, &icon_dib),
            (14, 1, &group_icon),
            (16, 1, &sensor_ver),
        ]),
    )
    .expect("write vklight-sensors-rsrc.obj");
    println!(
        "cargo:rustc-link-arg-bin=vklight-sensors={}",
        sensor_obj.display()
    );
}

fn parse_version(s: &str) -> [u16; 4] {
    let mut parts = s.split('.').map(|p| {
        p.split('-')
            .next()
            .unwrap_or("0")
            .parse::<u16>()
            .unwrap_or(0)
    });
    [
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
    ]
}

/// 绘制 32×32 32-bit BGRA DIB 图标（与界面内品牌微标一致：翡翠绿圆角底 + 三竖条）。
fn make_icon_dib_32() -> Vec<u8> {
    const W: i32 = 32;
    const H: i32 = 32;
    let mut out = Vec::with_capacity(40 + (W * H * 4) as usize + (H * 4) as usize);
    // BITMAPINFOHEADER (40 bytes), biHeight = 2 * H for XOR + AND masks
    out.extend_from_slice(&40u32.to_le_bytes());
    out.extend_from_slice(&W.to_le_bytes());
    out.extend_from_slice(&(H * 2).to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes()); // planes
    out.extend_from_slice(&32u16.to_le_bytes()); // bpp
    out.extend_from_slice(&0u32.to_le_bytes()); // BI_RGB
    out.extend_from_slice(&((W * H * 4) as u32).to_le_bytes());
    out.extend_from_slice(&[0u8; 16]);

    let inside_rounded = |x: f32, y: f32, rx: f32, ry: f32, rw: f32, rh: f32, r: f32| -> bool {
        if x < rx || x >= rx + rw || y < ry || y >= ry + rh {
            return false;
        }
        let cx = if x < rx + r {
            rx + r
        } else if x > rx + rw - r {
            rx + rw - r
        } else {
            return true;
        };
        let cy = if y < ry + r {
            ry + r
        } else if y > ry + rh - r {
            ry + rh - r
        } else {
            return true;
        };
        (x - cx).powi(2) + (y - cy).powi(2) <= r * r
    };

    // DIB is bottom-up
    for row in (0..H).rev() {
        for col in 0..W {
            let x = col as f32 + 0.5;
            let y = row as f32 + 0.5;
            let bg = inside_rounded(x, y, 1.0, 1.0, 30.0, 30.0, 7.5);
            let bar = inside_rounded(x, y, 7.0, 10.5, 4.2, 11.5, 1.5)
                || inside_rounded(x, y, 13.9, 7.0, 4.2, 18.0, 1.5)
                || inside_rounded(x, y, 20.8, 12.0, 4.2, 8.5, 1.5);
            let px: [u8; 4] = if !bg {
                [0, 0, 0, 0]
            } else if bar {
                [0x16, 0x13, 0x11, 255] // #111316 in BGRA
            } else {
                [0x8e, 0xcf, 0x3e, 255] // #3ecf8e in BGRA
            };
            out.extend_from_slice(&px);
        }
    }
    // 1-bpp AND mask (32 bits = 4 bytes per row, 0 = use alpha channel)
    out.extend_from_slice(&[0u8; (H * 4) as usize]);
    out
}

fn make_group_icon_32(bytes_in_res: u32) -> Vec<u8> {
    let mut out = Vec::with_capacity(20);
    out.extend_from_slice(&0u16.to_le_bytes()); // reserved
    out.extend_from_slice(&1u16.to_le_bytes()); // type = icon
    out.extend_from_slice(&1u16.to_le_bytes()); // count = 1
    out.push(32); // width
    out.push(32); // height
    out.push(0); // color count
    out.push(0); // reserved
    out.extend_from_slice(&1u16.to_le_bytes()); // planes
    out.extend_from_slice(&32u16.to_le_bytes()); // bpp
    out.extend_from_slice(&bytes_in_res.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes()); // icon resource id = 1
    out
}

fn push_utf16z(buf: &mut Vec<u8>, s: &str) {
    for u in s.encode_utf16().chain([0]) {
        buf.extend_from_slice(&u.to_le_bytes());
    }
}

fn pad4(buf: &mut Vec<u8>) {
    while !buf.len().is_multiple_of(4) {
        buf.push(0);
    }
}

fn make_block(key: &str, value_type: u16, value: &[u8], children: &[Vec<u8>]) -> Vec<u8> {
    let mut b = Vec::new();
    b.extend_from_slice(&0u16.to_le_bytes()); // wLength placeholder
    let val_len = if value_type == 1 {
        (value.len() / 2) as u16
    } else {
        value.len() as u16
    };
    b.extend_from_slice(&val_len.to_le_bytes());
    b.extend_from_slice(&value_type.to_le_bytes());
    push_utf16z(&mut b, key);
    pad4(&mut b);
    b.extend_from_slice(value);
    for child in children {
        pad4(&mut b);
        b.extend_from_slice(child);
    }
    let len = b.len() as u16;
    b[0..2].copy_from_slice(&len.to_le_bytes());
    b
}

fn make_string_entry(k: &str, v: &str) -> Vec<u8> {
    let mut val = Vec::new();
    push_utf16z(&mut val, v);
    make_block(k, 1, &val, &[])
}

fn make_version_info(
    v: [u16; 4],
    ver_str: &str,
    product: &str,
    desc: &str,
    orig_file: &str,
    internal: &str,
) -> Vec<u8> {
    let mut fixed = Vec::with_capacity(52);
    let ver_ms = ((v[0] as u32) << 16) | (v[1] as u32);
    let ver_ls = ((v[2] as u32) << 16) | (v[3] as u32);
    for w in [
        0xFEEF_04BDu32, // dwSignature
        0x0001_0000,    // dwStrucVersion
        ver_ms,         // dwFileVersionMS
        ver_ls,         // dwFileVersionLS
        ver_ms,         // dwProductVersionMS
        ver_ls,         // dwProductVersionLS
        0x0000_003F,    // dwFileFlagsMask
        0x0000_0000,    // dwFileFlags
        0x0004_0004,    // VOS_NT_WINDOWS32
        0x0000_0001,    // VFT_APP
        0x0000_0000,    // dwFileSubtype
        0x0000_0000,    // dwFileDateMS
        0x0000_0000,    // dwFileDateLS
    ] {
        fixed.extend_from_slice(&w.to_le_bytes());
    }

    let ver_full = format!("{}.{}.{}.{}", v[0], v[1], v[2], v[3]);
    let strings = vec![
        make_string_entry("ProductName", product),
        make_string_entry("FileDescription", desc),
        make_string_entry("FileVersion", &ver_full),
        make_string_entry("ProductVersion", ver_str),
        make_string_entry("OriginalFilename", orig_file),
        make_string_entry("InternalName", internal),
    ];
    let str_table = make_block("040904B0", 1, &[], &strings);
    let str_info = make_block("StringFileInfo", 1, &[], &[str_table]);

    let translation = [0x09u8, 0x04, 0xB0, 0x04]; // Lang 0x0409, CP 0x04B0 (Unicode)
    let var_entry = make_block("Translation", 0, &translation, &[]);
    let var_info = make_block("VarFileInfo", 1, &[], &[var_entry]);

    make_block("VS_VERSION_INFO", 0, &fixed, &[str_info, var_info])
}

/// 生成包含单一 `.rsrc` 节与 AMD64 ADDR32NB 重定位的 COFF 目标文件。
/// `items` 须按 `type_id` 严格升序排列，且每个 `type_id` 仅含一个条目。
fn build_rsrc_coff(items: &[(u32, u32, &[u8])]) -> Vec<u8> {
    let n = items.len();
    let dir_header = |count: u16| -> [u8; 16] {
        let mut h = [0u8; 16];
        h[14..16].copy_from_slice(&count.to_le_bytes());
        h
    };
    let root_size = 16 + n * 8;
    let name_dirs_off = root_size;
    let lang_dirs_off = name_dirs_off + n * 24;
    let data_entries_off = lang_dirs_off + n * 24;
    let payloads_off = data_entries_off + n * 16;

    let mut rsrc = Vec::new();
    // Root directory (by type_id)
    rsrc.extend_from_slice(&dir_header(n as u16));
    for (i, &(type_id, _, _)) in items.iter().enumerate() {
        rsrc.extend_from_slice(&type_id.to_le_bytes());
        let off = (name_dirs_off + i * 24) as u32 | 0x8000_0000;
        rsrc.extend_from_slice(&off.to_le_bytes());
    }
    // Name/ID directories
    for (i, &(_, res_id, _)) in items.iter().enumerate() {
        rsrc.extend_from_slice(&dir_header(1));
        rsrc.extend_from_slice(&res_id.to_le_bytes());
        let off = (lang_dirs_off + i * 24) as u32 | 0x8000_0000;
        rsrc.extend_from_slice(&off.to_le_bytes());
    }
    // Language directories (0x0409)
    for i in 0..n {
        rsrc.extend_from_slice(&dir_header(1));
        rsrc.extend_from_slice(&0x0409u32.to_le_bytes());
        let off = (data_entries_off + i * 16) as u32;
        rsrc.extend_from_slice(&off.to_le_bytes());
    }

    // Reserve data entries and collect payloads
    let mut payload_offsets = Vec::with_capacity(n);
    let mut cur = payloads_off;
    for &(_, _, data) in items {
        payload_offsets.push(cur as u32);
        cur += data.len();
        cur = (cur + 3) & !3;
    }

    let mut reloc_vaddrs = Vec::with_capacity(n);
    for (i, &(_, _, data)) in items.iter().enumerate() {
        reloc_vaddrs.push(rsrc.len() as u32);
        rsrc.extend_from_slice(&payload_offsets[i].to_le_bytes());
        rsrc.extend_from_slice(&(data.len() as u32).to_le_bytes());
        rsrc.extend_from_slice(&0u32.to_le_bytes()); // CodePage
        rsrc.extend_from_slice(&0u32.to_le_bytes()); // Reserved
    }
    for &(_, _, data) in items {
        rsrc.extend_from_slice(data);
        pad4(&mut rsrc);
    }

    let raw_ptr = 20u32 + 40u32;
    let reloc_ptr = raw_ptr + rsrc.len() as u32;
    let sym_ptr = reloc_ptr + (n * 10) as u32;

    let mut obj = Vec::with_capacity(sym_ptr as usize + 22);
    // COFF File Header (20 bytes)
    obj.extend_from_slice(&0x8664u16.to_le_bytes()); // IMAGE_FILE_MACHINE_AMD64
    obj.extend_from_slice(&1u16.to_le_bytes()); // NumberOfSections
    obj.extend_from_slice(&0u32.to_le_bytes()); // TimeDateStamp
    obj.extend_from_slice(&sym_ptr.to_le_bytes()); // PointerToSymbolTable
    obj.extend_from_slice(&1u32.to_le_bytes()); // NumberOfSymbols
    obj.extend_from_slice(&0u16.to_le_bytes()); // SizeOfOptionalHeader
    obj.extend_from_slice(&0u16.to_le_bytes()); // Characteristics

    // Section Header ".rsrc" (40 bytes)
    obj.extend_from_slice(b".rsrc\0\0\0");
    obj.extend_from_slice(&0u32.to_le_bytes()); // VirtualSize
    obj.extend_from_slice(&0u32.to_le_bytes()); // VirtualAddress
    obj.extend_from_slice(&(rsrc.len() as u32).to_le_bytes());
    obj.extend_from_slice(&raw_ptr.to_le_bytes());
    obj.extend_from_slice(&reloc_ptr.to_le_bytes());
    obj.extend_from_slice(&0u32.to_le_bytes()); // PointerToLinenumbers
    obj.extend_from_slice(&(n as u16).to_le_bytes());
    obj.extend_from_slice(&0u16.to_le_bytes()); // NumberOfLinenumbers
    obj.extend_from_slice(&0x4000_0040u32.to_le_bytes()); // INITIALIZED_DATA | MEM_READ

    // Raw section data
    obj.extend_from_slice(&rsrc);

    // Relocations (IMAGE_REL_AMD64_ADDR32NB = 3)
    for vaddr in reloc_vaddrs {
        obj.extend_from_slice(&vaddr.to_le_bytes());
        obj.extend_from_slice(&0u32.to_le_bytes()); // SymbolTableIndex = 0 (".rsrc")
        obj.extend_from_slice(&3u16.to_le_bytes()); // IMAGE_REL_AMD64_ADDR32NB
    }

    // Symbol Table: 1 entry for ".rsrc" (18 bytes)
    obj.extend_from_slice(b".rsrc\0\0\0");
    obj.extend_from_slice(&0u32.to_le_bytes()); // Value
    obj.extend_from_slice(&1i16.to_le_bytes()); // SectionNumber = 1
    obj.extend_from_slice(&0u16.to_le_bytes()); // Type
    obj.push(3); // IMAGE_SYM_CLASS_STATIC
    obj.push(0); // NumberOfAuxSymbols

    // String table size (4 bytes, empty)
    obj.extend_from_slice(&4u32.to_le_bytes());
    obj
}
