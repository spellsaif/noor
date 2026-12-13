package main

import "fmt"

func main() {
	m := make(map[int64]int64)
	const n = int64(200000)

	for i := int64(0); i < n; i++ {
		m[i] = (i*17 + 3) % 1000003
	}
	for step := int64(0); step < 2000000; step++ {
		k := (step * 7919) % n
		delta := (step % 13) + 1
		m[k] = (m[k] + delta) % 1000003
	}
	var acc int64
	for q := int64(0); q < n; q++ {
		if v, ok := m[q]; ok {
			acc = (acc + v) % 1000000007
		}
	}
	fmt.Printf("%d\n%d\n", len(m), acc)
}
