package main

import "fmt"

func main() {
	const n = 20000000
	isPrime := make([]bool, n+1)
	for i := 2; i <= n; i++ {
		isPrime[i] = true
	}
	for p := 2; p*p <= n; p++ {
		if isPrime[p] {
			for m := p * p; m <= n; m += p {
				isPrime[m] = false
			}
		}
	}
	var count, sum int64
	for k := 2; k <= n; k++ {
		if isPrime[k] {
			count++
			sum += int64(k)
		}
	}
	fmt.Printf("%d\n%d\n", count, sum)
}
