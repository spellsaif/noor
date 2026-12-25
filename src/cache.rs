use std::fs;
use std::path::{Path, PathBuf};

const FNV_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0100_0000_01b3;

fn fnv1a_update(hash: &mut u64, bytes: &[u8]) {
    for &b in bytes {
        *hash ^= u64::from(b);
        *hash = hash.wrapping_mul(FNV_PRIME);
    }
}

/// Computes a deterministic fingerprint over compiler version, build configuration,
/// and all loaded module/C-dependency files.
pub fn compute_fingerprint(
    kind: &str,
    entry_path: &Path,
    module_files: &[String],
    extra_c_sources: &[PathBuf],
    extra_flags: &str,
) -> u64 {
    let mut h = FNV_OFFSET_BASIS;
    fnv1a_update(&mut h, env!("CARGO_PKG_VERSION").as_bytes());
    fnv1a_update(&mut h, b"\0");
    if let Ok(exe) = std::env::current_exe()
        && let Ok(meta) = fs::metadata(&exe)
    {
        fnv1a_update(&mut h, &meta.len().to_le_bytes());
        if let Ok(mtime) = meta.modified()
            && let Ok(dur) = mtime.duration_since(std::time::UNIX_EPOCH)
        {
            fnv1a_update(&mut h, &dur.as_secs().to_le_bytes());
            fnv1a_update(&mut h, &dur.subsec_nanos().to_le_bytes());
        }
    }
    fnv1a_update(&mut h, kind.as_bytes());
    fnv1a_update(&mut h, b"\0");
    fnv1a_update(&mut h, extra_flags.as_bytes());
    fnv1a_update(&mut h, b"\0");
    fnv1a_update(&mut h, entry_path.to_string_lossy().as_bytes());
    fnv1a_update(&mut h, b"\0");
    if let Ok(bytes) = fs::read(entry_path) {
        fnv1a_update(&mut h, &(bytes.len() as u64).to_le_bytes());
        fnv1a_update(&mut h, &bytes);
    }
    let mut sorted_mods: Vec<&str> = module_files.iter().map(String::as_str).collect();
    sorted_mods.sort_unstable();
    for mf in sorted_mods {
        fnv1a_update(&mut h, mf.as_bytes());
        fnv1a_update(&mut h, b"\0");
        if let Ok(bytes) = fs::read(mf) {
            fnv1a_update(&mut h, &(bytes.len() as u64).to_le_bytes());
            fnv1a_update(&mut h, &bytes);
        }
    }
    let mut sorted_c: Vec<String> = extra_c_sources
        .iter()
        .map(|p| p.to_string_lossy().into_owned())
        .collect();
    sorted_c.sort_unstable();
    for cf in sorted_c {
        fnv1a_update(&mut h, cf.as_bytes());
        fnv1a_update(&mut h, b"\0");
        if let Ok(bytes) = fs::read(&cf) {
            fnv1a_update(&mut h, &(bytes.len() as u64).to_le_bytes());
            fnv1a_update(&mut h, &bytes);
        }
    }
    h
}

pub fn cache_enabled() -> bool {
    std::env::var("NOOR_NO_CACHE")
        .map(|v| v != "1" && !v.eq_ignore_ascii_case("true"))
        .unwrap_or(true)
}

pub struct IncrementalCache {
    dir: PathBuf,
}

impl IncrementalCache {
    pub fn default_dir() -> Self {
        Self {
            dir: PathBuf::from("build/.noor_cache"),
        }
    }

    pub fn at(dir: PathBuf) -> Self {
        Self { dir }
    }

    fn check_stamp_path(&self, key: u64) -> PathBuf {
        self.dir.join(format!("check_{key:016x}.ok"))
    }

    fn build_stamp_path(&self, artifact: &Path) -> PathBuf {
        let mut h = FNV_OFFSET_BASIS;
        fnv1a_update(&mut h, artifact.to_string_lossy().as_bytes());
        self.dir.join(format!("artifact_{h:016x}.stamp"))
    }

    pub fn is_check_cached(&self, key: u64) -> bool {
        cache_enabled() && self.check_stamp_path(key).is_file()
    }

    pub fn record_check_ok(&self, key: u64) {
        if !cache_enabled() {
            return;
        }
        if fs::create_dir_all(&self.dir).is_ok() {
            let _ = fs::write(self.check_stamp_path(key), b"ok\n");
        }
    }

    pub fn is_build_cached(&self, key: u64, artifact: &Path) -> bool {
        if !cache_enabled() || !artifact.is_file() {
            return false;
        }
        let stamp = self.build_stamp_path(artifact);
        if let Ok(recorded) = fs::read_to_string(stamp) {
            recorded.trim() == format!("{key:016x}")
        } else {
            false
        }
    }

    pub fn record_build_ok(&self, key: u64, artifact: &Path) {
        if !cache_enabled() {
            return;
        }
        if fs::create_dir_all(&self.dir).is_ok() {
            let _ = fs::write(self.build_stamp_path(artifact), format!("{key:016x}\n"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fingerprint_changes_with_flags_and_content() {
        let dir = std::env::temp_dir().join(format!("noor_cache_test_{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        let f = dir.join("main.noor");
        fs::write(&f, "fun main() { println(1); }\n").unwrap();

        let h1 = compute_fingerprint("check", &f, &[], &[], "debug=false");
        let h2 = compute_fingerprint("check", &f, &[], &[], "debug=false");
        let h3 = compute_fingerprint("check", &f, &[], &[], "debug=true");
        assert_eq!(h1, h2);
        assert_ne!(h1, h3);

        fs::write(&f, "fun main() { println(2); }\n").unwrap();
        let h4 = compute_fingerprint("check", &f, &[], &[], "debug=false");
        assert_ne!(h1, h4);

        let cache = IncrementalCache::at(dir.join("cache"));
        assert!(!cache.is_check_cached(h4));
        cache.record_check_ok(h4);
        assert!(cache.is_check_cached(h4));

        assert!(!cache.is_build_cached(h4, &f));
        cache.record_build_ok(h4, &f);
        assert!(cache.is_build_cached(h4, &f));

        let _ = fs::remove_dir_all(&dir);
    }
}
