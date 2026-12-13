package main

import "fmt"

type Span struct {
	start uint32
	len   uint32
}

type Tok struct {
	kind int64
	span Span
}

func main() {
	seed := []byte("token-payload-benchmark-over-twenty-three-bytes-alpha-beta-gamma-delta")
	var checksum int64
	for iter := 0; iter < 4000; iter++ {
		var strBuf []byte
		var toks []Tok
		for j := int64(0); j < 200; j++ {
			start := uint32(len(strBuf))
			slen := uint32(len(seed))
			strBuf = append(strBuf, seed...)
			toks = append(toks, Tok{kind: j % 7, span: Span{start: start, len: slen}})
		}
		for _, t := range toks {
			checksum = (checksum + t.kind + int64(t.span.len) + int64(t.span.start%17)) % 1000000007
		}
	}
	fmt.Println(checksum)
}
