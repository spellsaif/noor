use std::collections::{HashMap, HashSet};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use crate::ast::{
    Block, CallArg, EnumDef, Expr, ExprKind, ExternFunc, FieldDef, Function, GenericParam,
    ImplBlock, ImportBinding, MatchArm, Param, Pattern, PatternKind, Program, Span, Stmt, StructDef,
    StructFieldInit, TestBlock, TraitDef, TraitMethodSig, TypeRef, TypeRefKind, VariantDef,
};
use crate::{lexer, parser};

#[derive(Debug, Clone, Default)]
pub struct LoadOptions {
    pub stdlib_dir: Option<PathBuf>,
    pub pkg_entries: HashMap<String, PathBuf>,
    pub pkg_dirs: HashMap<String, PathBuf>,
}

const EMBEDDED_STD: &[(&str, &str)] = &[
    ("net", include_str!("../std/net.noor")),
    ("http", include_str!("../std/http.noor")),
    ("json", include_str!("../std/json.noor")),
    ("path", include_str!("../std/path.noor")),
    ("time", include_str!("../std/time.noor")),
    ("fs", include_str!("../std/fs.noor")),
    ("io", include_str!("../std/io.noor")),
    ("env", include_str!("../std/env.noor")),
    ("process", include_str!("../std/process.noor")),
    ("math", include_str!("../std/math.noor")),
    ("rand", include_str!("../std/rand.noor")),
    ("bytes", include_str!("../std/bytes.noor")),
    ("prop", include_str!("../std/prop.noor")),
    ("caps", include_str!("../std/caps.noor")),
    ("sim", include_str!("../std/sim.noor")),
    ("string", include_str!("../std/string.noor")),
    ("cli", include_str!("../std/cli.noor")),
    ("crypto", include_str!("../std/crypto.noor")),
    ("csv", include_str!("../std/csv.noor")),
    ("log", include_str!("../std/log.noor")),
    ("tls", include_str!("../std/tls.noor")),
];

pub fn embedded_stdlib_source(name: &str) -> Option<&'static str> {
    let key = name.strip_prefix("std/").unwrap_or(name);
    let key = key.strip_suffix(".noor").unwrap_or(key);
    EMBEDDED_STD.iter().find(|(k, _)| *k == key).map(|(_, src)| *src)
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum ModuleId {
    Disk(PathBuf),
    Std(String),
}

struct ParsedModule {
    label: String,
    program: Program,
    dep_indices: Vec<usize>,
}

struct ModuleExports {
    traits: HashMap<String, String>,
    structs: HashMap<String, String>,
    enums: HashMap<String, String>,
    funcs: HashMap<String, String>,
    externs: HashMap<String, String>,
    consts: HashMap<String, String>,
}

struct ModuleScope<'a> {
    exports: &'a [ModuleExports],
    namespaces: HashMap<String, usize>,
    direct_traits: HashMap<String, String>,
    direct_types: HashMap<String, String>,
    direct_funcs: HashMap<String, String>,
    direct_externs: HashMap<String, String>,
    direct_consts: HashMap<String, String>,
}

pub fn load_program_from_file_with_options(
    entry_path: &Path,
    opts: &LoadOptions,
) -> Result<Program, String> {
    let mut modules: Vec<ParsedModule> = Vec::new();
    let mut index_by_id: HashMap<ModuleId, usize> = HashMap::new();
    let mut stack: Vec<ModuleId> = Vec::new();

    load_disk_module(
        entry_path,
        opts,
        &mut stack,
        &mut index_by_id,
        &mut modules,
    )?;

    link_modules(modules)
}

pub fn load_program_from_source(
    entry_path: Option<&Path>,
    source: &str,
    opts: &LoadOptions,
) -> Result<Program, String> {
    let mut modules: Vec<ParsedModule> = Vec::new();
    let mut index_by_id: HashMap<ModuleId, usize> = HashMap::new();
    let mut stack: Vec<ModuleId> = Vec::new();

    let (id, label, base_dir) = match entry_path {
        Some(p) => {
            let resolved = fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
            let dir = resolved.parent().map(|d| d.to_path_buf());
            let lbl = resolved.display().to_string();
            (ModuleId::Disk(resolved), lbl, dir)
        }
        None => (
            ModuleId::Disk(PathBuf::from("<memory>")),
            "<memory>".to_string(),
            None,
        ),
    };

    parse_and_recurse(
        id,
        label,
        base_dir,
        source,
        opts,
        &mut stack,
        &mut index_by_id,
        &mut modules,
    )?;

    link_modules(modules)
}

fn load_disk_module(
    path: &Path,
    opts: &LoadOptions,
    stack: &mut Vec<ModuleId>,
    index_by_id: &mut HashMap<ModuleId, usize>,
    modules: &mut Vec<ParsedModule>,
) -> Result<usize, String> {
    let canonical = fs::canonicalize(path)
        .map_err(|e| format!("Could not resolve module '{}': {e}", path.display()))?;
    let id = ModuleId::Disk(canonical.clone());
    if stack.contains(&id) {
        return Err(format!(
            "import cycle detected involving '{}'",
            canonical.display()
        ));
    }
    if let Some(&existing) = index_by_id.get(&id) {
        return Ok(existing);
    }

    let source = fs::read_to_string(&canonical)
        .map_err(|e| format!("Could not read '{}': {e}", canonical.display()))?;
    let label = canonical.display().to_string();
    let base_dir = canonical.parent().map(|p| p.to_path_buf());
    parse_and_recurse(id, label, base_dir, &source, opts, stack, index_by_id, modules)
}

fn load_std_module(
    std_name: &str,
    opts: &LoadOptions,
    stack: &mut Vec<ModuleId>,
    index_by_id: &mut HashMap<ModuleId, usize>,
    modules: &mut Vec<ParsedModule>,
) -> Result<usize, String> {
    let rel = normalize_std_name(std_name)?;

    if let Some(dir) = &opts.stdlib_dir {
        let p = resolve_std_file_in_dir(dir, &rel, "--stdlib")?;
        return load_disk_module(&p, opts, stack, index_by_id, modules);
    }

    if let Some(env_dir) = env::var_os("NOOR_STDLIB").filter(|v| !v.is_empty()) {
        let p = resolve_std_file_in_dir(Path::new(&env_dir), &rel, "NOOR_STDLIB")?;
        return load_disk_module(&p, opts, stack, index_by_id, modules);
    }

    if let Some(exe_path) = disk_std_candidate(&rel) {
        return load_disk_module(&exe_path, opts, stack, index_by_id, modules);
    }

    let Some(&(_, embedded_src)) = EMBEDDED_STD.iter().find(|(name, _)| *name == rel) else {
        return Err(format!("unknown standard library module 'std/{rel}'"));
    };

    let id = ModuleId::Std(rel.clone());
    if stack.contains(&id) {
        return Err(format!("import cycle detected involving 'std/{rel}'"));
    }
    if let Some(&existing) = index_by_id.get(&id) {
        return Ok(existing);
    }

    let label = format!("std/{rel}");
    parse_and_recurse(
        id,
        label,
        None,
        embedded_src,
        opts,
        stack,
        index_by_id,
        modules,
    )
}

fn normalize_std_name(raw: &str) -> Result<String, String> {
    let trimmed = raw.strip_suffix(".noor").unwrap_or(raw);
    if trimmed.is_empty()
        || trimmed.starts_with('/')
        || trimmed.contains('\\')
        || trimmed.split('/').any(|seg| seg.is_empty() || seg == "." || seg == "..")
    {
        return Err(format!("invalid standard library module path 'std/{raw}'"));
    }
    Ok(trimmed.to_string())
}

fn resolve_package_import(raw: &str, opts: &LoadOptions) -> Option<PathBuf> {
    if raw.ends_with(".noor") || raw.starts_with("./") || raw.starts_with("../") {
        return None;
    }
    if let Some((pkg, rest)) = raw.split_once('/') {
        let dir = opts.pkg_dirs.get(pkg)?;
        let rel = rest.strip_suffix(".noor").unwrap_or(rest);
        let in_src = dir.join("src").join(format!("{rel}.noor"));
        if in_src.is_file() {
            return Some(in_src);
        }
        let in_root = dir.join(format!("{rel}.noor"));
        if in_root.is_file() {
            return Some(in_root);
        }
        None
    } else {
        opts.pkg_entries.get(raw).cloned()
    }
}

fn resolve_std_file_in_dir(dir: &Path, rel: &str, source_name: &str) -> Result<PathBuf, String> {
    let candidate = dir.join(format!("{rel}.noor"));
    if candidate.is_file() {
        Ok(candidate)
    } else {
        Err(format!(
            "standard library module 'std/{rel}' not found at '{}' ({source_name})",
            candidate.display()
        ))
    }
}

fn disk_std_candidate(rel: &str) -> Option<PathBuf> {
    let exe = env::current_exe().ok()?;
    let exe_dir = exe.parent()?;
    let candidates = [
        exe_dir.join("std").join(format!("{rel}.noor")),
        exe_dir
            .join("..")
            .join("share")
            .join("noor")
            .join("std")
            .join(format!("{rel}.noor")),
    ];
    candidates.into_iter().find(|p| p.is_file())
}

#[allow(clippy::too_many_arguments)]
fn parse_and_recurse(
    id: ModuleId,
    label: String,
    base_dir: Option<PathBuf>,
    source: &str,
    opts: &LoadOptions,
    stack: &mut Vec<ModuleId>,
    index_by_id: &mut HashMap<ModuleId, usize>,
    modules: &mut Vec<ParsedModule>,
) -> Result<usize, String> {
    stack.push(id.clone());

    let tokens = lexer::tokenize(source).map_err(|e| format!("{label}: {e}"))?;
    let prog = parser::parse(tokens).map_err(|e| format!("{label}: {e}"))?;

    let mut dep_indices = Vec::with_capacity(prog.imports.len());
    for imp in &prog.imports {
        let dep_idx = if let Some(std_name) = imp.path.strip_prefix("std/") {
            load_std_module(std_name, opts, stack, index_by_id, modules)
        } else if let Some(pkg_path) = resolve_package_import(&imp.path, opts) {
            load_disk_module(&pkg_path, opts, stack, index_by_id, modules)
        } else if let Some(base) = &base_dir {
            let mut dep_path = base.join(&imp.path);
            if !dep_path.is_file() && dep_path.extension().is_none() {
                let with_ext = dep_path.with_extension("noor");
                if with_ext.is_file() {
                    dep_path = with_ext;
                }
            }
            load_disk_module(&dep_path, opts, stack, index_by_id, modules)
        } else {
            Err(format!(
                "standard library module '{label}' cannot perform non-std relative import '{}'",
                imp.path
            ))
        }
        .map_err(|e| {
            format!(
                "{label}:{}:{}: failed to import '{}': {e}",
                imp.span.line, imp.span.col, imp.path
            )
        })?;
        dep_indices.push(dep_idx);
    }

    stack.pop();

    let idx = modules.len();
    index_by_id.insert(id.clone(), idx);
    modules.push(ParsedModule {
        label,
        program: prog,
        dep_indices,
    });
    Ok(idx)
}

fn derive_default_namespace(path: &str, span: Span, module_label: &str) -> Result<String, String> {
    let trimmed = path.strip_suffix(".noor").unwrap_or(path);
    let last_seg = trimmed.rsplit(['/', '\\']).next().unwrap_or("");
    if is_valid_ident(last_seg) {
        Ok(last_seg.to_string())
    } else {
        Err(format!(
            "{module_label}:{}:{}: cannot derive namespace identifier from import path '{path}'; add `as <alias>`",
            span.line, span.col
        ))
    }
}

fn is_valid_ident(s: &str) -> bool {
    let mut chars = s.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    (first.is_ascii_alphabetic() || first == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn internal_symbol_name(mod_idx: usize, name: &str) -> String {
    if mod_idx == 0 {
        name.to_string()
    } else {
        format!("__noor_m{mod_idx}_{name}")
    }
}

fn is_builtin_type_name(name: &str) -> bool {
    matches!(
        name,
        "Int"
            | "CInt"
            | "CUsize"
            | "Float"
            | "Bool"
            | "String"
            | "Void"
            | "Span"
            | "Arena"
            | "Ptr"
            | "CStr"
            | "File"
            | "List"
            | "Map"
            | "Pool"
            | "Handle"
            | "Shared"
            | "Weak"
            | "Mutex"
            | "RwLock"
            | "Thread"
            | "Channel"
            | "Sender"
            | "Receiver"
            | "Option"
            | "Result"
    )
}

fn is_builtin_func_name(name: &str) -> bool {
    matches!(
        name,
        "print" | "println" | "spawn_thread" | "read_file" | "write_file" | "read_line" | "args" | "__noor_json_encode" | "__noor_json_decode_value"
    )
}

fn build_exports(modules: &[ParsedModule]) -> Vec<ModuleExports> {
    modules
        .iter()
        .enumerate()
        .map(|(idx, m)| {
            let mut structs = HashMap::new();
            for s in &m.program.structs {
                structs.insert(s.name.clone(), internal_symbol_name(idx, &s.name));
            }
            let mut enums = HashMap::new();
            for e in &m.program.enums {
                enums.insert(e.name.clone(), internal_symbol_name(idx, &e.name));
            }
            let mut funcs = HashMap::new();
            for f in &m.program.functions {
                funcs.insert(f.name.clone(), internal_symbol_name(idx, &f.name));
            }
            let mut externs = HashMap::new();
            for ext in &m.program.externs {
                externs.insert(ext.name.clone(), ext.name.clone());
            }
            ModuleExports {
                traits: HashMap::new(),
                structs,
                enums,
                funcs,
                externs,
                consts: HashMap::new(),
            }
        })
        .collect()
}

fn build_module_scope<'a>(
    mod_idx: usize,
    m: &ParsedModule,
    exports: &'a [ModuleExports],
) -> Result<ModuleScope<'a>, String> {
    let mut namespaces: HashMap<String, usize> = HashMap::new();
    let mut direct_traits: HashMap<String, String> = HashMap::new();
    let mut direct_types: HashMap<String, String> = HashMap::new();
    let mut direct_funcs: HashMap<String, String> = HashMap::new();
    let mut direct_externs: HashMap<String, String> = HashMap::new();
    let mut direct_consts: HashMap<String, String> = HashMap::new();

    // Own module definitions take priority in the module's local scope.
    let own = &exports[mod_idx];
    for (k, v) in &own.traits {
        direct_traits.insert(k.clone(), v.clone());
    }
    for (k, v) in &own.structs {
        direct_types.insert(k.clone(), v.clone());
    }
    for (k, v) in &own.enums {
        direct_types.insert(k.clone(), v.clone());
    }
    for (k, v) in &own.funcs {
        direct_funcs.insert(k.clone(), v.clone());
    }
    for (k, v) in &own.externs {
        direct_externs.insert(k.clone(), v.clone());
    }
    for (k, v) in &own.consts {
        direct_consts.insert(k.clone(), v.clone());
    }

    for (imp, &dep_idx) in m.program.imports.iter().zip(m.dep_indices.iter()) {
        let dep = &exports[dep_idx];
        match &imp.binding {
            ImportBinding::Default => {
                let ns = derive_default_namespace(&imp.path, imp.span, &m.label)?;
                if let Some(&prev) = namespaces.get(&ns) {
                    if prev != dep_idx {
                        return Err(format!(
                            "{}:{}:{}: duplicate import namespace '{ns}'; use `as <alias>` to disambiguate",
                            m.label, imp.span.line, imp.span.col
                        ));
                    }
                } else {
                    namespaces.insert(ns, dep_idx);
                }
            }
            ImportBinding::Alias(alias) => {
                if let Some(&prev) = namespaces.get(alias) {
                    if prev != dep_idx {
                        return Err(format!(
                            "{}:{}:{}: duplicate import namespace '{alias}'",
                            m.label, imp.span.line, imp.span.col
                        ));
                    }
                } else {
                    namespaces.insert(alias.clone(), dep_idx);
                }
            }
            ImportBinding::Items(items) => {
                for sym in items {
                    if let Some(internal) = dep.traits.get(sym) {
                        if let Some(existing) = direct_traits.get(sym) {
                            if existing != internal {
                                return Err(format!(
                                    "{}:{}:{}: imported trait '{sym}' conflicts with another definition in this module",
                                    m.label, imp.span.line, imp.span.col
                                ));
                            }
                        } else {
                            direct_traits.insert(sym.clone(), internal.clone());
                        }
                    } else if let Some(internal) = dep.structs.get(sym).or_else(|| dep.enums.get(sym)) {
                        if let Some(existing) = direct_types.get(sym) {
                            if existing != internal {
                                return Err(format!(
                                    "{}:{}:{}: imported type '{sym}' conflicts with another definition in this module",
                                    m.label, imp.span.line, imp.span.col
                                ));
                            }
                        } else {
                            direct_types.insert(sym.clone(), internal.clone());
                        }
                    } else if let Some(internal) = dep.funcs.get(sym) {
                        if let Some(existing) = direct_funcs.get(sym) {
                            if existing != internal {
                                return Err(format!(
                                    "{}:{}:{}: imported function '{sym}' conflicts with another definition in this module",
                                    m.label, imp.span.line, imp.span.col
                                ));
                            }
                        } else {
                            direct_funcs.insert(sym.clone(), internal.clone());
                        }
                    } else if let Some(internal) = dep.externs.get(sym) {
                        if let Some(existing) = direct_externs.get(sym) {
                            if existing != internal {
                                return Err(format!(
                                    "{}:{}:{}: imported extern '{sym}' conflicts with another definition in this module",
                                    m.label, imp.span.line, imp.span.col
                                ));
                            }
                        } else {
                            direct_externs.insert(sym.clone(), internal.clone());
                        }
                    } else if let Some(internal) = dep.consts.get(sym) {
                        if let Some(existing) = direct_consts.get(sym) {
                            if existing != internal {
                                return Err(format!(
                                    "{}:{}:{}: imported const '{sym}' conflicts with another definition in this module",
                                    m.label, imp.span.line, imp.span.col
                                ));
                            }
                        } else {
                            direct_consts.insert(sym.clone(), internal.clone());
                        }
                    } else {
                        return Err(format!(
                            "{}:{}:{}: module '{}' has no symbol '{sym}'",
                            m.label, imp.span.line, imp.span.col, imp.path
                        ));
                    }
                }
            }
        }
    }

    Ok(ModuleScope {
        exports,
        namespaces,
        direct_traits,
        direct_types,
        direct_funcs,
        direct_externs,
        direct_consts,
    })
}

fn link_modules(modules: Vec<ParsedModule>) -> Result<Program, String> {
    let exports = build_exports(&modules);

    // Note: modules[0] is the entry module because post-order pushes entry last?
    // Wait: in `parse_and_recurse`, dependencies push first, entry pushes LAST (`modules.len() - 1`)!
    // Check index! Entry is the LAST element in `modules`, unless we want entry at `idx == len - 1`.
    // Wait: let's make entry unmangled! Look up `entry_idx = modules.len() - 1`.
    // Let's re-index or handle `entry_idx` explicitly! Actually rebuilding exports knowing `entry_idx` or normalizing so `entry_idx` is kept unmangled is cleaner:
    // Let's swap or compute `internal_symbol_name_for`: if `idx == entry_idx` return `name` else `__noor_m{idx}_{name}`!
    let _ = exports;
    let entry_idx = modules
        .len()
        .checked_sub(1)
        .expect("at least entry module loaded");
    let exports: Vec<ModuleExports> = modules
        .iter()
        .enumerate()
        .map(|(idx, m)| {
            let mangle = |name: &str| {
                if idx == entry_idx {
                    name.to_string()
                } else {
                    format!("__noor_m{idx}_{name}")
                }
            };
            let mut traits = HashMap::new();
            for t in &m.program.traits {
                traits.insert(t.name.clone(), mangle(&t.name));
            }
            let mut structs = HashMap::new();
            for s in &m.program.structs {
                structs.insert(s.name.clone(), mangle(&s.name));
            }
            let mut enums = HashMap::new();
            for e in &m.program.enums {
                enums.insert(e.name.clone(), mangle(&e.name));
            }
            let mut funcs = HashMap::new();
            for f in &m.program.functions {
                funcs.insert(f.name.clone(), mangle(&f.name));
            }
            let mut externs = HashMap::new();
            for ext in &m.program.externs {
                externs.insert(ext.name.clone(), ext.name.clone());
            }
            let mut consts = HashMap::new();
            for c in &m.program.consts {
                consts.insert(c.name.clone(), mangle(&c.name));
            }
            ModuleExports {
                traits,
                structs,
                enums,
                funcs,
                externs,
                consts,
            }
        })
        .collect();

    let mut out = Program {
        imports: Vec::new(),
        externs: Vec::new(),
        consts: Vec::new(),
        traits: Vec::new(),
        structs: Vec::new(),
        enums: Vec::new(),
        impls: Vec::new(),
        functions: Vec::new(),
        tests: Vec::new(),
        module_files: modules.iter().map(|m| m.label.clone()).collect(),
    };
    let mut seen_externs: HashMap<String, ExternFunc> = HashMap::new();

    for (idx, m) in modules.iter().enumerate() {
        let scope = build_module_scope(idx, m, &exports)?;
        let mangle = |name: &str| -> String {
            if idx == entry_idx {
                name.to_string()
            } else {
                format!("__noor_m{idx}_{name}")
            }
        };

        let empty_set: HashSet<String> = HashSet::new();
        for c in &m.program.consts {
            out.consts.push(crate::ast::ConstDef {
                name: exports[idx].consts[&c.name].clone(),
                ty: c
                    .ty
                    .as_ref()
                    .map(|t| scope.rewrite_type_ref(t, &empty_set, &m.label))
                    .transpose()?,
                value: scope.rewrite_expr(&c.value, &empty_set, &empty_set, &m.label)?,
                span: c.span,
            });
        }
        for ext in &m.program.externs {
            if let Some(prev) = seen_externs.get(&ext.name) {
                if !extern_signatures_match(prev, ext) {
                    return Err(format!(
                        "{}:{}:{}: extern function '{}' redeclared with conflicting ABI signature",
                        m.label, ext.span.line, ext.span.col, ext.name
                    ));
                }
            } else {
                seen_externs.insert(ext.name.clone(), ext.clone());
                out.externs.push(ext.clone());
            }
        }

        for t in &m.program.traits {
            let empty = HashSet::new();
            let methods = t
                .methods
                .iter()
                .map(|meth| {
                    let params = meth
                        .params
                        .iter()
                        .map(|p| {
                            Ok(Param {
                                mode: p.mode,
                                name: p.name.clone(),
                                is_self: p.is_self,
                                ty: match &p.ty {
                                    Some(ty_ref) => {
                                        Some(scope.rewrite_type_ref(ty_ref, &empty, &m.label)?)
                                    }
                                    None => None,
                                },
                                span: p.span,
                            })
                        })
                        .collect::<Result<Vec<_>, String>>()?;
                    let return_type = match &meth.return_type {
                        Some(rt) => Some(scope.rewrite_type_ref(rt, &empty, &m.label)?),
                        None => None,
                    };
                    Ok(TraitMethodSig {
                        name: meth.name.clone(),
                        params,
                        return_type,
                        span: meth.span,
                    })
                })
                .collect::<Result<Vec<_>, String>>()?;
            out.traits.push(TraitDef {
                name: mangle(&t.name),
                methods,
                span: t.span,
            });
        }

        for s in &m.program.structs {
            let generics = generic_set(&s.generic_params);
            let fields = s
                .fields
                .iter()
                .map(|f| {
                    Ok(FieldDef {
                        name: f.name.clone(),
                        ty: scope.rewrite_type_ref(&f.ty, &generics, &m.label)?,
                        span: f.span,
                    })
                })
                .collect::<Result<Vec<_>, String>>()?;
            let generic_params = scope.rewrite_generic_params(&s.generic_params, &m.label)?;
            out.structs.push(StructDef {
                name: mangle(&s.name),
                generic_params,
                fields,
                derives: s.derives.clone(),
                span: s.span,
            });
        }

        for e in &m.program.enums {
            let generics = generic_set(&e.generic_params);
            let variants = e
                .variants
                .iter()
                .map(|v| {
                    let fields = v
                        .fields
                        .iter()
                        .map(|t| scope.rewrite_type_ref(t, &generics, &m.label))
                        .collect::<Result<Vec<_>, String>>()?;
                    Ok(VariantDef {
                        name: v.name.clone(),
                        fields,
                        span: v.span,
                    })
                })
                .collect::<Result<Vec<_>, String>>()?;
            let generic_params = scope.rewrite_generic_params(&e.generic_params, &m.label)?;
            out.enums.push(EnumDef {
                name: mangle(&e.name),
                generic_params,
                variants,
                derives: e.derives.clone(),
                span: e.span,
            });
        }

        for imp in &m.program.impls {
            let generics = generic_set(&imp.generic_params);
            let generic_params = scope.rewrite_generic_params(&imp.generic_params, &m.label)?;
            let trait_name = match &imp.trait_name {
                Some(tn) => Some(scope.resolve_trait_name(tn, imp.span, &m.label)?),
                None => None,
            };
            let target = scope.rewrite_type_ref(&imp.target, &generics, &m.label)?;
            let methods = imp
                .methods
                .iter()
                .map(|meth| scope.rewrite_function(meth, &generics, &meth.name, &m.label))
                .collect::<Result<Vec<_>, String>>()?;
            out.impls.push(ImplBlock {
                generic_params,
                trait_name,
                target,
                methods,
                span: imp.span,
            });
        }

        for f in &m.program.functions {
            let empty = HashSet::new();
            let new_name = mangle(&f.name);
            out.functions
                .push(scope.rewrite_function(f, &empty, &new_name, &m.label)?);
        }

        if idx == entry_idx {
            let empty = HashSet::new();
            for tb in &m.program.tests {
                let locals = HashSet::new();
                let body = scope.rewrite_block(&tb.body, &empty, &locals, &m.label)?;
                out.tests.push(TestBlock {
                    name: tb.name.clone(),
                    body,
                    span: tb.span,
                });
            }
        }
    }

    Ok(out)
}

fn extern_signatures_match(a: &ExternFunc, b: &ExternFunc) -> bool {
    a.params.len() == b.params.len()
        && a.params
            .iter()
            .zip(b.params.iter())
            .all(|(pa, pb)| pa.mode == pb.mode && pa.ty == pb.ty)
        && a.return_type == b.return_type
}

fn generic_set(params: &[GenericParam]) -> HashSet<String> {
    params.iter().map(|g| g.name.clone()).collect()
}

impl<'a> ModuleScope<'a> {
    fn resolve_trait_name(&self, raw: &str, span: Span, label: &str) -> Result<String, String> {
        if let Some((ns, sym)) = raw.split_once('.') {
            let Some(&dep_idx) = self.namespaces.get(ns) else {
                return Err(format!(
                    "{label}:{}:{}: unknown module namespace '{ns}' in trait '{raw}'",
                    span.line, span.col
                ));
            };
            let dep = &self.exports[dep_idx];
            if let Some(internal) = dep.traits.get(sym) {
                Ok(internal.clone())
            } else {
                Err(format!(
                    "{label}:{}:{}: module '{ns}' has no trait '{sym}'",
                    span.line, span.col
                ))
            }
        } else if let Some(internal) = self.direct_traits.get(raw) {
            Ok(internal.clone())
        } else {
            Ok(raw.to_string())
        }
    }

    fn rewrite_generic_params(
        &self,
        params: &[GenericParam],
        label: &str,
    ) -> Result<Vec<GenericParam>, String> {
        params
            .iter()
            .map(|g| {
                let bounds = g
                    .bounds
                    .iter()
                    .map(|b| self.resolve_trait_name(b, g.span, label))
                    .collect::<Result<Vec<_>, String>>()?;
                Ok(GenericParam {
                    name: g.name.clone(),
                    bounds,
                    span: g.span,
                })
            })
            .collect()
    }
    fn resolve_type_name(
        &self,
        raw: &str,
        generics: &HashSet<String>,
        span: Span,
        label: &str,
    ) -> Result<String, String> {
        if let Some((ns, sym)) = raw.split_once('.') {
            let Some(&dep_idx) = self.namespaces.get(ns) else {
                return Err(format!(
                    "{label}:{}:{}: unknown module namespace '{ns}' in type '{raw}'",
                    span.line, span.col
                ));
            };
            let dep = &self.exports[dep_idx];
            if let Some(internal) = dep.structs.get(sym).or_else(|| dep.enums.get(sym)) {
                Ok(internal.clone())
            } else {
                Err(format!(
                    "{label}:{}:{}: module '{ns}' has no type '{sym}'",
                    span.line, span.col
                ))
            }
        } else if generics.contains(raw) || is_builtin_type_name(raw) {
            Ok(raw.to_string())
        } else if let Some(internal) = self.direct_types.get(raw) {
            Ok(internal.clone())
        } else {
            Ok(raw.to_string())
        }
    }

    fn rewrite_type_ref(
        &self,
        ty_ref: &TypeRef,
        generics: &HashSet<String>,
        label: &str,
    ) -> Result<TypeRef, String> {
        let kind = match &ty_ref.kind {
            TypeRefKind::Named { name, args } => TypeRefKind::Named {
                name: self.resolve_type_name(name, generics, ty_ref.span, label)?,
                args: args
                    .iter()
                    .map(|a| self.rewrite_type_ref(a, generics, label))
                    .collect::<Result<Vec<_>, String>>()?,
            },
            TypeRefKind::Callback {
                params,
                return_type,
            } => TypeRefKind::Callback {
                params: params
                    .iter()
                    .map(|p| {
                        Ok(crate::ast::CallbackParamSpec {
                            mode: p.mode,
                            ty: self.rewrite_type_ref(&p.ty, generics, label)?,
                            span: p.span,
                        })
                    })
                    .collect::<Result<Vec<_>, String>>()?,
                return_type: match return_type {
                    Some(rt) => Some(Box::new(self.rewrite_type_ref(rt, generics, label)?)),
                    None => None,
                },
            },
            TypeRefKind::DynTrait { name, args } => TypeRefKind::DynTrait {
                name: self.resolve_trait_name(name, ty_ref.span, label)?,
                args: args
                    .iter()
                    .map(|a| self.rewrite_type_ref(a, generics, label))
                    .collect::<Result<Vec<_>, String>>()?,
            },
        };
        Ok(TypeRef {
            kind,
            span: ty_ref.span,
        })
    }

    fn rewrite_function(
        &self,
        func: &Function,
        outer_generics: &HashSet<String>,
        out_name: &str,
        label: &str,
    ) -> Result<Function, String> {
        let mut generics = outer_generics.clone();
        for g in &func.generic_params {
            generics.insert(g.name.clone());
        }

        let mut locals: HashSet<String> = HashSet::new();
        let params = func
            .params
            .iter()
            .map(|p| {
                locals.insert(p.name.clone());
                let ty = match &p.ty {
                    Some(t) => Some(self.rewrite_type_ref(t, &generics, label)?),
                    None => None,
                };
                Ok(Param {
                    mode: p.mode,
                    name: p.name.clone(),
                    is_self: p.is_self,
                    ty,
                    span: p.span,
                })
            })
            .collect::<Result<Vec<_>, String>>()?;

        let return_type = match &func.return_type {
            Some(rt) => Some(self.rewrite_type_ref(rt, &generics, label)?),
            None => None,
        };

        let body = self.rewrite_block(&func.body, &generics, &locals, label)?;
        let generic_params = self.rewrite_generic_params(&func.generic_params, label)?;
        Ok(Function {
            name: out_name.to_string(),
            is_async: func.is_async,
            generic_params,
            params,
            return_type,
            body,
            span: func.span,
        })
    }

    fn rewrite_block(
        &self,
        block: &Block,
        generics: &HashSet<String>,
        outer_locals: &HashSet<String>,
        label: &str,
    ) -> Result<Block, String> {
        let mut locals = outer_locals.clone();
        let mut statements = Vec::with_capacity(block.statements.len());
        for stmt in &block.statements {
            statements.push(self.rewrite_stmt(stmt, generics, &mut locals, label)?);
        }
        Ok(Block { statements })
    }

    fn rewrite_stmt(
        &self,
        stmt: &Stmt,
        generics: &HashSet<String>,
        locals: &mut HashSet<String>,
        label: &str,
    ) -> Result<Stmt, String> {
        match stmt {
            Stmt::Let {
                mutable,
                name,
                ty,
                value,
                span,
            } => {
                let new_ty = match ty {
                    Some(t) => Some(self.rewrite_type_ref(t, generics, label)?),
                    None => None,
                };
                let new_val = self.rewrite_expr(value, generics, locals, label)?;
                locals.insert(name.clone());
                Ok(Stmt::Let {
                    mutable: *mutable,
                    name: name.clone(),
                    ty: new_ty,
                    value: new_val,
                    span: *span,
                })
            }
            Stmt::Assign {
                target,
                op,
                value,
                span,
            } => Ok(Stmt::Assign {
                target: self.rewrite_expr(target, generics, locals, label)?,
                op: *op,
                value: self.rewrite_expr(value, generics, locals, label)?,
                span: *span,
            }),
            Stmt::Return { value, span } => Ok(Stmt::Return {
                value: match value {
                    Some(e) => Some(self.rewrite_expr(e, generics, locals, label)?),
                    None => None,
                },
                span: *span,
            }),
            Stmt::If {
                cond,
                then_block,
                else_block,
                span,
            } => Ok(Stmt::If {
                cond: self.rewrite_expr(cond, generics, locals, label)?,
                then_block: self.rewrite_block(then_block, generics, locals, label)?,
                else_block: match else_block {
                    Some(b) => Some(self.rewrite_block(b, generics, locals, label)?),
                    None => None,
                },
                span: *span,
            }),
            Stmt::IfLet {
                pattern,
                expr,
                then_block,
                else_block,
                span,
            } => {
                let expr = self.rewrite_expr(expr, generics, locals, label)?;
                let mut then_locals = locals.clone();
                let pattern = self.rewrite_pattern(pattern, generics, &mut then_locals, label)?;
                let then_block = self.rewrite_block(then_block, generics, &then_locals, label)?;
                let else_block = match else_block {
                    Some(b) => Some(self.rewrite_block(b, generics, locals, label)?),
                    None => None,
                };
                Ok(Stmt::IfLet {
                    pattern,
                    expr,
                    then_block,
                    else_block,
                    span: *span,
                })
            }
            Stmt::While { cond, body, span } => Ok(Stmt::While {
                cond: self.rewrite_expr(cond, generics, locals, label)?,
                body: self.rewrite_block(body, generics, locals, label)?,
                span: *span,
            }),
            Stmt::For {
                mutable,
                var_name,
                iter,
                body,
                span,
            } => {
                let new_iter = self.rewrite_expr(iter, generics, locals, label)?;
                let mut body_locals = locals.clone();
                body_locals.insert(var_name.clone());
                let new_body = self.rewrite_block(body, generics, &body_locals, label)?;
                Ok(Stmt::For {
                    mutable: *mutable,
                    var_name: var_name.clone(),
                    iter: new_iter,
                    body: new_body,
                    span: *span,
                })
            }
            Stmt::Match { expr, arms, span } => {
                let new_expr = self.rewrite_expr(expr, generics, locals, label)?;
                let mut new_arms = Vec::with_capacity(arms.len());
                for arm in arms {
                    let mut arm_locals = locals.clone();
                    let new_pat =
                        self.rewrite_pattern(&arm.pattern, generics, &mut arm_locals, label)?;
                    let new_guard = match &arm.guard {
                        Some(g) => Some(self.rewrite_expr(g, generics, &arm_locals, label)?),
                        None => None,
                    };
                    let new_body = self.rewrite_block(&arm.body, generics, &arm_locals, label)?;
                    new_arms.push(MatchArm {
                        pattern: new_pat,
                        guard: new_guard,
                        body: new_body,
                        span: arm.span,
                    });
                }
                Ok(Stmt::Match {
                    expr: new_expr,
                    arms: new_arms,
                    span: *span,
                })
            }
            Stmt::With {
                init,
                var_name,
                is_mut,
                body,
                span,
            } => {
                let new_init = self.rewrite_expr(init, generics, locals, label)?;
                let mut body_locals = locals.clone();
                body_locals.insert(var_name.clone());
                let new_body = self.rewrite_block(body, generics, &body_locals, label)?;
                Ok(Stmt::With {
                    init: new_init,
                    var_name: var_name.clone(),
                    is_mut: *is_mut,
                    body: new_body,
                    span: *span,
                })
            }
            Stmt::Scope { body, span } => Ok(Stmt::Scope {
                body: self.rewrite_block(body, generics, locals, label)?,
                span: *span,
            }),
            Stmt::Spawn { body, span } => Ok(Stmt::Spawn {
                body: self.rewrite_block(body, generics, locals, label)?,
                span: *span,
            }),
            Stmt::Unsafe { body, span } => Ok(Stmt::Unsafe {
                body: self.rewrite_block(body, generics, locals, label)?,
                span: *span,
            }),
            Stmt::Break { span } => Ok(Stmt::Break { span: *span }),
            Stmt::Continue { span } => Ok(Stmt::Continue { span: *span }),
            Stmt::Expr { expr, span } => Ok(Stmt::Expr {
                expr: self.rewrite_expr(expr, generics, locals, label)?,
                span: *span,
            }),
        }
    }

    fn rewrite_pattern(
        &self,
        pat: &Pattern,
        generics: &HashSet<String>,
        arm_locals: &mut HashSet<String>,
        label: &str,
    ) -> Result<Pattern, String> {
        let kind = match &pat.kind {
            PatternKind::Wildcard => PatternKind::Wildcard,
            PatternKind::Binding { mutable, name } => {
                arm_locals.insert(name.clone());
                PatternKind::Binding {
                    mutable: *mutable,
                    name: name.clone(),
                }
            }
            PatternKind::Int(n) => PatternKind::Int(*n),
            PatternKind::Bool(b) => PatternKind::Bool(*b),
            PatternKind::String(s) => PatternKind::String(s.clone()),
            PatternKind::Or(alts) => PatternKind::Or(
                alts.iter()
                    .map(|p| self.rewrite_pattern(p, generics, arm_locals, label))
                    .collect::<Result<Vec<_>, String>>()?,
            ),
            PatternKind::Variant {
                enum_name,
                type_args,
                variant,
                bindings,
            } => {
                let new_enum_name = match enum_name {
                    Some(en) => Some(self.resolve_type_name(en, generics, pat.span, label)?),
                    None => None,
                };
                let new_type_args = type_args
                    .iter()
                    .map(|t| self.rewrite_type_ref(t, generics, label))
                    .collect::<Result<Vec<_>, String>>()?;
                let new_bindings = bindings
                    .iter()
                    .map(|b| self.rewrite_pattern(b, generics, arm_locals, label))
                    .collect::<Result<Vec<_>, String>>()?;
                PatternKind::Variant {
                    enum_name: new_enum_name,
                    type_args: new_type_args,
                    variant: variant.clone(),
                    bindings: new_bindings,
                }
            }
        };
        Ok(Pattern {
            kind,
            span: pat.span,
        })
    }

    fn rewrite_call_args(
        &self,
        args: &[CallArg],
        generics: &HashSet<String>,
        locals: &HashSet<String>,
        label: &str,
    ) -> Result<Vec<CallArg>, String> {
        args.iter()
            .map(|a| {
                Ok(CallArg {
                    mode: a.mode,
                    expr: self.rewrite_expr(&a.expr, generics, locals, label)?,
                    span: a.span,
                })
            })
            .collect()
    }

    fn rewrite_expr(
        &self,
        expr: &Expr,
        generics: &HashSet<String>,
        locals: &HashSet<String>,
        label: &str,
    ) -> Result<Expr, String> {
        let span = expr.span;
        let kind = match &expr.kind {
            ExprKind::Int(n) => ExprKind::Int(*n),
            ExprKind::Float(f) => ExprKind::Float(*f),
            ExprKind::Bool(b) => ExprKind::Bool(*b),
            ExprKind::String(s) => ExprKind::String(s.clone()),
            ExprKind::FString { parts } => ExprKind::FString {
                parts: parts
                    .iter()
                    .map(|p| match p {
                        crate::ast::FStringPart::Literal(s) => Ok(crate::ast::FStringPart::Literal(s.clone())),
                        crate::ast::FStringPart::Expr(e) => Ok(crate::ast::FStringPart::Expr(
                            self.rewrite_expr(e, generics, locals, label)?,
                        )),
                        crate::ast::FStringPart::Placeholder(pspan) => {
                            Ok(crate::ast::FStringPart::Placeholder(*pspan))
                        }
                    })
                    .collect::<Result<Vec<_>, String>>()?,
            },
            ExprKind::Var(v) => {
                if !locals.contains(v) {
                    if self.namespaces.contains_key(v) {
                        return Err(format!(
                            "{label}:{}:{}: module namespace '{v}' cannot be used as a value",
                            span.line, span.col
                        ));
                    }
                    if let Some(internal) = self.direct_consts.get(v) {
                        return Ok(Expr {
                            kind: ExprKind::Var(internal.clone()),
                            span,
                        });
                    }
                }
                ExprKind::Var(v.clone())
            }
            ExprKind::ListLit { items } => ExprKind::ListLit {
                items: items
                    .iter()
                    .map(|i| self.rewrite_expr(i, generics, locals, label))
                    .collect::<Result<Vec<_>, String>>()?,
            },
            ExprKind::Index { base, index } => ExprKind::Index {
                base: Box::new(self.rewrite_expr(base, generics, locals, label)?),
                index: Box::new(self.rewrite_expr(index, generics, locals, label)?),
            },
            ExprKind::StructLit {
                name,
                type_args,
                fields,
            } => ExprKind::StructLit {
                name: self.resolve_type_name(name, generics, span, label)?,
                type_args: type_args
                    .iter()
                    .map(|t| self.rewrite_type_ref(t, generics, label))
                    .collect::<Result<Vec<_>, String>>()?,
                fields: fields
                    .iter()
                    .map(|f| {
                        Ok(StructFieldInit {
                            name: f.name.clone(),
                            value: self.rewrite_expr(&f.value, generics, locals, label)?,
                            span: f.span,
                        })
                    })
                    .collect::<Result<Vec<_>, String>>()?,
            },
            ExprKind::Unary { op, expr: inner } => ExprKind::Unary {
                op: *op,
                expr: Box::new(self.rewrite_expr(inner, generics, locals, label)?),
            },
            ExprKind::Cast { expr: inner, target } => ExprKind::Cast {
                expr: Box::new(self.rewrite_expr(inner, generics, locals, label)?),
                target: self.rewrite_type_ref(target, generics, label)?,
            },
            ExprKind::Move { expr: inner } => ExprKind::Move {
                expr: Box::new(self.rewrite_expr(inner, generics, locals, label)?),
            },
            ExprKind::Binary { left, op, right } => ExprKind::Binary {
                left: Box::new(self.rewrite_expr(left, generics, locals, label)?),
                op: *op,
                right: Box::new(self.rewrite_expr(right, generics, locals, label)?),
            },
            ExprKind::NullCoalesce { expr, fallback } => ExprKind::NullCoalesce {
                expr: Box::new(self.rewrite_expr(expr, generics, locals, label)?),
                fallback: Box::new(self.rewrite_expr(fallback, generics, locals, label)?),
            },
            ExprKind::IfExpr {
                cond,
                then_expr,
                else_expr,
            } => ExprKind::IfExpr {
                cond: Box::new(self.rewrite_expr(cond, generics, locals, label)?),
                then_expr: Box::new(self.rewrite_expr(then_expr, generics, locals, label)?),
                else_expr: Box::new(self.rewrite_expr(else_expr, generics, locals, label)?),
            },
            ExprKind::MatchExpr {
                expr: scrutinee,
                arms,
            } => {
                let new_scrutinee = self.rewrite_expr(scrutinee, generics, locals, label)?;
                let mut new_arms = Vec::with_capacity(arms.len());
                for arm in arms {
                    let mut arm_locals = locals.clone();
                    let new_pat = self.rewrite_pattern(&arm.pattern, generics, &mut arm_locals, label)?;
                    let new_guard = arm
                        .guard
                        .as_ref()
                        .map(|g| self.rewrite_expr(g, generics, &arm_locals, label))
                        .transpose()?;
                    let mut new_stmts = Vec::with_capacity(arm.stmts.len());
                    for s in &arm.stmts {
                        new_stmts.push(self.rewrite_stmt(s, generics, &mut arm_locals, label)?);
                    }
                    let new_value = arm
                        .value
                        .as_ref()
                        .map(|v| self.rewrite_expr(v, generics, &arm_locals, label))
                        .transpose()?;
                    new_arms.push(crate::ast::MatchExprArm {
                        pattern: new_pat,
                        guard: new_guard,
                        stmts: new_stmts,
                        value: new_value,
                        span: arm.span,
                    });
                }
                ExprKind::MatchExpr {
                    expr: Box::new(new_scrutinee),
                    arms: new_arms,
                }
            }
            ExprKind::Try { expr: inner } => ExprKind::Try {
                expr: Box::new(self.rewrite_expr(inner, generics, locals, label)?),
            },
            ExprKind::Await { expr: inner } => ExprKind::Await {
                expr: Box::new(self.rewrite_expr(inner, generics, locals, label)?),
            },
            ExprKind::Range { start, end } => ExprKind::Range {
                start: Box::new(self.rewrite_expr(start, generics, locals, label)?),
                end: Box::new(self.rewrite_expr(end, generics, locals, label)?),
            },
            ExprKind::Callback {
                params,
                body,
                arrow_expr,
            } => {
                let mut cb_locals = locals.clone();
                let mut new_params = Vec::with_capacity(params.len());
                for p in params {
                    cb_locals.insert(p.name.clone());
                    new_params.push(crate::ast::CallbackParam {
                        mode: p.mode,
                        name: p.name.clone(),
                        ty: match &p.ty {
                            Some(t) => Some(self.rewrite_type_ref(t, generics, label)?),
                            None => None,
                        },
                        span: p.span,
                    });
                }
                ExprKind::Callback {
                    params: new_params,
                    body: self.rewrite_block(body, generics, &cb_locals, label)?,
                    arrow_expr: match arrow_expr {
                        Some(e) => Some(Box::new(self.rewrite_expr(e, generics, &cb_locals, label)?)),
                        None => None,
                    },
                }
            }
            ExprKind::Closure {
                params,
                return_type,
                body,
                arrow_expr,
            } => {
                let mut cb_locals = locals.clone();
                let mut new_params = Vec::with_capacity(params.len());
                for p in params {
                    cb_locals.insert(p.name.clone());
                    new_params.push(crate::ast::CallbackParam {
                        mode: p.mode,
                        name: p.name.clone(),
                        ty: match &p.ty {
                            Some(t) => Some(self.rewrite_type_ref(t, generics, label)?),
                            None => None,
                        },
                        span: p.span,
                    });
                }
                ExprKind::Closure {
                    params: new_params,
                    return_type: match return_type {
                        Some(rt) => Some(Box::new(self.rewrite_type_ref(rt, generics, label)?)),
                        None => None,
                    },
                    body: self.rewrite_block(body, generics, &cb_locals, label)?,
                    arrow_expr: match arrow_expr {
                        Some(e) => Some(Box::new(self.rewrite_expr(e, generics, &cb_locals, label)?)),
                        None => None,
                    },
                }
            }
            ExprKind::Call {
                callee,
                type_args,
                args,
            } => {
                let new_callee = if locals.contains(callee) || is_builtin_func_name(callee) {
                    callee.clone()
                } else if let Some(internal) = self
                    .direct_funcs
                    .get(callee)
                    .or_else(|| self.direct_externs.get(callee))
                {
                    internal.clone()
                } else {
                    callee.clone()
                };
                ExprKind::Call {
                    callee: new_callee,
                    type_args: type_args
                        .iter()
                        .map(|t| self.rewrite_type_ref(t, generics, label))
                        .collect::<Result<Vec<_>, String>>()?,
                    args: self.rewrite_call_args(args, generics, locals, label)?,
                }
            }
            ExprKind::FieldAccess { base, field } => {
                // `mod.Type` -> `ExprKind::Var(internal_type_name)`
                if let ExprKind::Var(ns) = &base.kind
                    && !locals.contains(ns) {
                        if let Some(&dep_idx) = self.namespaces.get(ns) {
                            let dep = &self.exports[dep_idx];
                            if let Some(internal) = dep
                                .structs
                                .get(field)
                                .or_else(|| dep.enums.get(field))
                                .or_else(|| dep.consts.get(field))
                            {
                                return Ok(Expr {
                                    kind: ExprKind::Var(internal.clone()),
                                    span,
                                });
                            }
                            return Err(format!(
                                "{label}:{}:{}: module '{ns}' has no type or const '{field}'",
                                span.line, span.col
                            ));
                        } else if let Some(internal) = self.direct_types.get(ns) {
                            return Ok(Expr {
                                kind: ExprKind::FieldAccess {
                                    base: Box::new(Expr {
                                        kind: ExprKind::Var(internal.clone()),
                                        span: base.span,
                                    }),
                                    field: field.clone(),
                                },
                                span,
                            });
                        }
                    }
                ExprKind::FieldAccess {
                    base: Box::new(self.rewrite_expr(base, generics, locals, label)?),
                    field: field.clone(),
                }
            }
            ExprKind::MethodCall {
                receiver,
                receiver_type_args,
                method,
                type_args,
                args,
            } => {
                let new_recv_type_args = receiver_type_args
                    .iter()
                    .map(|t| self.rewrite_type_ref(t, generics, label))
                    .collect::<Result<Vec<_>, String>>()?;
                let new_type_args = type_args
                    .iter()
                    .map(|t| self.rewrite_type_ref(t, generics, label))
                    .collect::<Result<Vec<_>, String>>()?;
                let new_args = self.rewrite_call_args(args, generics, locals, label)?;

                if let ExprKind::Var(ns) = &receiver.kind
                    && !locals.contains(ns) {
                        if let Some(&dep_idx) = self.namespaces.get(ns) {
                            if !new_recv_type_args.is_empty() {
                                return Err(format!(
                                    "{label}:{}:{}: module namespace '{ns}' cannot take type arguments",
                                    span.line, span.col
                                ));
                            }
                            let dep = &self.exports[dep_idx];
                            if let Some(internal) =
                                dep.funcs.get(method).or_else(|| dep.externs.get(method))
                            {
                                return Ok(Expr {
                                    kind: ExprKind::Call {
                                        callee: internal.clone(),
                                        type_args: new_type_args,
                                        args: new_args,
                                    },
                                    span,
                                });
                            }
                            let hint = crate::diag::closest_match(
                                method,
                                dep.funcs
                                    .keys()
                                    .chain(dep.externs.keys())
                                    .map(|s| s.as_str()),
                            );
                            return Err(crate::diag::with_suggestion(
                                format!(
                                    "{label}:{}:{}: module '{ns}' has no function '{method}'",
                                    span.line, span.col
                                ),
                                hint,
                            ));
                        } else if let Some(internal) = self.direct_types.get(ns) {
                            return Ok(Expr {
                                kind: ExprKind::MethodCall {
                                    receiver: Box::new(Expr {
                                        kind: ExprKind::Var(internal.clone()),
                                        span: receiver.span,
                                    }),
                                    receiver_type_args: new_recv_type_args,
                                    method: method.clone(),
                                    type_args: new_type_args,
                                    args: new_args,
                                },
                                span,
                            });
                        }
                    }

                ExprKind::MethodCall {
                    receiver: Box::new(self.rewrite_expr(receiver, generics, locals, label)?),
                    receiver_type_args: new_recv_type_args,
                    method: method.clone(),
                    type_args: new_type_args,
                    args: new_args,
                }
            }
        };
        Ok(Expr { kind, span })
    }
}
