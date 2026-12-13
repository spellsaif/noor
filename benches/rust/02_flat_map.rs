use std::collections::HashMap;

fn main() {
    let mut m: HashMap<i64, i64> = HashMap::new();
    let n = 200_000i64;

    for i in 0..n {
        m.insert(i, (i * 17 + 3) % 1_000_003);
    }
    for step in 0..2_000_000i64 {
        let k = (step * 7919) % n;
        let delta = (step % 13) + 1;
        let v = m.entry(k).or_insert(0);
        *v = (*v + delta) % 1_000_003;
    }
    let mut acc = 0i64;
    for q in 0..n {
        if let Some(&v) = m.get(&q) {
            acc = (acc + v) % 1_000_000_007;
        }
    }
    println!("{}\n{}", m.len(), acc);
}
