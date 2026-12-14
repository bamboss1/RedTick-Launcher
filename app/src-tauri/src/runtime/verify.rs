//! A release file is a hint for the UI. Never trust it in place of the full tree.
use super::{pins::Pin, Check, CHANGED};
use crate::{lab::hex, library::regular, worlds};
use sha2::{Digest, Sha256};
use std::os::windows::ffi::OsStrExt;
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
};
use windows_sys::Win32::Globalization::{MultiByteToWideChar, WideCharToMultiByte};

// Java 8 on Windows can use the local ANSI encoding to load zip.dll.
// Test actual round-trip fidelity, not the presence of non-ASCII characters.
pub(super) fn encodable(path: &Path, codepage: u32) -> bool {
    let wide: Vec<u16> = path.as_os_str().encode_wide().collect();
    if wide.is_empty() || wide.len() > 32767 {
        return false;
    }
    let mut bytes = vec![0u8; wide.len() * 4];
    let mut restored = vec![0u16; wide.len()];
    // SAFETY: these buffers live for both calls. Explicit input lengths
    // exclude a terminator, and capacities bound all output writes.
    unsafe {
        let n = WideCharToMultiByte(
            codepage,
            0,
            wide.as_ptr(),
            wide.len() as i32,
            bytes.as_mut_ptr(),
            bytes.len() as i32,
            std::ptr::null(),
            std::ptr::null_mut(),
        );
        n > 0
            && MultiByteToWideChar(
                codepage,
                0,
                bytes.as_ptr(),
                n,
                restored.as_mut_ptr(),
                restored.len() as i32,
            ) == wide.len() as i32
            && wide == restored
    }
}

pub(super) fn plausible(dir: &Path, pin: &Pin) -> bool {
    let lib = if pin.major == 8 {
        "lib/rt.jar"
    } else {
        "lib/modules"
    };
    worlds::real_dir(&dir.join("bin")).is_ok()
        && worlds::real_dir(&dir.join("lib")).is_ok()
        && worlds::single_file(&dir.join("bin/java.exe"))
        && worlds::single_file(&dir.join(lib))
        && crate::java::matches_release(dir, pin.release)
}

struct Tree {
    entries: Vec<(String, String)>,
    remaining: u64,
    budget: usize,
}
impl Tree {
    fn collect(&mut self, root: &Path, dir: &Path, depth: u8, buffer: &mut [u8]) -> Check<()> {
        if depth > 14 || !regular(dir, true) {
            return Err(CHANGED);
        }
        for child in fs::read_dir(dir).map_err(|_| CHANGED)? {
            self.budget = self.budget.checked_sub(1).ok_or(CHANGED)?;
            let child = child.map_err(|_| CHANGED)?;
            let file = child.path();
            // Use the directory entry only to choose which validation to run.
            // Both branches still check the actual path and reject links.
            if child.file_type().map_err(|_| CHANGED)?.is_dir() {
                self.collect(root, &file, depth + 1, buffer)?;
                continue;
            }
            let name = file
                .strip_prefix(root)
                .map_err(|_| CHANGED)?
                .to_str()
                .ok_or(CHANGED)?
                .replace('\\', "/");
            let f = worlds::source(&file).map_err(|_| CHANGED)?;
            let size = f.metadata().map_err(|_| CHANGED)?.len();
            self.remaining = self.remaining.checked_sub(size).ok_or(CHANGED)?;
            let mut hash = Sha256::new();
            let mut reader = f.take(size + 1);
            loop {
                let n = reader.read(buffer).map_err(|_| CHANGED)?;
                if n == 0 {
                    break;
                }
                hash.update(&buffer[..n]);
            }
            if reader.limit() != 1 {
                return Err(CHANGED);
            }
            self.entries.push((name, hex(&hash.finalize())));
        }
        Ok(())
    }
}

pub(super) fn full(dir: &Path, pin: &Pin) -> Check<PathBuf> {
    if !plausible(dir, pin) {
        return Err(CHANGED);
    }
    let mut files = Tree {
        entries: Vec::new(),
        remaining: pin.tree_bytes,
        budget: 1024,
    };
    files.collect(dir, dir, 0, &mut vec![0; 128 * 1024])?;
    if files.remaining != 0 {
        return Err(CHANGED);
    }
    files.entries.sort_unstable();
    let mut digest = Sha256::new();
    for (file, hash) in files.entries {
        digest.update(format!("{file}\n{hash}\n"));
    }
    if hex(&digest.finalize()) != pin.tree {
        return Err(CHANGED);
    }
    Ok(dir.join("bin/java.exe"))
}
