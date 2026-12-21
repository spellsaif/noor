package main

import "fmt"

func main() {
	const n = 1000000
	a := make([]int64, n)
	var s int64 = 42
	for i := 0; i < n; i++ {
		s = (s*1103515245 + 12345) % 2147483648
		a[i] = s
	}

	stackLo := make([]int, 0, 128)
	stackHi := make([]int, 0, 128)
	stackLo = append(stackLo, 0)
	stackHi = append(stackHi, n-1)

	for len(stackLo) > 0 {
		last := len(stackLo) - 1
		lo := stackLo[last]
		hi := stackHi[last]
		stackLo = stackLo[:last]
		stackHi = stackHi[:last]
		for lo < hi {
			mid := lo + (hi-lo)/2
			pivot := a[mid]
			l, r := lo, hi
			for l <= r {
				for a[l] < pivot {
					l++
				}
				for a[r] > pivot {
					r--
				}
				if l <= r {
					a[l], a[r] = a[r], a[l]
					l++
					r--
				}
			}
			if r-lo < hi-l {
				if l < hi {
					stackLo = append(stackLo, l)
					stackHi = append(stackHi, hi)
				}
				hi = r
			} else {
				if lo < r {
					stackLo = append(stackLo, lo)
					stackHi = append(stackHi, r)
				}
				lo = l
			}
		}
	}

	var checksum int64
	for k := 0; k < n; k++ {
		if k > 0 && a[k] < a[k-1] {
			fmt.Println(-1)
			return
		}
		checksum = (checksum + (a[k]%1000003)*int64(k+1)) % 1000000007
	}
	fmt.Println(checksum)
}
