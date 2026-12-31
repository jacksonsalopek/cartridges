//! Optional local enrichment. The manifest remains authoritative for identity,
//! installation and launch. Skip unrelated records instead of loading the
//! entire cache. Layouts: https://github.com/xPaw/SteamAppInfo#appinfovdf
use crate::model::Candidate;
use std::{
    collections::{HashMap, HashSet},
    ffi::CStr,
    fs::File,
    io::{BufReader, Read, Seek, SeekFrom},
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
};

#[derive(Default)]
struct Info {
    developer: String,
    tool: bool,
}

pub(super) fn enrich(steam: &Path, entries: &mut Vec<Candidate>, cancel: &AtomicBool) {
    let mut wanted: HashMap<u32, Info> = entries
        .iter()
        .filter_map(|e| Some((e.key.parse().ok()?, Info::default())))
        .collect();
    if wanted.is_empty() {
        return;
    }
    let root = steam.join("appcache");
    let open = |path| File::open(super::artwork(steam, path)?).ok();
    if let Some(file) = open(root.join("appinfo.vdf")) {
        read_cache(file, &mut wanted, cancel);
    } else if root.join("appinfo").is_dir() {
        // Version 42 splits the cache into 256 independently readable files.
        let shards: HashSet<_> = wanted.keys().map(|&id| shard(id)).collect();
        for i in shards {
            if cancel.load(Ordering::Relaxed) {
                return;
            }
            if let Some(file) = open(root.join(format!("appinfo/appinfo_{i:02x}.vdf")))
                .or_else(|| open(root.join(format!("appinfo/appinfo_{i:02X}.vdf"))))
            {
                read_cache(file, &mut wanted, cancel);
            }
        }
    }
    entries.retain_mut(|e| {
        let Some(info) = e.key.parse::<u32>().ok().and_then(|id| wanted.get(&id)) else {
            return true;
        };
        e.data.developer.clone_from(&info.developer);
        !info.tool
    });
}

// Steam assigns each App ID to a shard using the low byte of fmix32.
fn shard(id: u32) -> u8 {
    let h = (id ^ (id >> 16)).wrapping_mul(0x85ebca6b);
    let h = (h ^ (h >> 13)).wrapping_mul(0xc2b2ae35);
    (h ^ (h >> 16)) as u8
}

fn word(r: &mut impl Read) -> Option<u32> {
    let mut buf = [0; 4];
    r.read_exact(&mut buf).ok()?;
    Some(u32::from_le_bytes(buf))
}

fn bytes(r: &mut impl Read, length: u32) -> Option<Vec<u8>> {
    if length > 16 * 1024 * 1024 {
        return None;
    }
    let mut buf = vec![0; length as usize];
    r.read_exact(&mut buf).ok()?;
    Some(buf)
}

fn string<'a>(r: &mut &'a [u8]) -> Option<&'a [u8]> {
    let s = CStr::from_bytes_until_nul(r).ok()?.to_bytes();
    *r = &r[s.len() + 1..];
    Some(s)
}

fn keys(mut buf: &[u8], n: u32) -> Option<Vec<&[u8]>> {
    if n > 500_000 {
        return None;
    }
    (0..n).map(|_| string(&mut buf)).collect()
}

fn read_cache(file: File, wanted: &mut HashMap<u32, Info>, cancel: &AtomicBool) -> Option<()> {
    let len = file.metadata().ok()?.len();
    let mut r = BufReader::new(file);
    let magic = word(&mut r)?;
    if word(&mut r)? != 1 {
        return None;
    }
    let buf;
    let (end, table, skip) = match magic {
        0x0756442a => return read_shard(r, wanted, cancel),
        0x07564427 => (len, None, 40),
        0x07564428 => (len, None, 60),
        0x07564429 => {
            let mut offset = [0; 8];
            r.read_exact(&mut offset).ok()?;
            let end = u64::from_le_bytes(offset);
            r.seek(SeekFrom::Start(end)).ok()?;
            let n = word(&mut r)?;
            buf = bytes(&mut r, len.checked_sub(end + 4)?.try_into().ok()?)?;
            r.seek(SeekFrom::Start(16)).ok()?;
            (end, Some(keys(&buf, n)?), 60)
        }
        _ => return None,
    };
    for _ in 0..1_000_000 {
        if cancel.load(Ordering::Relaxed) || r.stream_position().ok()? >= end {
            break;
        }
        let id = word(&mut r)?;
        if id == 0 {
            break;
        }
        let size = word(&mut r)?;
        if size < skip || r.stream_position().ok()? + u64::from(size) > end {
            return None;
        }
        if let Some(info) = wanted.get_mut(&id) {
            r.seek_relative(i64::from(skip)).ok()?;
            if let Some(parsed) = parse(&bytes(&mut r, size - skip)?, table.as_deref()) {
                *info = parsed;
            }
        } else {
            r.seek_relative(i64::from(size)).ok()?;
        }
    }
    Some(())
}

fn read_shard(
    mut r: BufReader<File>,
    wanted: &mut HashMap<u32, Info>,
    cancel: &AtomicBool,
) -> Option<()> {
    // The index points into the data section. Its variable-sized
    // summaries and each record's hash precede the binary KeyValues.
    let mut header = [0; 36];
    r.read_exact(&mut header).ok()?;
    let mut fields = &header[8..];
    let count = word(&mut fields)?;
    let index = bytes(&mut r, word(&mut fields)?)?;
    let mut index = &index[..];
    let n = word(&mut fields)?;
    let buf = bytes(&mut r, word(&mut fields)?)?;
    let table = keys(&buf, n)?;
    let data = r.stream_position().ok()?;
    for _ in 0..count {
        let id = word(&mut index)?;
        let offset = word(&mut index)?;
        let size = word(&mut index)?;
        let summary = word(&mut index)?;
        index = index.get(summary as usize..)?;
        if cancel.load(Ordering::Relaxed) {
            return None;
        }
        if let Some(info) = wanted.get_mut(&id) {
            r.seek(SeekFrom::Start(data + u64::from(offset) + 20))
                .ok()?;
            if let Some(blob) = bytes(&mut r, size.checked_sub(20)?)
                && let Some(parsed) = parse(&blob, Some(&table))
            {
                *info = parsed;
            }
        }
    }
    Some(())
}

// Read only the two intended paths. Nested depot and launch configuration
// values must not override top-level metadata, even when their names match.
fn parse<'a>(mut data: &'a [u8], table: Option<&[&'a [u8]]>) -> Option<Info> {
    let mut path: Vec<&[u8]> = Vec::new();
    let mut result = Info::default();
    while let Some(&tag) = data.split_off_first() {
        if tag == 8 {
            if path.pop().is_none() {
                break;
            }
            continue;
        }
        let key = match table {
            Some(keys) => *keys.get(word(&mut data)? as usize)?,
            None => string(&mut data)?,
        };
        match tag {
            0 if path.len() < 32 => path.push(key),
            1 => {
                let value = string(&mut data)?;
                if let [b"appinfo", section] = path.as_slice() {
                    if *section == b"common" && key == b"type" {
                        result.tool = value.eq_ignore_ascii_case(b"tool");
                    } else if *section == b"extended" && key == b"developer" && value.len() <= 4096
                    {
                        result.developer = std::str::from_utf8(value).ok()?.trim().into();
                    }
                }
            }
            2..=4 | 6 => data = data.get(4..)?,
            7 | 10 => data = data.get(8..)?,
            _ => return None,
        }
    }
    path.is_empty().then_some(result)
}
