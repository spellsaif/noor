use std::path::Path;

#[cfg(noor_bundled_tcc)]
mod imp {
    use std::ffi::{CStr, CString};
    use std::fs;
    use std::os::raw::{c_char, c_int, c_void};
    use std::path::{Path, PathBuf};
    use std::sync::Mutex;

    const TCC_OUTPUT_EXE: c_int = 2;

    #[repr(C)]
    struct TCCState {
        _private: [u8; 0],
    }

    type TCCErrorFunc = extern "C" fn(opaque: *mut c_void, msg: *const c_char);

    unsafe extern "C" {
        fn tcc_new() -> *mut TCCState;
        fn tcc_delete(s: *mut TCCState);
        fn tcc_set_lib_path(s: *mut TCCState, path: *const c_char);
        fn tcc_set_error_func(
            s: *mut TCCState,
            error_opaque: *mut c_void,
            error_func: Option<TCCErrorFunc>,
        );
        fn tcc_set_options(s: *mut TCCState, str: *const c_char) -> c_int;
        fn tcc_add_sysinclude_path(s: *mut TCCState, pathname: *const c_char) -> c_int;
        fn tcc_define_symbol(s: *mut TCCState, sym: *const c_char, value: *const c_char);
        fn tcc_add_file(s: *mut TCCState, filename: *const c_char) -> c_int;
        fn tcc_compile_string(s: *mut TCCState, buf: *const c_char) -> c_int;
        fn tcc_set_output_type(s: *mut TCCState, output_type: c_int) -> c_int;
        fn tcc_add_library_path(s: *mut TCCState, pathname: *const c_char) -> c_int;
        fn tcc_add_library(s: *mut TCCState, libraryname: *const c_char) -> c_int;
        fn tcc_output_file(s: *mut TCCState, filename: *const c_char) -> c_int;
    }

    // libtcc uses process-global state during compilation; serialize concurrent calls.
    static TCC_LOCK: Mutex<()> = Mutex::new(());

    const LIBTCC1_A: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/libtcc1.a"));
    const TCC_HEADERS: &[(&str, &str)] = &[
        ("float.h", include_str!("../third_party/tinycc/include/float.h")),
        ("stdalign.h", include_str!("../third_party/tinycc/include/stdalign.h")),
        ("stdarg.h", include_str!("../third_party/tinycc/include/stdarg.h")),
        ("stdatomic.h", include_str!("../third_party/tinycc/include/stdatomic.h")),
        ("stdbool.h", include_str!("../third_party/tinycc/include/stdbool.h")),
        ("stddef.h", include_str!("../third_party/tinycc/include/stddef.h")),
        ("stdnoreturn.h", include_str!("../third_party/tinycc/include/stdnoreturn.h")),
        ("tccdefs.h", include_str!("../third_party/tinycc/include/tccdefs.h")),
        ("varargs.h", include_str!("../third_party/tinycc/include/varargs.h")),
    ];

    extern "C" fn collect_error(opaque: *mut c_void, msg: *const c_char) {
        if opaque.is_null() || msg.is_null() {
            return;
        }
        let errs = unsafe { &mut *(opaque as *mut Vec<String>) };
        let text = unsafe { CStr::from_ptr(msg) }.to_string_lossy().into_owned();
        errs.push(text);
    }

    fn ensure_runtime_dir() -> Result<(PathBuf, PathBuf), String> {
        let base = std::env::temp_dir().join("noor_tinycc_runtime_0_9_28rc");
        let inc = base.join("include");
        let lib_file = base.join("libtcc1.a");
        if !lib_file.exists() || !inc.join("tccdefs.h").exists() {
            fs::create_dir_all(&inc)
                .map_err(|e| format!("failed to create TinyCC runtime dir: {e}"))?;
            fs::write(&lib_file, LIBTCC1_A)
                .map_err(|e| format!("failed to write libtcc1.a: {e}"))?;
            for (name, content) in TCC_HEADERS {
                fs::write(inc.join(name), content)
                    .map_err(|e| format!("failed to write TinyCC header {name}: {e}"))?;
            }
        }
        Ok((base, inc))
    }

    fn cstr(s: &str) -> Result<CString, String> {
        CString::new(s).map_err(|e| format!("invalid NUL byte in argument '{s}': {e}"))
    }

    #[allow(clippy::too_many_arguments)]
    pub fn compile_c_to_exe(
        c_source: &str,
        out_bin: &Path,
        use_pthread: bool,
        use_winsock: bool,
        use_mimalloc: bool,
        debug: bool,
        links: &[String],
        extra_link_args: &[String],
    ) -> Result<(), String> {
        let _guard = TCC_LOCK.lock().map_err(|_| "TinyCC mutex poisoned".to_string())?;
        let (lib_dir, inc_dir) = ensure_runtime_dir()?;

        let mut errors: Vec<String> = Vec::new();
        let state = unsafe { tcc_new() };
        if state.is_null() {
            return Err("tcc_new() returned null".to_string());
        }

        let res = (|| -> Result<(), String> {
            let lib_dir_c = cstr(&lib_dir.to_string_lossy())?;
            let inc_dir_c = cstr(&inc_dir.to_string_lossy())?;
            let out_c = cstr(&out_bin.to_string_lossy())?;
            let src_c = cstr(c_source)?;

            unsafe {
                tcc_set_error_func(
                    state,
                    (&mut errors as *mut Vec<String>).cast::<c_void>(),
                    Some(collect_error),
                );
                tcc_set_lib_path(state, lib_dir_c.as_ptr());
                if tcc_set_output_type(state, TCC_OUTPUT_EXE) < 0 {
                    return Err("tcc_set_output_type(TCC_OUTPUT_EXE) failed".to_string());
                }
                tcc_add_sysinclude_path(state, inc_dir_c.as_ptr());
                for inc_path in [
                    "/usr/include/x86_64-linux-gnu",
                    "/usr/include/aarch64-linux-gnu",
                    "/usr/include",
                    "/usr/local/include",
                ] {
                    if Path::new(inc_path).exists() {
                        let p = cstr(inc_path)?;
                        tcc_add_sysinclude_path(state, p.as_ptr());
                    }
                }

                for lib_path in [
                    "/lib64",
                    "/usr/lib64",
                    "/lib/x86_64-linux-gnu",
                    "/usr/lib/x86_64-linux-gnu",
                    "/lib/aarch64-linux-gnu",
                    "/usr/lib/aarch64-linux-gnu",
                    "/usr/lib",
                    "/lib",
                ] {
                    if Path::new(lib_path).exists() {
                        let p = cstr(lib_path)?;
                        tcc_add_library_path(state, p.as_ptr());
                    }
                }

                if use_mimalloc {
                    let sym = cstr("NOOR_USE_MIMALLOC")?;
                    let val = cstr("1")?;
                    tcc_define_symbol(state, sym.as_ptr(), val.as_ptr());
                }
                if debug {
                    let opt = cstr("-g")?;
                    tcc_set_options(state, opt.as_ptr());
                }
                if use_pthread && !cfg!(target_os = "windows") {
                    let pth = cstr("pthread")?;
                    tcc_add_library(state, pth.as_ptr());
                }
                if c_source.contains("<math.h>") && !cfg!(target_os = "windows") {
                    let mlib = cstr("m")?;
                    tcc_add_library(state, mlib.as_ptr());
                }
                if use_winsock && cfg!(target_os = "windows") {
                    let ws = cstr("ws2_32")?;
                    tcc_add_library(state, ws.as_ptr());
                }

                for arg in extra_link_args {
                    if arg.starts_with("-Wl,") {
                        continue;
                    }
                    if let Some(lib) = arg.strip_prefix("-l") {
                        let c = cstr(lib)?;
                        tcc_add_library(state, c.as_ptr());
                    } else if Path::new(arg).exists() {
                        let c = cstr(arg)?;
                        tcc_add_file(state, c.as_ptr());
                    }
                }

                for link in links {
                    if let Some(lib) = link.strip_prefix("-l") {
                        let c = cstr(lib)?;
                        tcc_add_library(state, c.as_ptr());
                    } else if let Some(dir) = link.strip_prefix("-L") {
                        let c = cstr(dir)?;
                        tcc_add_library_path(state, c.as_ptr());
                    } else if link.starts_with('-') {
                        let c = cstr(link)?;
                        tcc_set_options(state, c.as_ptr());
                    } else {
                        let c = cstr(link)?;
                        tcc_add_library(state, c.as_ptr());
                    }
                }

                if tcc_compile_string(state, src_c.as_ptr()) < 0 {
                    return Err(format!("bundled tcc failed:\n{}", errors.join("\n")));
                }
                if tcc_output_file(state, out_c.as_ptr()) < 0 {
                    return Err(format!("bundled tcc link failed:\n{}", errors.join("\n")));
                }
            }
            Ok(())
        })();

        unsafe { tcc_delete(state) };
        res
    }
}

pub fn is_available() -> bool {
    cfg!(noor_bundled_tcc)
}

#[allow(clippy::too_many_arguments)]
pub fn compile_c_to_exe(
    c_source: &str,
    out_bin: &Path,
    use_pthread: bool,
    use_winsock: bool,
    use_mimalloc: bool,
    debug: bool,
    links: &[String],
    extra_link_args: &[String],
) -> Result<(), String> {
    #[cfg(noor_bundled_tcc)]
    {
        imp::compile_c_to_exe(
            c_source,
            out_bin,
            use_pthread,
            use_winsock,
            use_mimalloc,
            debug,
            links,
            extra_link_args,
        )
    }
    #[cfg(not(noor_bundled_tcc))]
    {
        let _ = (
            c_source,
            out_bin,
            use_pthread,
            use_winsock,
            use_mimalloc,
            debug,
            links,
            extra_link_args,
        );
        Err("bundled TinyCC is not enabled on this target".to_string())
    }
}
