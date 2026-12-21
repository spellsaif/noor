fn main() {
    let n: usize = 1_000_000;
    let mut a: Vec<i64> = Vec::with_capacity(n);
    let mut s: i64 = 42;
    for _ in 0..n {
        s = (s * 1103515245 + 12345) % 2147483648;
        a.push(s);
    }

    let mut stack_lo: Vec<isize> = Vec::with_capacity(128);
    let mut stack_hi: Vec<isize> = Vec::with_capacity(128);
    stack_lo.push(0);
    stack_hi.push((n - 1) as isize);

    while let (Some(mut lo), Some(mut hi)) = (stack_lo.pop(), stack_hi.pop()) {
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            let pivot = a[mid as usize];
            let mut l = lo;
            let mut r = hi;
            while l <= r {
                while a[l as usize] < pivot { l += 1; }
                while a[r as usize] > pivot { r -= 1; }
                if l <= r {
                    a.swap(l as usize, r as usize);
                    l += 1;
                    r -= 1;
                }
            }
            if r - lo < hi - l {
                if l < hi { stack_lo.push(l); stack_hi.push(hi); }
                hi = r;
            } else {
                if lo < r { stack_lo.push(lo); stack_hi.push(r); }
                lo = l;
            }
        }
    }

    let mut checksum: i64 = 0;
    for k in 0..n {
        if k > 0 && a[k] < a[k - 1] {
            println!("-1");
            return;
        }
        checksum = (checksum + (a[k] % 1000003) * (k as i64 + 1)) % 1000000007;
    }
    println!("{checksum}");
}
