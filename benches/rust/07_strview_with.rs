use std::collections::HashMap;

struct RouteStat {
    hits: i64,
    bytes: i64,
}

fn main() {
    let routes = vec![
        "GET /api/v1/users/profile HTTP/1.1 — zero_copy_request_line_buffer".to_string(),
        "GET /api/v1/orders/recent HTTP/1.1 — zero_copy_request_line_buffer".to_string(),
        "GET /api/v1/health/status HTTP/1.1 — zero_copy_request_line_buffer".to_string(),
        "GET /api/v1/metrics/query HTTP/1.1 — zero_copy_request_line_buffer".to_string(),
    ];

    let mut counts: HashMap<i64, RouteStat> = HashMap::new();
    for k in 0..4 {
        counts.insert(k, RouteStat { hits: 0, bytes: 0 });
    }

    let iters: i64 = 10_000_000;
    for i in 0..iters {
        let idx = i % 4;
        let path: &str = &routes[idx as usize][4..25];
        if let Some(st) = counts.get_mut(&idx) {
            st.hits += 1;
            st.bytes += path.len() as i64;
        }
    }

    let mut checksum: i64 = 0;
    for j in 0..4 {
        if let Some(st) = counts.get(&j) {
            checksum += st.hits * (j + 1) + st.bytes;
        }
    }
    println!("{checksum}");
}
