//! Strict bounded reader for the dense, cross-word Litematica block palette.
//! Keep borrowed slices, never allocate one element per block/coordinate.
use super::*;
use std::collections::{BTreeMap, BTreeSet};

const MAX_CELLS: usize = 16 * 1024 * 1024;

fn fields<'a>(
    n: &mut Nbt<'a>,
    mut visit: impl FnMut(&mut Nbt<'a>, u8, &'a [u8]) -> Check<()>,
) -> Check<()> {
    let mut names = BTreeSet::new();
    loop {
        let kind = n.take(1)?[0];
        if kind == 0 {
            return Ok(());
        }
        if names.len() >= 1024 {
            return Err(LIMIT);
        }
        let key = n.string()?;
        if !names.insert(key) {
            return Err(INVALID_FILE);
        }
        visit(n, kind, key)?;
    }
}

fn ignore(n: &mut Nbt<'_>, kind: u8) -> Check<()> {
    n.parse(kind, 6, "", &mut Info::default())
}

fn vector(n: &mut Nbt<'_>) -> Check<[i64; 3]> {
    let mut result = [None; 3];
    fields(n, |n, kind, key| {
        let slot = match key {
            b"x" => 0,
            b"y" => 1,
            b"z" => 2,
            _ => return ignore(n, kind),
        };
        if kind != 3 {
            return Err(INVALID_FILE);
        }
        result[slot] = Some(i64::from(i32::from_be_bytes(n.fixed()?)));
        Ok(())
    })?;
    let [Some(x), Some(y), Some(z)] = result else {
        return Err(INVALID_FILE);
    };
    Ok([x, y, z])
}

fn palette<'a>(n: &mut Nbt<'a>) -> Check<Vec<&'a str>> {
    if n.take(1)? != [10] {
        return Err(INVALID_FILE);
    }
    let len = n.count()?;
    if len == 0 || len > 16384 {
        return Err(LIMIT);
    }
    let mut values = Vec::with_capacity(len);
    for _ in 0..len {
        let mut value = None;
        fields(n, |n, kind, key| {
            if key != b"Name" || kind != 8 {
                return ignore(n, kind);
            }
            let text = std::str::from_utf8(n.string()?).map_err(|_| INVALID_FILE)?;
            let (name, path) = text.split_once(':').ok_or(INVALID_FILE)?;
            if text.len() > 256
                || name.is_empty()
                || path.is_empty()
                || path.contains(':')
                || !text
                    .bytes()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || b"/.:_-".contains(&c))
            {
                return Err(INVALID_FILE);
            }
            value = Some(text);
            Ok(())
        })?;
        values.push(value.ok_or(INVALID_FILE)?);
    }
    Ok(values)
}

#[derive(Default)]
struct Summary<'a> {
    regions: usize,
    cells: usize,
    min: [i64; 3],
    max: [i64; 3],
    amounts: BTreeMap<&'a str, u64>,
}

impl<'a> Summary<'a> {
    fn region(&mut self, n: &mut Nbt<'a>) -> Check<()> {
        let (mut pos, mut size, mut names, mut words) = (None, None, None, None);
        fields(n, |n, kind, key| {
            match (key, kind) {
                (b"Position", 10) => pos = Some(vector(n)?),
                (b"Size", 10) => size = Some(vector(n)?),
                (b"BlockStatePalette", 9) => names = Some(palette(n)?),
                (b"BlockStates", 12) => {
                    let count = n.count()?;
                    words = Some(n.take(count.checked_mul(8).ok_or(LIMIT)?)?);
                }
                _ => ignore(n, kind)?,
            }
            Ok(())
        })?;
        let (Some(pos), Some(size), Some(names), Some(words)) = (pos, size, names, words) else {
            return Err(INVALID_FILE);
        };
        let mut volume = 1usize;
        for axis in 0..3 {
            let len = size[axis];
            if len == 0 {
                return Err(INVALID_FILE);
            }
            volume = volume
                .checked_mul(len.unsigned_abs() as usize)
                .filter(|v| *v <= MAX_CELLS)
                .ok_or(LIMIT)?;
            // The first position belongs to the region for either sign.
            let start = pos[axis];
            let end = start + len - len.signum();
            let (lo, hi) = (start.min(end), start.max(end));
            if self.regions == 0 {
                self.min[axis] = lo;
                self.max[axis] = hi
            } else {
                self.min[axis] = lo.min(self.min[axis]);
                self.max[axis] = hi.max(self.max[axis])
            }
        }
        self.cells += volume;
        self.regions += 1;
        if self.cells > MAX_CELLS {
            return Err(LIMIT);
        }
        self.accumulate(&names, words, volume)
    }

    fn accumulate(&mut self, names: &[&'a str], words: &[u8], volume: usize) -> Check<()> {
        let bits = ((names.len() - 1).checked_ilog2().unwrap_or(0) + 1).max(2) as usize;
        if words.len() != (volume * bits).div_ceil(64) * 8 {
            return Err(INVALID_FILE);
        }
        let mask = (1_u128 << bits) - 1;
        let mut indices = vec![0u64; names.len()];
        let mut source = words.as_chunks::<8>().0.iter();
        let (mut data, mut used) = (0u128, 0usize);
        for _ in 0..volume {
            if used < bits {
                let next = source.next().ok_or(INVALID_FILE)?;
                let word = u64::from_be_bytes(*next);
                data |= u128::from(word) << used;
                used += 64;
            }
            let index = (data & mask) as usize;
            *indices.get_mut(index).ok_or(INVALID_FILE)? += 1;
            data >>= bits;
            used -= bits;
        }
        for (&name, count) in names.iter().zip(indices) {
            if count == 0
                || matches!(
                    name,
                    "minecraft:air" | "minecraft:void_air" | "minecraft:cave_air"
                )
            {
                continue;
            }
            *self.amounts.entry(name).or_default() += count;
            if self.amounts.len() > 4096 {
                return Err(LIMIT);
            }
        }
        Ok(())
    }
}

pub(super) fn decode(raw: &[u8]) -> Check<Details> {
    let mut n = Nbt(raw);
    if n.take(1)? != [10] {
        return Err(INVALID_FILE);
    }
    n.string()?;
    let mut summary = Summary::default();
    let (mut version, mut metadata, mut regions) = (0, false, false);
    fields(&mut n, |n, kind, key| {
        match (kind, key) {
            (3, b"Version") => version = i32::from_be_bytes(n.fixed()?),
            (10, b"Metadata") => {
                metadata = true;
                ignore(n, kind)?
            }
            (10, b"Regions") => {
                regions = true;
                fields(n, |n, kind, _| {
                    if kind != 10 {
                        return Err(INVALID_FILE);
                    }
                    summary.region(n)
                })?
            }
            _ => ignore(n, kind)?,
        }
        Ok(())
    })?;
    if !n.0.is_empty() || version <= 0 || !metadata || !regions {
        return Err(INVALID_FILE);
    }
    let show = (4..=7).contains(&version) && summary.regions > 0;
    let size = show.then(|| std::array::from_fn(|d| summary.max[d] - summary.min[d] + 1));
    let count = show.then(|| summary.amounts.values().sum());
    let mut blocks = Vec::new();
    if show {
        blocks.extend(
            summary
                .amounts
                .into_iter()
                .map(|(name, n)| (name.to_string(), n)),
        );
        blocks.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
    }
    Ok(Details {
        version,
        regions: summary.regions,
        size,
        count,
        blocks,
        hash: String::new(),
        duplicates: Vec::new(),
    })
}
