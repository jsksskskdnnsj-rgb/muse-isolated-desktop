use std::borrow::Borrow;
use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File};
use std::io::{ErrorKind, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering as AtomOrd};
use std::time::{Duration, SystemTime};

use crate::win32::{
    CloseHandle, CreateMutexW, MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH,
    MoveFileExW, ReleaseMutex, Sleep, WaitForSingleObject, with_wide,
};

static SAVE_SEQ: AtomicU64 = AtomicU64::new(1);

/// Transparent borrowed ASCII case-insensitive string wrapper for zero-allocation BTreeMap lookups.
#[repr(transparent)]
#[derive(Debug)]
struct CiStr(str);

impl CiStr {
    #[inline]
    fn new(s: &str) -> &Self { unsafe { &*(s as *const str as *const CiStr) } }
}

#[inline]
fn cmp_ascii_ci(a: &str, b: &str) -> Ordering {
    a.as_bytes().iter().map(u8::to_ascii_lowercase).cmp(b.as_bytes().iter().map(u8::to_ascii_lowercase))
}

impl PartialEq for CiStr { #[inline] fn eq(&self, other: &Self) -> bool { self.0.eq_ignore_ascii_case(&other.0) } }
impl Eq for CiStr {}
impl PartialOrd for CiStr { #[inline] fn partial_cmp(&self, other: &Self) -> Option<Ordering> { Some(self.cmp(other)) } }
impl Ord for CiStr { #[inline] fn cmp(&self, other: &Self) -> Ordering { cmp_ascii_ci(&self.0, &other.0) } }

/// Case-preserving owned key with ASCII case-insensitive ordering.
#[derive(Clone, Debug)]
struct CiKey(String);

impl CiKey {
    #[inline]
    fn as_str(&self) -> &str { self.0.as_str() }
}

impl Borrow<CiStr> for CiKey { #[inline] fn borrow(&self) -> &CiStr { CiStr::new(&self.0) } }
impl PartialEq for CiKey { #[inline] fn eq(&self, other: &Self) -> bool { self.0.eq_ignore_ascii_case(&other.0) } }
impl Eq for CiKey {}
impl PartialOrd for CiKey { #[inline] fn partial_cmp(&self, other: &Self) -> Option<Ordering> { Some(self.cmp(other)) } }
impl Ord for CiKey { #[inline] fn cmp(&self, other: &Self) -> Ordering { cmp_ascii_ci(&self.0, &other.0) } }

/// Case-preserving INI store with O(log S + log K) zero-allocation case-insensitive lookup,
/// dirty delta tracking, single-handle reload, and cross-process mutex atomic merge-save.
pub struct IniStore {
    path: PathBuf,
    sections: BTreeMap<CiKey, BTreeMap<CiKey, String>>,
    dirty_keys: BTreeMap<CiKey, BTreeMap<CiKey, String>>,
    removed_sections: BTreeSet<CiKey>,
    dirty: bool,
    last_stamp: Option<(SystemTime, u64)>,
}

struct IniMutexGuard(crate::win32::HANDLE);
impl IniMutexGuard {
    fn acquire() -> Option<Self> {
        let h = with_wide("Local\\PipDesktopIniLock", |w, _| unsafe { CreateMutexW(std::ptr::null_mut(), 0, w) });
        if h == 0 { return None; }
        let wait = unsafe { WaitForSingleObject(h, 2000) };
        // WAIT_OBJECT_0 (0) or WAIT_ABANDONED (0x80) both grant ownership
        if wait == 0 || wait == 0x80 {
            Some(Self(h))
        } else {
            unsafe { CloseHandle(h); }
            None
        }
    }
}
impl Drop for IniMutexGuard {
    fn drop(&mut self) {
        unsafe {
            ReleaseMutex(self.0);
            CloseHandle(self.0);
        }
    }
}

fn parse_ini_bytes(bytes: &[u8]) -> BTreeMap<CiKey, BTreeMap<CiKey, String>> {
    let mut sections: BTreeMap<CiKey, BTreeMap<CiKey, String>> = BTreeMap::new();
    let text = String::from_utf8_lossy(bytes);
    let text = text.trim_start_matches('\u{feff}');
    let mut current = String::from("default");
    for raw_line in text.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with(';') || line.starts_with('#') { continue; }
        if line.starts_with('[') && line.ends_with(']') && line.len() >= 2 {
            let sec = line[1..line.len() - 1].trim();
            current.clear();
            current.push_str(if sec.is_empty() { "default" } else { sec });
            let k = CiStr::new(&current);
            if !sections.contains_key(k) {
                sections.insert(CiKey(current.clone()), BTreeMap::new());
            }
            continue;
        }
        if let Some((k, v)) = line.split_once('=') {
            let (k, v) = (k.trim(), v.trim());
            if !k.is_empty() {
                let sk = CiStr::new(&current);
                if !sections.contains_key(sk) {
                    sections.insert(CiKey(current.clone()), BTreeMap::new());
                }
                let map = sections.get_mut(sk).unwrap();
                if let Some(existing) = map.get_mut(CiStr::new(k)) {
                    existing.clear();
                    existing.push_str(v);
                } else {
                    map.insert(CiKey(k.to_string()), v.to_string());
                }
            }
        }
    }
    sections
}

fn sweep_stale_tmp_files(ini_path: &Path) {
    let Some(dir) = ini_path.parent() else { return };
    let prefix = format!("{}.", ini_path.file_name().and_then(|n| n.to_str()).unwrap_or("PipDesktop.ini"));
    let Ok(entries) = fs::read_dir(dir) else { return };
    let now = SystemTime::now();
    for entry in entries.flatten() {
        let fname = entry.file_name();
        let Some(name) = fname.to_str() else { continue };
        if name.starts_with(&prefix) && name.ends_with(".tmp") {
            let stale = entry.metadata()
                .ok()
                .and_then(|m| m.modified().ok())
                .and_then(|t| now.duration_since(t).ok())
                .is_some_and(|age| age >= Duration::from_secs(60));
            if stale { let _ = fs::remove_file(entry.path()); }
        }
    }
}

impl IniStore {
    pub fn new(path: impl AsRef<Path>) -> Self {
        let p = path.as_ref().to_path_buf();
        sweep_stale_tmp_files(&p);
        let mut store = Self {
            path: p,
            sections: BTreeMap::new(),
            dirty_keys: BTreeMap::new(),
            removed_sections: BTreeSet::new(),
            dirty: false,
            last_stamp: None,
        };
        store.reload();
        store
    }

    #[inline]
    fn stamp(meta: &fs::Metadata) -> Option<(SystemTime, u64)> {
        meta.modified().ok().map(|t| (t, meta.len()))
    }

    #[inline]
    fn sanitize(s: &str) -> String {
        if s.contains('\r') || s.contains('\n') {
            s.chars().filter(|&c| c != '\r' && c != '\n').collect()
        } else {
            s.to_string()
        }
    }

    #[inline]
    fn upsert_kv(&mut self, section: &str, key: &str, value: &str) -> bool {
        let map = self.ensure_section_mut(section);
        if let Some(existing) = map.get_mut(CiStr::new(key)) {
            if existing.as_str() == value { return false; }
            existing.clear();
            existing.push_str(value);
        } else {
            map.insert(CiKey(key.to_string()), value.to_string());
        }
        true
    }

    fn read_disk_snapshot(path: &Path) -> Result<(BTreeMap<CiKey, BTreeMap<CiKey, String>>, Option<(SystemTime, u64)>), ErrorKind> {
        let mut file = File::open(path).map_err(|e| e.kind())?;
        let stamp = file.metadata().ok().and_then(|m| Self::stamp(&m));
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes).map_err(|e| e.kind())?;
        Ok((parse_ini_bytes(&bytes), stamp))
    }

    pub fn reload(&mut self) {
        match Self::read_disk_snapshot(&self.path) {
            Ok((parsed, stamp)) => {
                self.sections = parsed;
                self.dirty_keys.clear();
                self.removed_sections.clear();
                self.dirty = false;
                self.last_stamp = stamp;
            }
            Err(ErrorKind::NotFound) => {
                self.sections.clear();
                self.dirty_keys.clear();
                self.removed_sections.clear();
                self.dirty = false;
                self.last_stamp = None;
            }
            // Keep existing in-memory sections & last_stamp untouched on transient read/lock failures
            Err(_) => {}
        }
    }

    pub fn reload_if_changed(&mut self) -> bool {
        if self.dirty { return false; }
        let cur_stamp = fs::metadata(&self.path).ok().and_then(|m| Self::stamp(&m));
        if cur_stamp == self.last_stamp {
            return false;
        }
        self.reload();
        true
    }

    #[inline]
    fn ensure_section_mut(&mut self, section: &str) -> &mut BTreeMap<CiKey, String> {
        let key = CiStr::new(section);
        if !self.sections.contains_key(key) {
            self.sections.insert(CiKey(section.to_string()), BTreeMap::new());
        }
        self.sections.get_mut(key).unwrap()
    }

    pub fn section_names(&self) -> Vec<String> { self.sections.keys().map(|k| k.as_str().to_string()).collect() }

    #[inline]
    pub fn has_section(&self, section: &str) -> bool { self.sections.contains_key(CiStr::new(section)) }

    pub fn remove_section(&mut self, section: &str) -> bool {
        let key = CiStr::new(section);
        let removed = self.sections.remove(key).is_some();
        if removed {
            self.dirty_keys.remove(key);
            self.removed_sections.insert(CiKey(section.to_string()));
            self.dirty = true;
        }
        removed
    }

    #[inline]
    fn get_ref(&self, section: &str, key: &str) -> Option<&str> {
        self.sections.get(CiStr::new(section)).and_then(|m| m.get(CiStr::new(key))).map(|s| s.as_str())
    }

    pub fn get_str(&self, section: &str, key: &str, fallback: &str) -> String {
        self.get_ref(section, key).unwrap_or(fallback).to_string()
    }

    pub fn get_i32(&self, section: &str, key: &str, fallback: i32) -> i32 {
        self.get_ref(section, key).and_then(|s| s.trim().parse::<i32>().ok()).unwrap_or(fallback)
    }

    pub fn get_bool(&self, section: &str, key: &str, fallback: bool) -> bool {
        match self.get_ref(section, key) {
            Some(s) if s == "1" || s.eq_ignore_ascii_case("true") => true,
            Some(s) if s == "0" || s.eq_ignore_ascii_case("false") => false,
            _ => fallback,
        }
    }

    pub fn set(&mut self, section: &str, key: &str, value: &str) {
        let (sec, k, v) = (Self::sanitize(section), Self::sanitize(key), Self::sanitize(value));
        if self.upsert_kv(&sec, &k, &v) {
            self.removed_sections.remove(CiStr::new(&sec));
            let s_ref = CiStr::new(&sec);
            if !self.dirty_keys.contains_key(s_ref) {
                self.dirty_keys.insert(CiKey(sec.clone()), BTreeMap::new());
            }
            let dk = self.dirty_keys.get_mut(s_ref).unwrap();
            if let Some(ex) = dk.get_mut(CiStr::new(&k)) {
                ex.clear();
                ex.push_str(&v);
            } else {
                dk.insert(CiKey(k), v);
            }
            self.dirty = true;
        }
    }

    pub fn set_bool(&mut self, section: &str, key: &str, value: bool) {
        self.set(section, key, if value { "1" } else { "0" });
    }

    pub fn set_i32(&mut self, section: &str, key: &str, value: i32) {
        let mut buf = [0u8; 16];
        self.set(section, key, fmt_i32_stack(value, &mut buf));
    }

    pub fn save(&mut self, force: bool) {
        if !force && !self.dirty {
            return;
        }
        let _lock = IniMutexGuard::acquire();
        // Merge external concurrent writes from other instances before replacing the file
        if self.dirty {
            let cur_stamp = fs::metadata(&self.path).ok().and_then(|m| Self::stamp(&m));
            if cur_stamp != self.last_stamp {
                if let Ok((mut merged, _)) = Self::read_disk_snapshot(&self.path) {
                    for sec in &self.removed_sections {
                        merged.remove(CiStr::new(sec.as_str()));
                    }
                    for (sec, kvs) in &self.dirty_keys {
                        let sk = CiStr::new(sec.as_str());
                        if !merged.contains_key(sk) {
                            merged.insert(sec.clone(), BTreeMap::new());
                        }
                        let dst = merged.get_mut(sk).unwrap();
                        for (k, v) in kvs {
                            if let Some(ex) = dst.get_mut(CiStr::new(k.as_str())) {
                                ex.clear();
                                ex.push_str(v);
                            } else {
                                dst.insert(k.clone(), v.clone());
                            }
                        }
                    }
                    self.sections = merged;
                }
            }
        }
        let mut out = String::with_capacity(self.sections.len().saturating_mul(128).max(256));
        for (sec, kvs) in &self.sections {
            out.push('[');
            out.push_str(sec.as_str());
            out.push_str("]\r\n");
            for (k, v) in kvs {
                out.push_str(k.as_str());
                out.push('=');
                out.push_str(v);
                out.push_str("\r\n");
            }
            out.push_str("\r\n");
        }
        let bytes = out.as_bytes();
        let pid = std::process::id();
        let seq = SAVE_SEQ.fetch_add(1, AtomOrd::Relaxed);
        let tmp_name = format!("{}.{}.{}.tmp", self.path.file_name().and_then(|n| n.to_str()).unwrap_or("PipDesktop.ini"), pid, seq);
        let tmp_path = self.path.with_file_name(tmp_name);
        let mut written_stamp = None;
        let write_ok = (|| -> std::io::Result<()> {
            let mut f = File::create(&tmp_path)?;
            f.write_all(bytes)?;
            f.sync_all()?;
            written_stamp = f.metadata().ok().and_then(|m| Self::stamp(&m));
            Ok(())
        })().is_ok();
        if !write_ok {
            let _ = fs::remove_file(&tmp_path);
            return;
        }
        let tmp_s = tmp_path.to_string_lossy();
        let dst_s = self.path.to_string_lossy();
        let mut replaced = false;
        for _ in 0..3 {
            let ok = with_wide(&tmp_s, |src, _| with_wide(&dst_s, |dst, _| unsafe {
                MoveFileExW(src, dst, MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH) != 0
            }));
            if ok { replaced = true; break; }
            unsafe { Sleep(15); }
        }
        if !replaced {
            replaced = fs::rename(&tmp_path, &self.path).is_ok();
        }
        if replaced {
            self.dirty = false;
            self.dirty_keys.clear();
            self.removed_sections.clear();
            self.last_stamp = written_stamp.or_else(|| fs::metadata(&self.path).ok().and_then(|m| Self::stamp(&m)));
        } else {
            let _ = fs::remove_file(&tmp_path);
        }
    }
}

#[inline]
fn fmt_i32_stack(val: i32, buf: &mut [u8; 16]) -> &str {
    let mut n = (val as i64).unsigned_abs();
    let mut pos = buf.len();
    loop {
        pos -= 1;
        buf[pos] = b'0' + (n % 10) as u8;
        n /= 10;
        if n == 0 { break; }
    }
    if val < 0 {
        pos -= 1;
        buf[pos] = b'-';
    }
    unsafe { std::str::from_utf8_unchecked(&buf[pos..]) }
}
