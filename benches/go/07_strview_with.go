package main

import "fmt"

type RouteStat struct {
	hits  int64
	bytes int64
}

func main() {
	routes := []string{
		"GET /api/v1/users/profile HTTP/1.1 — zero_copy_request_line_buffer",
		"GET /api/v1/orders/recent HTTP/1.1 — zero_copy_request_line_buffer",
		"GET /api/v1/health/status HTTP/1.1 — zero_copy_request_line_buffer",
		"GET /api/v1/metrics/query HTTP/1.1 — zero_copy_request_line_buffer",
	}

	counts := make(map[int64]*RouteStat, 4)
	for k := int64(0); k < 4; k++ {
		counts[k] = &RouteStat{}
	}

	const iters = 10000000
	for i := int64(0); i < iters; i++ {
		idx := i % 4
		path := routes[idx][4:25]
		st := counts[idx]
		st.hits++
		st.bytes += int64(len(path))
	}

	var checksum int64
	for j := int64(0); j < 4; j++ {
		st := counts[j]
		checksum += st.hits*(j+1) + st.bytes
	}
	fmt.Println(checksum)
}
