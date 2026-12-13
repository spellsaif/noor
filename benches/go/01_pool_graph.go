package main

import "fmt"

type Handle struct {
	idx uint32
	gen uint32
}

type Slot struct {
	gen      uint32
	denseIdx uint32
}

type Node struct {
	val    int64
	weight int64
	next   Handle
}

type DensePool struct {
	slots       []Slot
	values      []Node
	denseToSlot []uint32
	freeHead    uint32
}

func (p *DensePool) insert(node Node) Handle {
	d := uint32(len(p.values))
	var sidx, gen uint32
	if p.freeHead != 0xFFFFFFFF {
		sidx = p.freeHead
		p.freeHead = p.slots[sidx].denseIdx
		gen = p.slots[sidx].gen + 1
		if gen == 0 {
			gen = 1
		}
		p.slots[sidx].gen = gen
		p.slots[sidx].denseIdx = d
	} else {
		sidx = uint32(len(p.slots))
		gen = 1
		p.slots = append(p.slots, Slot{gen: 1, denseIdx: d})
	}
	p.values = append(p.values, node)
	p.denseToSlot = append(p.denseToSlot, sidx)
	return Handle{idx: sidx, gen: gen}
}

func (p *DensePool) remove(h Handle) bool {
	if h.gen == 0 || int(h.idx) >= len(p.slots) || p.slots[h.idx].gen != h.gen {
		return false
	}
	d := int(p.slots[h.idx].denseIdx)
	last := len(p.values) - 1
	if d != last {
		moved := p.denseToSlot[last]
		p.values[d] = p.values[last]
		p.denseToSlot[d] = moved
		p.slots[moved].denseIdx = uint32(d)
	}
	p.values = p.values[:last]
	p.denseToSlot = p.denseToSlot[:last]
	p.slots[h.idx].gen++
	p.slots[h.idx].denseIdx = p.freeHead
	p.freeHead = h.idx
	return true
}

func main() {
	pool := DensePool{freeHead: 0xFFFFFFFF}
	handles := make([]Handle, 0, 400000)
	prev := Handle{}

	for i := int64(0); i < 400000; i++ {
		h := pool.insert(Node{val: (i*13 + 7) % 1000003, weight: (i % 97) + 1, next: prev})
		prev = h
		handles = append(handles, h)
	}
	for r := 0; r < 400000; r += 5 {
		pool.remove(handles[r])
	}
	for j := int64(0); j < 40000; j++ {
		pool.insert(Node{val: (j*29 + 3) % 1000003, weight: (j % 53) + 1})
	}

	var checksum int64
	for pass := 0; pass < 300; pass++ {
		for idx := range pool.values {
			v := (pool.values[idx].val + pool.values[idx].weight) % 1000003
			pool.values[idx].val = v
			checksum = (checksum + v) % 1000000007
		}
	}
	fmt.Printf("%d\n%d\n", len(pool.values), checksum)
}
