//! Icon file and program details (name, version) for the finished .exe, without extra build tools.
use crate::draw::{app_icon, wide};
use std::path::Path;
use windows_sys::Win32::Foundation::GetLastError;
use windows_sys::Win32::System::LibraryLoader::{BeginUpdateResourceW, EndUpdateResourceW, UpdateResourceW};

/// The program's picture in all sizes that Windows uses, as an .ico file.
pub fn icon_file() -> Vec<u8> {
    let sizes = [16, 20, 24, 32, 40, 48, 64, 256];
    let (mut head, mut body) = (vec![0, 0, 1, 0, sizes.len() as u8, 0], Vec::new());
    for n in sizes {
        // icons want colours that are not multiplied with alpha
        let px: Vec<[u8; 4]> = app_icon(n).px.iter().map(|p| std::array::from_fn(|i| if i < 3 && p[3] > 0 { (p[i] as u32 * 255 / p[3] as u32).min(255) as u8 } else { p[i] })).collect();
        let mut d = Vec::new();
        if n == 256 {
            let mut e = png::Encoder::new(&mut d, 256, 256);
            e.set_color(png::ColorType::Rgba);
            e.set_depth(png::BitDepth::Eight);
            let rgba: Vec<u8> = px.iter().flat_map(|p| [p[2], p[1], p[0], p[3]]).collect();
            e.write_header().and_then(|mut w| w.write_image_data(&rgba)).unwrap();
        } else {
            for v in [40, n, 2 * n, 1 | 32 << 16, 0, 0, 0, 0, 0, 0] {
                d.extend(v.to_le_bytes());
            }
            // from the bottom up, then an empty mask with rows of whole 32 bits
            px.chunks(n as usize).rev().flatten().for_each(|p| d.extend(p));
            d.resize(d.len() + ((n as usize).div_ceil(32) * 4) * n as usize, 0);
        }
        head.extend([n as u8, n as u8, 0, 0, 1, 0, 32, 0]);
        head.extend((d.len() as u32).to_le_bytes());
        head.extend((6 + 16 * sizes.len() as u32 + body.len() as u32).to_le_bytes());
        body.extend(d);
    }
    head.extend(body);
    head
}

/// One block of the version details: every part starts at a multiple of 4 bytes.
fn block(key: &str, value: &[u8], text: bool, inner: &[Vec<u8>]) -> Vec<u8> {
    let pad = |o: &mut Vec<u8>| o.resize(o.len().next_multiple_of(4), 0);
    let mut o = vec![0, 0];
    o.extend((if text { value.len() / 2 } else { value.len() } as u16).to_le_bytes());
    o.extend((text as u16).to_le_bytes());
    wide(key).iter().for_each(|c| o.extend(c.to_le_bytes()));
    pad(&mut o);
    o.extend(value);
    for i in inner {
        pad(&mut o);
        o.extend(i);
    }
    let n = (o.len() as u16).to_le_bytes();
    o[..2].copy_from_slice(&n);
    o
}

fn details() -> Vec<u8> {
    let v = env!("CARGO_PKG_VERSION");
    let n: Vec<u32> = v.split(['.', '-']).take(3).map(|x| x.parse().unwrap_or(0)).collect();
    let (hi, lo) = (n[0] << 16 | n[1], n[2] << 16);
    let fixed: Vec<u8> = [0xFEEF04BDu32, 0x10000, hi, lo, hi, lo, 0x3F, 0, 0x40004, 1, 0, 0, 0].iter().flat_map(|x| x.to_le_bytes()).collect();
    let line = |k: &str, t: &str| block(k, &wide(t).iter().flat_map(|c| c.to_le_bytes()).collect::<Vec<_>>(), true, &[]);
    let table = block("040904B0", &[], true, &[
        line("FileDescription", "Rune Planner for Path of Exile 2"),
        line("ProductName", "Rune Planner"),
        line("CompanyName", "PrincessBoonies"),
        line("FileVersion", v),
        line("ProductVersion", v),
        line("OriginalFilename", "RunePlanner.exe"),
        line("Comments", "This product isn't affiliated with or endorsed by Grinding Gear Games in any way."),
    ]);
    let lang = block("VarFileInfo", &[], true, &[block("Translation", &[0x09, 0x04, 0xB0, 0x04], false, &[])]);
    block("VS_VERSION_INFO", &fixed, false, &[block("StringFileInfo", &[], true, &[table]), lang])
}

/// Put icon and details into a program file.
pub fn stamp(exe: &Path) -> Result<(), String> {
    let ico = icon_file();
    let n = ico[4] as usize;
    unsafe {
        let h = BeginUpdateResourceW(wide(&exe.to_string_lossy()).as_ptr(), 1);
        if h.is_null() {
            return Err(format!("cannot open the program file, error {}", GetLastError()));
        }
        let put = |kind: u16, id: u16, d: &[u8]| UpdateResourceW(h, kind as usize as *const u16, id as usize as *const u16, 0x0409, d.as_ptr() as *const _, d.len() as u32) != 0;
        // the list of pictures: as in the file, but with a number instead of the place
        let (mut list, mut ok) = (ico[..6].to_vec(), true);
        for i in 0..n {
            let e = &ico[6 + 16 * i..][..16];
            let num = |k: usize| u32::from_le_bytes(e[k..k + 4].try_into().unwrap()) as usize;
            ok &= put(3, i as u16 + 1, &ico[num(12)..][..num(8)]);
            list.extend(&e[..12]);
            list.extend((i as u16 + 1).to_le_bytes());
        }
        ok &= put(14, 1, &list);
        ok &= put(16, 1, &details());
        if EndUpdateResourceW(h, !ok as i32) == 0 || !ok {
            return Err(format!("cannot write the program file, error {}", GetLastError()));
        }
    }
    Ok(())
}
