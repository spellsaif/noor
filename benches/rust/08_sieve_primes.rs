fn main() {
    let n: usize = 20_000_000;
    let mut is_prime = vec![true; n + 1];
    is_prime[0] = false;
    is_prime[1] = false;

    let mut p: usize = 2;
    while p * p <= n {
        if is_prime[p] {
            let mut m = p * p;
            while m <= n {
                is_prime[m] = false;
                m += p;
            }
        }
        p += 1;
    }

    let mut count: i64 = 0;
    let mut sum: i64 = 0;
    for k in 2..=n {
        if is_prime[k] {
            count += 1;
            sum += k as i64;
        }
    }
    println!("{count}\n{sum}");
}
