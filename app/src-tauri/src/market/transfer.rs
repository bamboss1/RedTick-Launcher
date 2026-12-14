//! Community artifacts only. The caller has already pinned the URL, size and digests.
//! A retry rewrites only our private staging handle, never a published file.
pub(crate) mod cache;
use super::{assets, hex, Check, Item, DATA, DISK, NETWORK};
use sha1::Sha1;
use sha2::{Digest, Sha512};
use std::{
    fs::File,
    io::{Read, Seek, Write},
    path::Path,
    time::Duration,
};

const SHORT: &str = "文件接收不完整，未安装。请检查网络后重试。";
const CORRUPT: &str = "文件大小、SHA-512 或 SHA-1 校验失败，已拒绝安装。";
const REFUSED: &str = "资源服务器未提供可用文件，请刷新版本后重试。";
const LOW: &str = "目标盘可用空间不足，请为资源和临时文件至少额外预留 8 MiB。";

pub(crate) fn space(dir: &Path, bytes: u64) -> Check<()> {
    budget(crate::worlds::room(dir)?, bytes)
}
fn budget(free: u64, bytes: u64) -> Check<()> {
    if free
        .checked_sub(bytes)
        .is_some_and(|left| left >= 8 * 1024 * 1024)
    {
        Ok(())
    } else {
        Err(LOW)
    }
}
fn status(code: u16) -> &'static str {
    match code {
        408 | 500 | 502 | 503 | 504 => NETWORK,
        429 => "Modrinth 请求过于频繁，请稍后重试。",
        404 | 410 => "该资源文件已不可用，请重新选择版本。",
        _ => REFUSED,
    }
}
fn request(http: &ureq::Agent, url: &str, size: u64) -> Check<impl Read> {
    use ureq::Error;
    let response = assets::download(http, url, size).map_err(|e| match e {
        Error::StatusCode(code) => status(code),
        Error::Io(_)
        | Error::Timeout(_)
        | Error::HostNotFound
        | Error::ConnectionFailed
        | Error::BodyStalled => NETWORK,
        _ => REFUSED,
    })?;
    let code = response.status().as_u16();
    if code != 200 {
        return Err(status(code));
    }
    Ok(response.into_body().into_reader())
}
trait Staged: Write {
    fn reset(&mut self) -> Check<()>;
}
impl Staged for File {
    fn reset(&mut self) -> Check<()> {
        self.set_len(0)
            .and_then(|()| self.rewind())
            .map_err(|_| DISK)
    }
}
impl Staged for Vec<u8> {
    fn reset(&mut self) -> Check<()> {
        self.clear();
        Ok(())
    }
}
struct Expected<'a> {
    size: u64,
    sha512: &'a str,
    sha1: Option<&'a str>,
}
impl Expected<'_> {
    fn copy(
        &self,
        mut input: impl Read,
        output: &mut impl Write,
        progress: &mut impl FnMut(u64) -> Check<()>,
    ) -> Check<()> {
        let mut hash = Sha512::new();
        let mut extra = self.sha1.map(|_| Sha1::new());
        let mut done = 0;
        let mut buf = [0u8; 32768];
        loop {
            let n = input.read(&mut buf).map_err(|_| NETWORK)?;
            if n == 0 {
                break;
            }
            done += n as u64;
            if done > self.size {
                return Err(CORRUPT);
            }
            output.write_all(&buf[..n]).map_err(|_| DISK)?;
            hash.update(&buf[..n]);
            if let Some(h) = &mut extra {
                h.update(&buf[..n])
            }
            progress(done)?;
        }
        if done < self.size {
            return Err(SHORT);
        }
        if hex(&hash.finalize()) != self.sha512
            || extra
                .zip(self.sha1)
                .is_some_and(|(h, s)| hex(&h.finalize()) != s)
        {
            return Err(CORRUPT);
        }
        Ok(())
    }
    // Progress is an absolute offset in this file, so retries cannot inflate totals.
    fn fetch<R: Read>(
        &self,
        mut open: impl FnMut() -> Check<R>,
        out: &mut impl Staged,
        mut progress: impl FnMut(u64) -> Check<()>,
        retries: u64,
        mut pause: impl FnMut(Duration),
    ) -> Check<()> {
        if self.size == 0 {
            return Err(DATA);
        }
        let mut attempt = 0;
        loop {
            progress(0)?;
            let result = open().and_then(|reader| self.copy(reader, out, &mut progress));
            if !matches!(result, Err(NETWORK | SHORT)) || attempt >= retries {
                return result;
            }
            attempt += 1;
            out.reset()?;
            for _ in 0..attempt * 5 {
                progress(0)?;
                pause(Duration::from_millis(100));
            }
        }
    }
}
pub(crate) fn file(
    http: &ureq::Agent,
    url: &str,
    item: &Item,
    sha1: Option<&str>,
    out: &mut File,
    progress: impl FnMut(u64) -> Check<()>,
) -> Check<()> {
    let expected = Expected {
        size: item.size,
        sha512: &item.hash,
        sha1,
    };
    cached_file(
        assets::lab_root().ok().as_deref(),
        &expected,
        out,
        progress,
        || request(http, url, item.size),
    )
}
fn cached_file<R: Read>(
    root: Option<&Path>,
    expected: &Expected<'_>,
    out: &mut File,
    mut progress: impl FnMut(u64) -> Check<()>,
    open: impl FnMut() -> Check<R>,
) -> Check<()> {
    if let Some(dir) = root {
        if cache::reuse(dir, expected, out, &mut progress)? {
            return out.sync_all().map_err(|_| DISK);
        }
    }
    expected.fetch(
        open,
        out,
        progress,
        crate::preferences::retries(),
        std::thread::sleep,
    )?;
    out.sync_all().map_err(|_| DISK)?;
    if let Some(dir) = root {
        // Cache pressure or lack of space must not invalidate a verified download.
        let _ = cache::remember(dir, expected, out);
    }
    Ok(())
}
pub(crate) fn bytes(http: &ureq::Agent, url: &str, size: u64, sha512: &str) -> Check<Vec<u8>> {
    if size > super::LIMIT {
        return Err(DATA);
    }
    let mut out = Vec::new();
    Expected {
        size,
        sha512,
        sha1: None,
    }
    .fetch(
        || request(http, url, size),
        &mut out,
        |_| Ok(()),
        crate::preferences::retries(),
        std::thread::sleep,
    )?;
    Ok(out)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn partial_transfer_restarts_only_that_file_and_preserves_dual_checksums() {
        let original = b"abcdef";
        let hash = hex(&Sha512::digest(original));
        let sha1 = hex(&Sha1::digest(original));
        let expected = Expected {
            size: 6,
            sha512: &hash,
            sha1: Some(&sha1),
        };
        let mut sources = [Err(NETWORK), Ok(&b"bad"[..]), Ok(&original[..])].into_iter();
        let mut offsets = Vec::new();
        let mut out = Vec::new();
        let mut waited = Duration::ZERO;
        expected
            .fetch(
                || sources.next().unwrap(),
                &mut out,
                |n| {
                    offsets.push(n);
                    Ok(())
                },
                2,
                |d| waited += d,
            )
            .unwrap();
        assert_eq!(out, original);
        assert_eq!(waited, Duration::from_millis(1500));
        assert!(offsets.windows(2).any(|v| v == [3, 0]));
        assert_eq!(offsets.iter().max(), Some(&6));
        let wrong = Expected {
            sha1: Some(&"0".repeat(40)),
            ..expected
        };
        assert_eq!(
            wrong.fetch(
                || Ok(&original[..]),
                &mut Vec::new(),
                |_| Ok(()),
                4,
                |_| panic!("checksum must not retry")
            ),
            Err(CORRUPT)
        );
    }
    #[test]
    fn disconnect_resets_a_real_stage_and_cancellation_stops_backoff() {
        struct Reset;
        impl Read for Reset {
            fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
                Err(std::io::ErrorKind::ConnectionReset.into())
            }
        }
        let hash = hex(&Sha512::digest(b"abc"));
        let expected = Expected {
            size: 3,
            sha512: &hash,
            sha1: None,
        };
        let dir = super::super::tests::scratch("retry");
        let path = dir.join("fresh.part");
        let mut file = File::create_new(&path).unwrap();
        let mut inputs: Vec<Box<dyn Read>> =
            vec![Box::new(&b"abc"[..]), Box::new((&b"xy"[..]).chain(Reset))];
        expected
            .fetch(
                || Ok(inputs.pop().unwrap()),
                &mut file,
                |_| Ok(()),
                1,
                |_| {},
            )
            .unwrap();
        drop(file);
        assert_eq!(std::fs::read(&path).unwrap(), b"abc");
        std::fs::remove_file(path).unwrap();
        std::fs::remove_dir(dir).unwrap();
        let mut calls = 0;
        let mut ticks = 0;
        let result = expected.fetch(
            || {
                calls += 1;
                Err::<&[u8], _>(NETWORK)
            },
            &mut Vec::new(),
            |_| {
                ticks += 1;
                if ticks > 2 {
                    Err("cancelled")
                } else {
                    Ok(())
                }
            },
            4,
            |_| {},
        );
        assert_eq!(result, Err("cancelled"));
        assert_eq!(calls, 1);
    }
    #[test]
    fn limits_are_checked_before_writing_and_permanent_failures_do_not_retry() {
        assert_eq!(budget(8 * 1024 * 1024 + 10, 10), Ok(()));
        assert_eq!(budget(8 * 1024 * 1024 + 9, 10), Err(LOW));
        assert_eq!(budget(0, u64::MAX), Err(LOW));
        let expected = Expected {
            size: 3,
            sha512: "",
            sha1: None,
        };
        assert_eq!(
            expected.fetch(
                || Ok(&b"x"[..]),
                &mut Vec::new(),
                |_| Ok(()),
                0,
                |_| panic!()
            ),
            Err(SHORT)
        );
        for code in [301, 403, 404, 410, 429] {
            assert_ne!(status(code), NETWORK);
            assert_eq!(
                expected.fetch(
                    || Err::<&[u8], _>(status(code)),
                    &mut Vec::new(),
                    |_| Ok(()),
                    4,
                    |_| panic!()
                ),
                Err(status(code))
            );
        }
        for code in [408, 500, 502, 503, 504] {
            assert_eq!(status(code), NETWORK)
        }
        assert_eq!(
            expected.fetch(
                || Ok(&b"xyz"[..]),
                &mut Vec::new(),
                |_| Ok(()),
                4,
                |_| panic!()
            ),
            Err(CORRUPT)
        );
    }
}
