#[derive(Clone, Copy)]
struct Span {
    start: u32,
    len: u32,
}

#[derive(Clone, Copy)]
struct Tok {
    kind: i64,
    span: Span,
}

fn main() {
    let seed = b"token-payload-benchmark-over-twenty-three-bytes-alpha-beta-gamma-delta";
    let mut checksum: i64 = 0;
    for _ in 0..4000 {
        let mut str_buf: Vec<u8> = Vec::new();
        let mut toks: Vec<Tok> = Vec::new();
        for j in 0..200i64 {
            let start = str_buf.len() as u32;
            let len = seed.len() as u32;
            str_buf.extend_from_slice(seed);
            toks.push(Tok {
                kind: j % 7,
                span: Span { start, len },
            });
        }
        for t in &toks {
            checksum = (checksum + t.kind + t.span.len as i64 + (t.span.start as i64 % 17))
                % 1_000_000_007;
        }
    }
    println!("{checksum}");
}
