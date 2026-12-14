//! Export only fixed-size pixels. Never accept a filename, destination or a
//! potentially polyglot image from the webview.
use crate::{assets, worlds};
use std::{
    fs::File,
    io::Write,
    path::{Path, PathBuf},
};
const FAIL: &str = "无法导出皮肤，请检查磁盘空间与目录权限。";
type Check<T> = Result<T, &'static str>;
fn png_bytes(rgba: &[u8]) -> Check<Vec<u8>> {
    let height = match rgba.len() {
        8192 => 32,
        16384 => 64,
        _ => return Err("皮肤尺寸无效。"),
    };
    let mut buffer = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut buffer, 64, height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().map_err(|_| FAIL)?;
        writer.write_image_data(rgba).map_err(|_| FAIL)?;
        writer.finish().map_err(|_| FAIL)?;
    }
    Ok(buffer)
}
fn write_png(root: &Path, rgba: &[u8]) -> Check<PathBuf> {
    let bytes = png_bytes(rgba)?;
    worlds::real_dir(root)?;
    let _root = worlds::history::pin_dir(root)?;
    let exports = assets::folder(root, "exports")?;
    let _exports = worlds::history::pin_dir(&exports)?;
    let dir = assets::folder(&exports, "skins")?;
    let _folder = worlds::history::pin_dir(&dir)?;
    worlds::real_dir(&dir)?;
    let id = getrandom::u64().map_err(|_| FAIL)?;
    let path = dir.join(format!("skin-{id:016x}.png"));
    let mut file = File::create_new(&path).map_err(|_| FAIL)?;
    file.write_all(&bytes)
        .and_then(|_| file.sync_all())
        .map_err(|_| FAIL)?;
    drop(file);
    if !worlds::single_file(&path) || std::fs::read(&path).map_err(|_| FAIL)? != bytes {
        return Err(FAIL);
    }
    Ok(path)
}
#[tauri::command]
pub fn export_skin(rgba: Vec<u8>) -> Check<String> {
    let path = write_png(&assets::lab_root()?, &rgba)?;
    if let Some(dir) = path.parent().and_then(Path::to_str) {
        let _ = crate::desktop_open(dir);
    }
    Ok(path.to_string_lossy().into_owned())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn png_export_roundtrip_and_no_overwrite() {
        use std::{fs, io::Cursor};
        let root = std::env::temp_dir().join(format!("redtick-skin-{}", getrandom::u64().unwrap()));
        fs::create_dir(&root).unwrap();
        assert!(write_png(&root, &[1; 8193]).is_err());
        assert!(!root.join("exports").exists());
        for length in [8192, 16384] {
            let rgba: Vec<u8> = (0..length).map(|i| i as u8).collect();
            let path = write_png(&root, &rgba).unwrap();
            let copy = write_png(&root, &rgba).unwrap();
            assert_ne!(path, copy);
            let bytes = fs::read(&path).unwrap();
            let mut reader = png::Decoder::new(Cursor::new(bytes)).read_info().unwrap();
            let mut pixels = vec![0; length];
            let info = reader.next_frame(&mut pixels).unwrap();
            assert_eq!(info.width, 64);
            assert_eq!(info.height as usize, length / 256);
            assert_eq!(pixels, rgba);
            fs::remove_file(path).unwrap();
            fs::remove_file(copy).unwrap();
        }
        fs::remove_dir(root.join("exports/skins")).unwrap();
        fs::remove_dir(root.join("exports")).unwrap();
        fs::remove_dir(root).unwrap();
    }
}
