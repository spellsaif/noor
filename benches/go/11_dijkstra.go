package main

import "fmt"

func heapPush(hd *[]int64, hn *[]int, d int64, u int) {
	*hd = append(*hd, d)
	*hn = append(*hn, u)
	idx := len(*hd) - 1
	for idx > 0 {
		parent := (idx - 1) / 2
		if (*hd)[parent] <= (*hd)[idx] {
			break
		}
		(*hd)[parent], (*hd)[idx] = (*hd)[idx], (*hd)[parent]
		(*hn)[parent], (*hn)[idx] = (*hn)[idx], (*hn)[parent]
		idx = parent
	}
}

func heapPop(hd *[]int64, hn *[]int) {
	last := len(*hd) - 1
	(*hd)[0] = (*hd)[last]
	(*hn)[0] = (*hn)[last]
	*hd = (*hd)[:last]
	*hn = (*hn)[:last]
	n := len(*hd)
	idx := 0
	for {
		left := idx*2 + 1
		right := left + 1
		smallest := idx
		if left < n && (*hd)[left] < (*hd)[smallest] {
			smallest = left
		}
		if right < n && (*hd)[right] < (*hd)[smallest] {
			smallest = right
		}
		if smallest == idx {
			break
		}
		(*hd)[idx], (*hd)[smallest] = (*hd)[smallest], (*hd)[idx]
		(*hn)[idx], (*hn)[smallest] = (*hn)[smallest], (*hn)[idx]
		idx = smallest
	}
}

func main() {
	const vCount = 50000
	const deg = 6
	to := make([]int, vCount*deg)
	wt := make([]int64, vCount*deg)
	for u := 0; u < vCount; u++ {
		for k := 0; k < deg; k++ {
			idx := u*deg + k
			to[idx] = int((int64(u)*7919 + int64(k)*104729 + 13) % vCount)
			wt[idx] = ((int64(u) + int64(k)*17) % 97) + 1
		}
	}

	const inf int64 = 1000000000000
	dist := make([]int64, vCount)
	for i := range dist {
		dist[i] = inf
	}
	dist[0] = 0
	hd := make([]int64, 0, vCount)
	hn := make([]int, 0, vCount)
	heapPush(&hd, &hn, 0, 0)

	for len(hd) > 0 {
		d := hd[0]
		cur := hn[0]
		heapPop(&hd, &hn)
		if d > dist[cur] {
			continue
		}
		base := cur * deg
		for k := 0; k < deg; k++ {
			nxt := to[base+k]
			nd := d + wt[base+k]
			if nd < dist[nxt] {
				dist[nxt] = nd
				heapPush(&hd, &hn, nd, nxt)
			}
		}
	}

	var reached, checksum int64
	for _, d := range dist {
		if d < inf {
			reached++
			checksum = (checksum + d) % 1000000007
		}
	}
	fmt.Printf("%d\n%d\n", reached, checksum)
}
