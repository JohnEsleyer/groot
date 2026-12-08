//! Sandboxed per-project save storage exposed through the Groot component ABI.
use std::{collections::HashMap, fs, path::{Component, Path, PathBuf}};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StorageMode { Disk, Memory, Disabled }

impl StorageMode {
    pub fn from_env() -> Self {
        match std::env::var("GROOT_SAVE_MODE").unwrap_or_else(|_| "disk".into()).to_ascii_lowercase().as_str() {
            "memory" | "mem" | "ephemeral" => Self::Memory,
            "disabled" | "none" | "off" => Self::Disabled,
            _ => Self::Disk,
        }
    }
}

pub struct StorageManager {
    mode: StorageMode, base: PathBuf, memory: HashMap<String, Vec<u8>>,
    staged: Vec<u8>, keys: Vec<String>,
}

impl StorageManager {
    pub fn new(project: &str) -> Self {
        let mode = StorageMode::from_env();
        let project: String = project.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' }).collect();
        let project = if project.is_empty() { "groot" } else { &project };
        let base = std::env::var_os("GROOT_SAVE_DIR").map(PathBuf::from).unwrap_or_else(|| {
            std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share"))).unwrap_or_else(std::env::temp_dir).join("groot").join(project)
        });
        if mode == StorageMode::Disk { if let Err(e) = fs::create_dir_all(&base) { log::warn!("cannot create save directory {}: {e}", base.display()); } }
        Self { mode, base, memory: HashMap::new(), staged: Vec::new(), keys: Vec::new() }
    }
    fn resolve(&self, key: &str) -> Option<(String, PathBuf)> {
        if key.is_empty() || key.contains('\0') || key.contains('\\') { return None; }
        let mut parts = Vec::new();
        for c in Path::new(key).components() { match c { Component::Normal(s) => parts.push(s.to_str()?.to_owned()), _ => return None } }
        if parts.is_empty() { return None; }
        let norm = parts.join("/"); let mut p = self.base.clone();
        for part in parts { p.push(part); }
        p.set_extension(p.extension().map(|e| format!("{}.sav", e.to_string_lossy())).unwrap_or_else(|| "sav".into()));
        Some((norm, p))
    }
    pub fn save(&mut self, key: &str, bytes: &[u8], atomic: bool, backup: bool) -> bool {
        if self.mode == StorageMode::Disabled { return false; }
        let Some((name, path)) = self.resolve(key) else { return false; };
        if self.mode == StorageMode::Memory { self.memory.insert(name, bytes.to_vec()); return true; }
        if let Some(parent) = path.parent() { if fs::create_dir_all(parent).is_err() { return false; } }
        if backup && path.is_file() { let _ = fs::copy(&path, path.with_extension("sav.bak")); }
        if atomic {
            let tmp = path.with_extension("sav.tmp");
            if fs::write(&tmp, bytes).is_err() { return false; }
            fs::rename(tmp, path).is_ok()
        } else { fs::write(path, bytes).is_ok() }
    }
    pub fn exists(&self, key: &str) -> bool { let Some((n,p)) = self.resolve(key) else { return false }; match self.mode { StorageMode::Disk => p.is_file(), StorageMode::Memory => self.memory.contains_key(&n), StorageMode::Disabled => false } }
    pub fn delete(&mut self, key: &str) -> bool { let Some((n,p)) = self.resolve(key) else { return false }; match self.mode { StorageMode::Disk => fs::remove_file(p).is_ok(), StorageMode::Memory => self.memory.remove(&n).is_some(), StorageMode::Disabled => false } }
    pub fn flush(&mut self) -> bool { self.mode != StorageMode::Disabled }
    pub fn load_open(&mut self, key: &str) -> i32 {
        self.staged.clear(); let Some((n,p)) = self.resolve(key) else { return -1 };
        let b = match self.mode { StorageMode::Disk => fs::read(p).ok(), StorageMode::Memory => self.memory.get(&n).cloned(), StorageMode::Disabled => None };
        let Some(b) = b else { return -1 }; let len = b.len().min(i32::MAX as usize) as i32; self.staged = b; len
    }
    pub fn load_word(&self, idx: u32) -> u64 { word(&self.staged, idx) }
    pub fn load_close(&mut self) { self.staged.clear(); }
    pub fn list_open(&mut self, prefix: &str) -> u32 {
        self.keys.clear();
        match self.mode {
            StorageMode::Memory => self.keys.extend(self.memory.keys().filter(|k| k.starts_with(prefix)).cloned()),
            StorageMode::Disk => collect(&self.base, &self.base, prefix, &mut self.keys),
            StorageMode::Disabled => (),
        }
        self.keys.sort(); self.keys.len().min(u32::MAX as usize) as u32
    }
    pub fn key_len(&self, idx: u32) -> u32 { self.keys.get(idx as usize).map(|k| k.len().min(u32::MAX as usize) as u32).unwrap_or(0) }
    pub fn key_word(&self, idx: u32, wi: u32) -> u64 { self.keys.get(idx as usize).map(|k| word(k.as_bytes(), wi)).unwrap_or(0) }
    pub fn list_close(&mut self) { self.keys.clear(); }
}
fn word(b: &[u8], idx: u32) -> u64 { let start = idx as usize * 8; let mut a = [0;8]; if start < b.len() { let n = (b.len()-start).min(8); a[..n].copy_from_slice(&b[start..start+n]); } u64::from_le_bytes(a) }
fn collect(root: &Path, dir: &Path, prefix: &str, out: &mut Vec<String>) {
    let Ok(entries) = fs::read_dir(dir) else { return; };
    for e in entries.flatten() { let p=e.path(); if p.is_dir() { collect(root,&p,prefix,out); } else if p.extension().and_then(|x|x.to_str())==Some("sav") { if let Ok(rel)=p.strip_prefix(root) { let k=rel.with_extension("").to_string_lossy().replace('\\',"/"); if prefix.is_empty() || k.starts_with(prefix) { out.push(k); } } } }
}
