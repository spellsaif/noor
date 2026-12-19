use std::collections::{BTreeMap, HashMap, HashSet};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackageConfig {
    pub name: String,
    pub version: String,
    pub entry: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BuildConfig {
    pub cc: Option<String>,
    pub allocator: Option<String>,
    pub release: bool,
    pub stdlib: Option<PathBuf>,
    pub link: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CDepsConfig {
    pub sources: Vec<String>,
    pub includes: Vec<String>,
    pub link_linux: Vec<String>,
    pub link_macos: Vec<String>,
    pub link_windows: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DepSpec {
    Path(String),
    Git {
        url: String,
        tag: Option<String>,
        rev: Option<String>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Manifest {
    pub package: PackageConfig,
    pub build: BuildConfig,
    pub c_deps: CDepsConfig,
    pub dependencies: BTreeMap<String, DepSpec>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LockEntry {
    pub name: String,
    pub source: String,
    pub rev: String,
    pub sha256: String,
}

#[derive(Debug, Clone, Default)]
pub struct ResolvedProject {
    pub root_dir: PathBuf,
    pub manifest: Option<Manifest>,
    pub entry_path: PathBuf,
    pub pkg_entries: HashMap<String, PathBuf>,
    pub pkg_dirs: HashMap<String, PathBuf>,
    pub c_sources: Vec<PathBuf>,
    pub c_includes: Vec<PathBuf>,
    pub links: Vec<String>,
}

/// Searches `start_dir` and its ancestors for `noor.toml`.
pub fn find_manifest(start_dir: &Path) -> Option<PathBuf> {
    let mut cur = start_dir.to_path_buf();
    loop {
        let candidate = cur.join("noor.toml");
        if candidate.is_file() {
            return Some(candidate);
        }
        if !cur.pop() {
            return None;
        }
    }
}

pub fn load_manifest(path: &Path) -> Result<Manifest, String> {
    let text = fs::read_to_string(path)
        .map_err(|e| format!("failed to read '{}': {e}", path.display()))?;
    parse_manifest(&text, path)
}

pub fn parse_manifest(text: &str, path: &Path) -> Result<Manifest, String> {
    let mut package = PackageConfig {
        name: "app".to_string(),
        version: "0.1.0".to_string(),
        entry: String::new(),
    };
    let mut build = BuildConfig::default();
    let mut c_deps = CDepsConfig::default();
    let mut dependencies = BTreeMap::new();
    let mut section = String::new();

    for (idx, raw_line) in text.lines().enumerate() {
        let line_no = idx + 1;
        let line = strip_toml_comment(raw_line).trim();
        if line.is_empty() {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            section = line[1..line.len() - 1].trim().to_string();
            continue;
        }
        let Some((k, v)) = line.split_once('=') else {
            return Err(format!(
                "{}:{line_no}: expected 'key = value' or '[section]'",
                path.display()
            ));
        };
        let key = k.trim();
        let val = v.trim();

        match section.as_str() {
            "package" => match key {
                "name" => package.name = parse_toml_string(val, path, line_no)?,
                "version" => package.version = parse_toml_string(val, path, line_no)?,
                "entry" => package.entry = parse_toml_string(val, path, line_no)?,
                other => {
                    return Err(format!(
                        "{}:{line_no}: unknown [package] key '{other}'",
                        path.display()
                    ));
                }
            },
            "build" => match key {
                "cc" => build.cc = Some(parse_toml_string(val, path, line_no)?),
                "allocator" => build.allocator = Some(parse_toml_string(val, path, line_no)?),
                "release" => build.release = parse_toml_bool(val, path, line_no)?,
                "stdlib" => build.stdlib = Some(PathBuf::from(parse_toml_string(val, path, line_no)?)),
                "link" => build.link = parse_toml_string_array(val, path, line_no)?,
                other => {
                    return Err(format!(
                        "{}:{line_no}: unknown [build] key '{other}'",
                        path.display()
                    ));
                }
            },
            "c_deps" => match key {
                "sources" => c_deps.sources = parse_toml_string_array(val, path, line_no)?,
                "includes" => c_deps.includes = parse_toml_string_array(val, path, line_no)?,
                other => {
                    return Err(format!(
                        "{}:{line_no}: unknown [c_deps] key '{other}'",
                        path.display()
                    ));
                }
            },
            "c_deps.link" => match key {
                "linux" => c_deps.link_linux = parse_toml_string_array(val, path, line_no)?,
                "macos" => c_deps.link_macos = parse_toml_string_array(val, path, line_no)?,
                "windows" => c_deps.link_windows = parse_toml_string_array(val, path, line_no)?,
                other => {
                    return Err(format!(
                        "{}:{line_no}: unknown [c_deps.link] key '{other}'",
                        path.display()
                    ));
                }
            },
            "dependencies" => {
                let dep = parse_dep_spec(val, path, line_no)?;
                dependencies.insert(key.to_string(), dep);
            }
            other => {
                return Err(format!(
                    "{}:{line_no}: unknown section '[{other}]'",
                    path.display()
                ));
            }
        }
    }

    if package.entry.is_empty() {
        let dir = path.parent().unwrap_or_else(|| Path::new("."));
        package.entry = if dir.join("src/main.noor").is_file() {
            "src/main.noor".to_string()
        } else if dir.join("src/lib.noor").is_file() {
            "src/lib.noor".to_string()
        } else {
            "src/main.noor".to_string()
        };
    }

    Ok(Manifest {
        package,
        build,
        c_deps,
        dependencies,
    })
}

fn strip_toml_comment(line: &str) -> &str {
    let mut in_str = false;
    let mut esc = false;
    for (i, ch) in line.char_indices() {
        if esc {
            esc = false;
            continue;
        }
        if ch == '\\' && in_str {
            esc = true;
            continue;
        }
        if ch == '"' {
            in_str = !in_str;
        } else if ch == '#' && !in_str {
            return &line[..i];
        }
    }
    line
}

fn parse_toml_string(val: &str, path: &Path, line_no: usize) -> Result<String, String> {
    if val.len() >= 2 && val.starts_with('"') && val.ends_with('"') {
        Ok(val[1..val.len() - 1].replace("\\\"", "\"").replace("\\\\", "\\"))
    } else {
        Err(format!(
            "{}:{line_no}: expected string literal, found '{val}'",
            path.display()
        ))
    }
}

fn parse_toml_bool(val: &str, path: &Path, line_no: usize) -> Result<bool, String> {
    match val {
        "true" => Ok(true),
        "false" => Ok(false),
        _ => Err(format!(
            "{}:{line_no}: expected boolean 'true' or 'false', found '{val}'",
            path.display()
        )),
    }
}

fn parse_toml_string_array(val: &str, path: &Path, line_no: usize) -> Result<Vec<String>, String> {
    let t = val.trim();
    if !t.starts_with('[') || !t.ends_with(']') {
        return Err(format!(
            "{}:{line_no}: expected string array [...], found '{val}'",
            path.display()
        ));
    }
    let inner = t[1..t.len() - 1].trim();
    if inner.is_empty() {
        return Ok(Vec::new());
    }
    let mut out = Vec::new();
    for item in split_top_level_commas(inner) {
        let item = item.trim();
        if item.is_empty() {
            continue;
        }
        out.push(parse_toml_string(item, path, line_no)?);
    }
    Ok(out)
}

fn parse_dep_spec(val: &str, path: &Path, line_no: usize) -> Result<DepSpec, String> {
    let t = val.trim();
    if !t.starts_with('{') || !t.ends_with('}') {
        return Err(format!(
            "{}:{line_no}: dependency must be an inline table {{ path = \"...\" }} or {{ git = \"...\", tag = \"...\" }}",
            path.display()
        ));
    }
    let inner = t[1..t.len() - 1].trim();
    let mut dep_path: Option<String> = None;
    let mut git_url: Option<String> = None;
    let mut tag: Option<String> = None;
    let mut rev: Option<String> = None;

    for pair in split_top_level_commas(inner) {
        let pair = pair.trim();
        if pair.is_empty() {
            continue;
        }
        let Some((k, v)) = pair.split_once('=') else {
            return Err(format!(
                "{}:{line_no}: expected key = value inside dependency table",
                path.display()
            ));
        };
        let k = k.trim();
        let v = parse_toml_string(v.trim(), path, line_no)?;
        match k {
            "path" => dep_path = Some(v),
            "git" => git_url = Some(v),
            "tag" => tag = Some(v),
            "rev" => rev = Some(v),
            other => {
                return Err(format!(
                    "{}:{line_no}: unknown dependency key '{other}'",
                    path.display()
                ));
            }
        }
    }

    match (dep_path, git_url) {
        (Some(p), None) => Ok(DepSpec::Path(p)),
        (None, Some(url)) => Ok(DepSpec::Git { url, tag, rev }),
        _ => Err(format!(
            "{}:{line_no}: dependency must specify exactly one of 'path' or 'git'",
            path.display()
        )),
    }
}

fn split_top_level_commas(s: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut start = 0;
    let mut in_str = false;
    let mut esc = false;
    for (i, ch) in s.char_indices() {
        if esc {
            esc = false;
            continue;
        }
        if ch == '\\' && in_str {
            esc = true;
            continue;
        }
        if ch == '"' {
            in_str = !in_str;
        } else if ch == ',' && !in_str {
            parts.push(&s[start..i]);
            start = i + 1;
        }
    }
    parts.push(&s[start..]);
    parts
}

/// Resolves a `noor.toml` project, verifying/updating `noor.lock` and collecting transitive C deps.
pub fn resolve_project(manifest_path: &Path) -> Result<ResolvedProject, String> {
    let manifest_abs = fs::canonicalize(manifest_path)
        .map_err(|e| format!("failed to resolve '{}': {e}", manifest_path.display()))?;
    let root_dir = manifest_abs
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .to_path_buf();
    let manifest = load_manifest(&manifest_abs)?;
    let entry_path = root_dir.join(&manifest.package.entry);

    let lock_path = root_dir.join("noor.lock");
    let mut lock_map = if lock_path.is_file() {
        parse_lockfile(&lock_path)?
    } else {
        BTreeMap::new()
    };

    let mut project = ResolvedProject {
        root_dir: root_dir.clone(),
        manifest: Some(manifest.clone()),
        entry_path,
        pkg_entries: HashMap::new(),
        pkg_dirs: HashMap::new(),
        c_sources: Vec::new(),
        c_includes: Vec::new(),
        links: Vec::new(),
    };

    let mut visiting = HashSet::new();
    let mut visited = HashSet::new();
    collect_c_deps(&root_dir, &manifest, &mut project);

    let mut lock_dirty = false;
    resolve_deps_rec(
        &root_dir,
        &manifest,
        &mut lock_map,
        &mut lock_dirty,
        &mut visiting,
        &mut visited,
        &mut project,
    )?;

    if lock_dirty || (!lock_map.is_empty() && !lock_path.is_file()) {
        write_lockfile(&lock_path, &lock_map)?;
    }

    Ok(project)
}

fn resolve_deps_rec(
    cur_dir: &Path,
    manifest: &Manifest,
    lock_map: &mut BTreeMap<String, LockEntry>,
    lock_dirty: &mut bool,
    visiting: &mut HashSet<String>,
    visited: &mut HashSet<PathBuf>,
    project: &mut ResolvedProject,
) -> Result<(), String> {
    for (dep_name, spec) in &manifest.dependencies {
        if !visiting.insert(dep_name.clone()) {
            return Err(format!("dependency cycle detected involving '{dep_name}'"));
        }

        let (dep_dir, source_id, rev, is_git) = match spec {
            DepSpec::Path(rel) => {
                let p = cur_dir.join(rel);
                let canon = fs::canonicalize(&p).map_err(|e| {
                    format!(
                        "dependency '{dep_name}' path '{}' not found: {e}",
                        p.display()
                    )
                })?;
                (canon, format!("path:{rel}"), String::new(), false)
            }
            DepSpec::Git { url, tag, rev } => {
                let (dir, resolved_rev) = fetch_or_use_git_dep(dep_name, url, tag.as_deref(), rev.as_deref())?;
                let src = match (tag, rev) {
                    (Some(t), _) => format!("git:{url}@{t}"),
                    (None, Some(r)) => format!("git:{url}#{r}"),
                    _ => format!("git:{url}"),
                };
                (dir, src, resolved_rev, true)
            }
        };

        let digest = hash_package_dir(&dep_dir)?;
        if let Some(existing) = lock_map.get(dep_name) {
            if is_git && existing.source == source_id && existing.sha256 != digest {
                return Err(format!(
                    "integrity check failed for '{dep_name}' ({source_id}): expected sha256 {}, got {digest}",
                    existing.sha256
                ));
            }
            if existing.source != source_id || existing.sha256 != digest || existing.rev != rev {
                lock_map.insert(
                    dep_name.clone(),
                    LockEntry {
                        name: dep_name.clone(),
                        source: source_id,
                        rev,
                        sha256: digest,
                    },
                );
                *lock_dirty = true;
            }
        } else {
            lock_map.insert(
                dep_name.clone(),
                LockEntry {
                    name: dep_name.clone(),
                    source: source_id,
                    rev,
                    sha256: digest,
                },
            );
            *lock_dirty = true;
        }

        let dep_manifest_path = dep_dir.join("noor.toml");
        let dep_manifest = if dep_manifest_path.is_file() {
            load_manifest(&dep_manifest_path)?
        } else {
            let entry = if dep_dir.join("src/lib.noor").is_file() {
                "src/lib.noor"
            } else {
                "lib.noor"
            };
            Manifest {
                package: PackageConfig {
                    name: dep_name.clone(),
                    version: "0.1.0".to_string(),
                    entry: entry.to_string(),
                },
                build: BuildConfig::default(),
                c_deps: CDepsConfig::default(),
                dependencies: BTreeMap::new(),
            }
        };

        let dep_entry = dep_dir.join(&dep_manifest.package.entry);
        project.pkg_entries.insert(dep_name.clone(), dep_entry);
        project.pkg_dirs.insert(dep_name.clone(), dep_dir.clone());

        if visited.insert(dep_dir.clone()) {
            collect_c_deps(&dep_dir, &dep_manifest, project);
            resolve_deps_rec(
                &dep_dir,
                &dep_manifest,
                lock_map,
                lock_dirty,
                visiting,
                visited,
                project,
            )?;
        }

        visiting.remove(dep_name);
    }
    Ok(())
}

fn collect_c_deps(dir: &Path, manifest: &Manifest, project: &mut ResolvedProject) {
    for src in &manifest.c_deps.sources {
        let p = dir.join(src);
        if !project.c_sources.contains(&p) {
            project.c_sources.push(p);
        }
    }
    for inc in &manifest.c_deps.includes {
        let p = dir.join(inc);
        if !project.c_includes.contains(&p) {
            project.c_includes.push(p);
        }
    }
    let os_links = if cfg!(target_os = "windows") {
        &manifest.c_deps.link_windows
    } else if cfg!(target_os = "macos") {
        &manifest.c_deps.link_macos
    } else {
        &manifest.c_deps.link_linux
    };
    for l in manifest.build.link.iter().chain(os_links.iter()) {
        if !project.links.contains(l) {
            project.links.push(l.clone());
        }
    }
}

fn pkg_cache_root() -> Result<PathBuf, String> {
    if let Some(dir) = env::var_os("NOOR_PKG_DIR").filter(|v| !v.is_empty()) {
        return Ok(PathBuf::from(dir));
    }
    let home = env::var_os("HOME")
        .or_else(|| env::var_os("USERPROFILE"))
        .ok_or_else(|| "cannot locate HOME/USERPROFILE for ~/.noor/pkg cache".to_string())?;
    Ok(PathBuf::from(home).join(".noor").join("pkg"))
}

pub(crate) fn validate_dep_name(name: &str) -> Result<(), String> {
    if name.is_empty()
        || name == "."
        || name == ".."
        || !name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    {
        return Err(format!(
            "invalid dependency name '{name}': must be non-empty ASCII [A-Za-z0-9_-] without path separators"
        ));
    }
    Ok(())
}

pub(crate) fn validate_git_arg(label: &str, value: &str) -> Result<(), String> {
    if value.is_empty() || value.starts_with('-') || value.contains(' ') {
        return Err(format!(
            "invalid git {label} '{value}': must be non-empty and must not start with '-'"
        ));
    }
    Ok(())
}

fn fetch_or_use_git_dep(
    name: &str,
    url: &str,
    tag: Option<&str>,
    rev: Option<&str>,
) -> Result<(PathBuf, String), String> {
    validate_dep_name(name)?;
    validate_git_arg("url", url)?;
    if let Some(t) = tag {
        validate_git_arg("tag", t)?;
    }
    if let Some(r) = rev {
        validate_git_arg("rev", r)?;
    }
    let cache_root = pkg_cache_root()?;
    fs::create_dir_all(&cache_root)
        .map_err(|e| format!("failed to create '{}': {e}", cache_root.display()))?;
    let key = format!("{name}:{url}:{}:{}", tag.unwrap_or(""), rev.unwrap_or(""));
    let key_hash = sha256_hex(key.as_bytes());
    let dest = cache_root.join(format!("{name}-{}", &key_hash[..12]));

    if !dest.exists() {
        let mut cmd = Command::new("git");
        cmd.arg("clone");
        if let Some(t) = tag {
            cmd.args(["--depth", "1", "--branch", t]);
        }
        cmd.arg("--").arg(url).arg(&dest);
        let status = cmd
            .status()
            .map_err(|e| format!("failed to run git clone for '{name}': {e}"))?;
        if !status.success() {
            return Err(format!("git clone failed for dependency '{name}' ({url})"));
        }
        if let Some(r) = rev {
            let co = Command::new("git")
                .args(["-C", dest.to_str().unwrap_or(""), "checkout", r])
                .status()
                .map_err(|e| format!("failed to checkout rev '{r}' for '{name}': {e}"))?;
            if !co.success() {
                return Err(format!("git checkout '{r}' failed for '{name}'"));
            }
        }
    }

    let head = Command::new("git")
        .args(["-C", dest.to_str().unwrap_or(""), "rev-parse", "HEAD"])
        .output()
        .map_err(|e| format!("failed to read git HEAD for '{name}': {e}"))?;
    let resolved_rev = String::from_utf8_lossy(&head.stdout).trim().to_string();
    Ok((dest, resolved_rev))
}

fn parse_lockfile(path: &Path) -> Result<BTreeMap<String, LockEntry>, String> {
    let text = fs::read_to_string(path)
        .map_err(|e| format!("failed to read '{}': {e}", path.display()))?;
    let mut map = BTreeMap::new();
    let mut cur_name = String::new();
    let mut cur_source = String::new();
    let mut cur_rev = String::new();
    let mut cur_sha = String::new();
    let mut in_pkg = false;

    let flush = |in_pkg: bool,
                 name: &mut String,
                 source: &mut String,
                 rev: &mut String,
                 sha: &mut String,
                 map: &mut BTreeMap<String, LockEntry>| {
        if in_pkg && !name.is_empty() {
            map.insert(
                name.clone(),
                LockEntry {
                    name: name.clone(),
                    source: source.clone(),
                    rev: rev.clone(),
                    sha256: sha.clone(),
                },
            );
        }
        name.clear();
        source.clear();
        rev.clear();
        sha.clear();
    };

    for (idx, raw) in text.lines().enumerate() {
        let line_no = idx + 1;
        let line = strip_toml_comment(raw).trim();
        if line.is_empty() {
            continue;
        }
        if line == "[[package]]" {
            flush(
                in_pkg,
                &mut cur_name,
                &mut cur_source,
                &mut cur_rev,
                &mut cur_sha,
                &mut map,
            );
            in_pkg = true;
            continue;
        }
        if let Some((k, v)) = line.split_once('=') {
            let val = parse_toml_string(v.trim(), path, line_no)?;
            match k.trim() {
                "name" => cur_name = val,
                "source" => cur_source = val,
                "rev" => cur_rev = val,
                "sha256" => cur_sha = val,
                _ => {}
            }
        }
    }
    flush(
        in_pkg,
        &mut cur_name,
        &mut cur_source,
        &mut cur_rev,
        &mut cur_sha,
        &mut map,
    );
    Ok(map)
}

fn write_lockfile(path: &Path, lock_map: &BTreeMap<String, LockEntry>) -> Result<(), String> {
    let mut out = String::from("# Auto-generated by Noor. Do not edit manually.\n\n");
    for entry in lock_map.values() {
        out.push_str("[[package]]\n");
        out.push_str(&format!("name = \"{}\"\n", entry.name));
        out.push_str(&format!("source = \"{}\"\n", entry.source));
        if !entry.rev.is_empty() {
            out.push_str(&format!("rev = \"{}\"\n", entry.rev));
        }
        out.push_str(&format!("sha256 = \"{}\"\n\n", entry.sha256));
    }
    fs::write(path, out).map_err(|e| format!("failed to write '{}': {e}", path.display()))
}

fn hash_package_dir(root: &Path) -> Result<String, String> {
    let mut files = Vec::new();
    collect_files_sorted(root, root, &mut files)?;
    files.sort();
    let mut buf = Vec::new();
    for rel in files {
        buf.extend_from_slice(rel.as_bytes());
        buf.push(0);
        let bytes = fs::read(root.join(&rel))
            .map_err(|e| format!("failed to hash '{}': {e}", rel))?;
        buf.extend_from_slice(&(bytes.len() as u64).to_le_bytes());
        buf.extend_from_slice(&bytes);
    }
    Ok(sha256_hex(&buf))
}

fn collect_files_sorted(root: &Path, dir: &Path, out: &mut Vec<String>) -> Result<(), String> {
    let entries = fs::read_dir(dir)
        .map_err(|e| format!("failed to read dir '{}': {e}", dir.display()))?;
    for entry in entries {
        let entry = entry.map_err(|e| format!("dir entry error: {e}"))?;
        let p = entry.path();
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        if name_str.starts_with('.') || name_str == "build" || name_str == "target" {
            continue;
        }
        if p.is_dir() {
            collect_files_sorted(root, &p, out)?;
        } else if matches!(
            p.extension().and_then(|e| e.to_str()),
            Some("noor" | "c" | "h" | "toml")
        ) {
            let rel = p
                .strip_prefix(root)
                .unwrap_or(&p)
                .to_string_lossy()
                .replace('\\', "/");
            out.push(rel);
        }
    }
    Ok(())
}

/// Minimal pure-Rust SHA-256 (zero external crates).
pub fn sha256_hex(data: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let mut padded = data.to_vec();
    let bit_len = (data.len() as u64).wrapping_mul(8);
    padded.push(0x80);
    while (padded.len() % 64) != 56 {
        padded.push(0);
    }
    padded.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in padded.as_chunks::<64>().0 {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                chunk[i * 4],
                chunk[i * 4 + 1],
                chunk[i * 4 + 2],
                chunk[i * 4 + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }
        for (idx, v) in [a, b, c, d, e, f, g, hh].iter().enumerate() {
            h[idx] = h[idx].wrapping_add(*v);
        }
    }
    let mut out = String::with_capacity(64);
    for word in h {
        use std::fmt::Write;
        let _ = write!(out, "{word:08x}");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_manifest_and_computes_sha256() {
        let toml = r#"
            [package]
            name = "demo"
            version = "0.2.0"
            entry = "src/main.noor"

            [build]
            cc = "clang"
            release = true
            link = ["m"]

            [c_deps]
            sources = ["c/shim.c"]
            includes = ["c"]

            [c_deps.link]
            linux = ["dl"]

            [dependencies]
            mylib = { path = "../mylib" }
            netlib = { git = "https://example.com/net.git", tag = "v1.0.0" }
        "#;
        let m = parse_manifest(toml, Path::new("noor.toml")).expect("parse manifest");
        assert_eq!(m.package.name, "demo");
        assert_eq!(m.build.cc.as_deref(), Some("clang"));
        assert!(m.build.release);
        assert_eq!(m.c_deps.sources, vec!["c/shim.c"]);
        assert_eq!(m.c_deps.link_linux, vec!["dl"]);
        assert_eq!(
            m.dependencies.get("mylib"),
            Some(&DepSpec::Path("../mylib".to_string()))
        );
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn rejects_manifest_git_flag_injection_and_path_traversal() {
        assert!(validate_dep_name("good_dep-1").is_ok());
        assert!(validate_dep_name("").is_err());
        assert!(validate_dep_name(".").is_err());
        assert!(validate_dep_name("..").is_err());
        assert!(validate_dep_name("../evil").is_err());
        assert!(validate_dep_name("a/b").is_err());
        assert!(validate_dep_name("a\\b").is_err());

        assert!(validate_git_arg("url", "https://example.com/repo.git").is_ok());
        assert!(validate_git_arg("url", "--upload-pack=touch /tmp/pwn").is_err());
        assert!(validate_git_arg("tag", "-v1.0").is_err());
        assert!(validate_git_arg("rev", "--orphan").is_err());
        assert!(validate_git_arg("rev", "").is_err());
    }
}
