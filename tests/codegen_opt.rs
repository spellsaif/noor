mod common;

use common::{compile_and_run_asan, run_asan_ok};
use noor::compile_to_c;

fn extract_fn_body<'a>(c_code: &'a str, fn_sig_prefix: &str) -> &'a str {
    let mut search_from = 0usize;
    let body_start = loop {
        let rel = c_code[search_from..]
            .find(fn_sig_prefix)
            .unwrap_or_else(|| panic!("could not find definition of '{fn_sig_prefix}' in emitted C"));
        let start = search_from + rel;
        let line_end = c_code[start..]
            .find('\n')
            .map(|i| start + i)
            .unwrap_or(c_code.len());
        let line = &c_code[start..line_end];
        if line.trim_end().ends_with('{') {
            break start + line.find('{').expect("opening brace for function");
        }
        search_from = line_end;
    };
    let mut depth = 0usize;
    for (offset, ch) in c_code[body_start..].char_indices() {
        match ch {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return &c_code[body_start..=body_start + offset];
                }
            }
            _ => {}
        }
    }
    panic!("unclosed brace for '{fn_sig_prefix}'");
}

fn assert_panics_with(src: &str, expected: &str) {
    let out = compile_and_run_asan(src);
    assert!(
        !out.status.success(),
        "expected panic containing {expected:?}, but program succeeded:\nstdout: {}",
        String::from_utf8_lossy(&out.stdout)
    );
    let combined = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        combined.contains(expected),
        "expected panic containing {expected:?}, got:\n{combined}"
    );
}

fn extract_fast_loop_section<'a>(fn_body: &'a str) -> &'a str {
    let start = fn_body
        .find("if (NOOR_LIKELY(__noor_ok_")
        .unwrap_or_else(|| panic!("expected hoisted BCE fast path in:\n{fn_body}"));
    let block_start = fn_body[start..]
        .find('{')
        .map(|i| start + i)
        .expect("opening brace for fast path");
    let mut depth = 0usize;
    for (offset, ch) in fn_body[block_start..].char_indices() {
        match ch {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return &fn_body[block_start..=block_start + offset];
                }
            }
            _ => {}
        }
    }
    panic!("unclosed brace for fast path");
}

#[test]
fn bce_strided_parser_hoists_and_folds_shifts() {
    let src = r#"
        fun parse_records(in buf: List<UInt8>, ep: Int, count: Int) Int {
            mut acc: Int = 0;
            for i in 0..count {
                let b0 = buf[ep + i * 4 + 0] as Int;
                let b1 = buf[ep + i * 4 + 1] as Int;
                let b2 = buf[ep + i * 4 + 2] as Int;
                let b3 = buf[ep + i * 4 + 3] as Int;
                let val = b0 | (b1 << 8) | (b2 << 16) | (b3 << 24);
                acc += val;
            }
            return acc;
        }

        fun main() {
            let buf: List<UInt8> = [
                9, 9,
                1, 2, 3, 4,
                5, 6, 7, 8,
                10, 20, 30, 40,
            ];
            let got = parse_records(buf, 2, 3);
            let e0 = 1 | (2 << 8) | (3 << 16) | (4 << 24);
            let e1 = 5 | (6 << 8) | (7 << 16) | (8 << 24);
            let e2 = 10 | (20 << 8) | (30 << 16) | (40 << 24);
            println(got == (e0 + e1 + e2));
        }
    "#;
    let c_code = compile_to_c(src).expect("compile");
    let fn_body = extract_fn_body(&c_code, "long long noor_parse_records(");
    let fast_path = extract_fast_loop_section(fn_body);
    assert!(
        !fast_path.contains("noor_list_at_") && !fast_path.contains("noor_slice_at_"),
        "expected 0 inside-loop bounds checks in fast path:\n{fast_path}"
    );
    assert!(
        !fn_body.contains("noor_shl_i64"),
        "expected constant shifts folded in parse_records:\n{fn_body}"
    );
    assert_eq!(run_asan_ok(src), "true\n");
}

#[test]
fn bce_yuv420p_to_rgb24_hoists_and_folds_shifts() {
    let src = r#"
        fun yuv420p_to_rgb24(
            in y_plane: List<UInt8>,
            in u_plane: List<UInt8>,
            in v_plane: List<UInt8>,
            mut rgb: List<UInt8>,
            width: Int,
            height: Int
        ) {
            for y in 0..height {
                let y_row = y * width;
                let uv_row = (y >> 1) * (width >> 1);
                for x in 0..width {
                    let yy: Int32 = y_plane[y_row + x] as Int32;
                    let uu: Int32 = u_plane[uv_row + (x >> 1)] as Int32;
                    let vv: Int32 = v_plane[uv_row + (x >> 1)] as Int32;
                    let c: Int32 = yy - (16 as Int32);
                    let d: Int32 = uu - (128 as Int32);
                    let e: Int32 = vv - (128 as Int32);
                    mut r: Int32 = ((298 as Int32) * c + (409 as Int32) * e + (128 as Int32)) >> (8 as Int32);
                    mut g: Int32 = ((298 as Int32) * c - (100 as Int32) * d - (208 as Int32) * e + (128 as Int32)) >> (8 as Int32);
                    mut b: Int32 = ((298 as Int32) * c + (516 as Int32) * d + (128 as Int32)) >> (8 as Int32);
                    if r < (0 as Int32) { r = 0 as Int32; }
                    if r > (255 as Int32) { r = 255 as Int32; }
                    if g < (0 as Int32) { g = 0 as Int32; }
                    if g > (255 as Int32) { g = 255 as Int32; }
                    if b < (0 as Int32) { b = 0 as Int32; }
                    if b > (255 as Int32) { b = 255 as Int32; }
                    let dst = (y * width + x) * 3;
                    rgb[dst + 0] = r as UInt8;
                    rgb[dst + 1] = g as UInt8;
                    rgb[dst + 2] = b as UInt8;
                }
            }
        }

        fun main() {
            let w = 4;
            let h = 2;
            let yp: List<UInt8> = [16, 128, 200, 235, 16, 128, 200, 235];
            let up: List<UInt8> = [128, 160];
            let vp: List<UInt8> = [128, 100];
            mut rgb: List<UInt8> = List.new();
            for i in 0..(w * h * 3) {
                rgb.push(0 as UInt8);
            }
            yuv420p_to_rgb24(yp, up, vp, mut rgb, w, h);
            println(rgb[0] as Int);
            println(rgb[1] as Int);
            println(rgb[2] as Int);
            println(rgb[3] as Int);
            println(rgb[21] as Int);
        }
    "#;
    let c_code = compile_to_c(src).expect("compile");
    let fn_body = extract_fn_body(&c_code, "void noor_yuv420p_to_rgb24(");
    let fast_path = extract_fast_loop_section(fn_body);
    assert!(
        !fast_path.contains("noor_list_at_") && !fast_path.contains("noor_slice_at_"),
        "expected 0 inside-loop bounds checks in fast path:\n{fast_path}"
    );
    assert!(
        !fn_body.contains("noor_shr_i32") && !fn_body.contains("noor_shr_i64"),
        "expected 0 noor_shr_i32/i64 helper calls in yuv420p_to_rgb24:\n{fn_body}"
    );
    assert!(
        fn_body.contains("noor_bce_range_ok("),
        "expected hoisted overflow-safe range checks in yuv420p_to_rgb24:\n{fn_body}"
    );
    let out = run_asan_ok(src);
    assert_eq!(out, "0\n0\n0\n130\n210\n");
}

#[test]
fn bce_strided_oob_still_panics_cleanly() {
    let src = r#"
        fun read_strided(in buf: List<UInt8>, ep: Int, count: Int) Int {
            mut s: Int = 0;
            for i in 0..count {
                s += buf[ep + i * 4 + 3] as Int;
            }
            return s;
        }

        fun main() {
            let buf: List<UInt8> = [1, 2, 3, 4, 5, 6, 7];
            // Needs index 2 + 1*4 + 3 = 9, which is out of bounds for len=7.
            println(read_strided(buf, 2, 2));
        }
    "#;
    assert_panics_with(src, "list index out of bounds");
}

#[test]
fn bce_zero_iteration_loops_with_oob_base_do_not_panic() {
    let src = r#"
        fun zero_for(in buf: List<Int>, base_off: Int, start: Int, limit: Int) Int {
            mut s: Int = 0;
            for i in start..limit {
                s += buf[base_off + i * 4 + 3];
            }
            return s;
        }

        fun zero_while(in buf: List<Int>, base_off: Int, start: Int, limit: Int) Int {
            mut s: Int = 0;
            mut i: Int = start;
            while i < limit {
                s += buf[base_off + i * 4 + 3];
                i += 1;
            }
            return s;
        }

        fun main() {
            let buf: List<Int> = [10, 20];
            println(zero_for(buf, 999999, 0, 0));
            println(zero_for(buf, 999999, 5, 2));
            println(zero_for(buf, -100, 10, 10));
            println(zero_while(buf, 999999, 0, 0));
            println(zero_while(buf, 999999, 5, 2));
            println(zero_while(buf, -100, 10, 10));
        }
    "#;
    assert_eq!(run_asan_ok(src), "0\n0\n0\n0\n0\n0\n");
}

#[test]
fn bce_integer_overflow_index_falls_back_safely() {
    let src_oob = r#"
        fun overflow_strided(in buf: List<Int>, n: Int) Int {
            mut s: Int = 0;
            for i in 0..n {
                s += buf[i * 4611686018427387904 + 1];
            }
            return s;
        }

        fun main() {
            let buf: List<Int> = [10, 20, 30];
            // i=1 gives 2^62 + 1 (out of bounds before wrapping).
            println(overflow_strided(buf, 2));
        }
    "#;
    assert_panics_with(src_oob, "list index out of bounds");

    // Exact wrapping case: when base = LLONG_MAX and i = 1, wrapping gives LLONG_MIN,
    // plus (LLONG_MAX - 1) wraps to -2, wait: choose base = LLONG_MAX, disp = 0, i=0 is OOB.
    // Instead: base = 0, i = 1, stride = -1, disp = 2 -> reverse indexing [2, 1, 0].
    let src_rev = r#"
        fun rev_sum(in buf: List<Int>, n: Int) Int {
            mut s: Int = 0;
            for i in 0..n {
                s += buf[n - 1 - i];
            }
            return s;
        }

        fun main() {
            let buf: List<Int> = [1, 2, 3, 4];
            println(rev_sum(buf, 4));
        }
    "#;
    assert_eq!(run_asan_ok(src_rev), "10\n");

    // Large positive base + negative displacement that overflows i64 in `base + hi_mul`:
    // must NOT falsely pass hoisted check; must safely fall back and evaluate Noor wrapping math.
    let src_wrap = r#"
        fun wrap_add(in buf: List<Int>, base_off: Int) Int {
            mut s: Int = 0;
            for i in 0..1 {
                s += buf[base_off + i * 2 + 1];
            }
            return s;
        }

        fun main() {
            let buf: List<Int> = [42, 99];
            // base_off = 9223372036854775807 (i64::MAX), + 1 wraps to i64::MIN (OOB).
            println(wrap_add(buf, 9223372036854775807));
        }
    "#;
    assert_panics_with(src_wrap, "list index out of bounds");
}

#[test]
fn bce_disqualifies_mutating_and_escaping_loops() {
    let src_push_pop = r#"
        fun loop_with_push(mut xs: List<Int>, n: Int) Int {
            mut s: Int = 0;
            for i in 0..n {
                s += xs[i * 1];
                xs.push(s);
            }
            return s;
        }

        fun loop_with_pop(mut xs: List<Int>, n: Int) Int {
            mut s: Int = 0;
            for i in 0..n {
                s += xs[i];
                let _ = xs.pop();
            }
            return s;
        }

        fun shrink(mut xs: List<Int>) {
            let _ = xs.pop();
        }

        fun loop_with_mut_call(mut xs: List<Int>, n: Int) Int {
            mut s: Int = 0;
            for i in 0..n {
                s += xs[i];
                shrink(mut xs);
            }
            return s;
        }

        fun main() {
            mut a: List<Int> = [1, 2, 3];
            println(loop_with_push(mut a, 3));
            mut b: List<Int> = [10, 20, 30, 40];
            println(loop_with_pop(mut b, 2));
            mut c: List<Int> = [10, 20, 30, 40];
            println(loop_with_mut_call(mut c, 2));
        }
    "#;
    let c_code = compile_to_c(src_push_pop).expect("compile");
    for fn_sig in [
        "long long noor_loop_with_push(",
        "long long noor_loop_with_pop(",
        "long long noor_loop_with_mut_call(",
    ] {
        let body = extract_fn_body(&c_code, fn_sig);
        assert!(
            !body.contains("__noor_fast_"),
            "mutating/escaping loop '{fn_sig}' must NOT hoist bounds checks:\n{body}"
        );
        assert!(
            body.contains("noor_list_at_") || body.contains("noor_slice_at_"),
            "mutating/escaping loop '{fn_sig}' must retain checked indexing:\n{body}"
        );
    }
    assert_eq!(run_asan_ok(src_push_pop), "6\n30\n30\n");

    // Verify pop inside loop panics cleanly once i >= len.
    let src_pop_panic = r#"
        fun main() {
            mut b: List<Int> = [10, 20, 30];
            mut s: Int = 0;
            for i in 0..3 {
                s += b[i];
                let _ = b.pop();
            }
            println(s);
        }
    "#;
    assert_panics_with(src_pop_panic, "list index out of bounds");
}

#[test]
fn shifts_constant_vs_dynamic_and_signed_semantics() {
    let src_ok = r#"
        fun dyn_shr_i32(x: Int32, s: Int32) Int32 {
            return x >> s;
        }

        fun const_shr_i32(x: Int32) Int32 {
            return x >> (8 as Int32);
        }

        fun main() {
            // Negative signed right-shift semantics across widths
            println((-16 >> 2) == -4);
            println((-17 >> 2) == -5);
            println((-1 >> 5) == -1);
            println((-16 >> 0) == -16);
            println(((-9223372036854775807 - 1) >> 63) == -1);

            let neg32: Int32 = -513 as Int32;
            println((const_shr_i32(neg32) as Int) == -3);
            println((dyn_shr_i32(neg32, 8 as Int32) as Int) == -3);
            let min32: Int32 = (-2147483647 - 1) as Int32;
            println(((min32 >> (31 as Int32)) as Int) == -1);
            println(((min32 >> (0 as Int32)) as Int) == -2147483648);

            let neg16: Int16 = -17 as Int16;
            println(((neg16 >> (2 as Int16)) as Int) == -5);
            let neg8: Int8 = -17 as Int8;
            println(((neg8 >> (2 as Int8)) as Int) == -5);

            // Compound assignment shift folding
            mut v: Int = 3;
            v <<= 4;
            v >>= 2;
            println(v == 12);
        }
    "#;
    let c_code = compile_to_c(src_ok).expect("compile");
    let const_fn = extract_fn_body(&c_code, "int noor_const_shr_i32(");
    assert!(
        !const_fn.contains("noor_shr_i32"),
        "expected constant Int32 shift folded:\n{const_fn}"
    );
    let dyn_fn = extract_fn_body(&c_code, "int noor_dyn_shr_i32(");
    assert!(
        dyn_fn.contains("noor_shr_i32"),
        "expected dynamic Int32 shift to keep runtime helper:\n{dyn_fn}"
    );
    assert_eq!(run_asan_ok(src_ok), "true\n".repeat(12));

    // Out-of-range dynamic shift must panic cleanly.
    let src_dyn_oob = r#"
        fun dyn_shr_i32(x: Int32, s: Int32) Int32 {
            return x >> s;
        }
        fun main() {
            println(dyn_shr_i32(100 as Int32, 32 as Int32) as Int);
        }
    "#;
    assert_panics_with(src_dyn_oob, "shift amount out of range");

    let src_dyn_neg = r#"
        fun dyn_shl_i64(x: Int, s: Int) Int {
            return x << s;
        }
        fun main() {
            println(dyn_shl_i64(1, -1));
        }
    "#;
    assert_panics_with(src_dyn_neg, "shift amount out of range");
}
