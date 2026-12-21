fn heap_push(hd: &mut Vec<i64>, hn: &mut Vec<usize>, d: i64, u: usize) {
    hd.push(d);
    hn.push(u);
    let mut idx = hd.len() - 1;
    while idx > 0 {
        let parent = (idx - 1) / 2;
        if hd[parent] <= hd[idx] { break; }
        hd.swap(parent, idx);
        hn.swap(parent, idx);
        idx = parent;
    }
}

fn heap_pop(hd: &mut Vec<i64>, hn: &mut Vec<usize>) {
    let last = hd.len() - 1;
    hd[0] = hd[last];
    hn[0] = hn[last];
    hd.pop();
    hn.pop();
    let n = hd.len();
    let mut idx = 0;
    loop {
        let left = idx * 2 + 1;
        let right = left + 1;
        let mut smallest = idx;
        if left < n && hd[left] < hd[smallest] { smallest = left; }
        if right < n && hd[right] < hd[smallest] { smallest = right; }
        if smallest == idx { break; }
        hd.swap(idx, smallest);
        hn.swap(idx, smallest);
        idx = smallest;
    }
}

fn main() {
    let v_count: usize = 50_000;
    let deg: usize = 6;
    let mut to: Vec<usize> = Vec::with_capacity(v_count * deg);
    let mut wt: Vec<i64> = Vec::with_capacity(v_count * deg);
    for u in 0..v_count {
        for k in 0..deg {
            to.push(((u as i64 * 7919 + k as i64 * 104729 + 13) % v_count as i64) as usize);
            wt.push(((u as i64 + k as i64 * 17) % 97) + 1);
        }
    }

    let inf: i64 = 1_000_000_000_000;
    let mut dist = vec![inf; v_count];
    dist[0] = 0;
    let mut hd: Vec<i64> = Vec::with_capacity(v_count);
    let mut hn: Vec<usize> = Vec::with_capacity(v_count);
    heap_push(&mut hd, &mut hn, 0, 0);

    while !hd.is_empty() {
        let d = hd[0];
        let cur = hn[0];
        heap_pop(&mut hd, &mut hn);
        if d > dist[cur] { continue; }
        let base = cur * deg;
        for k in 0..deg {
            let nxt = to[base + k];
            let nd = d + wt[base + k];
            if nd < dist[nxt] {
                dist[nxt] = nd;
                heap_push(&mut hd, &mut hn, nd, nxt);
            }
        }
    }

    let mut reached: i64 = 0;
    let mut checksum: i64 = 0;
    for &d in &dist {
        if d < inf {
            reached += 1;
            checksum = (checksum + d) % 1_000_000_007;
        }
    }
    println!("{reached}\n{checksum}");
}
