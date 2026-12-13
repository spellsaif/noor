package main

import (
	"fmt"
	"sync"
)

func main() {
	ch := make(chan int64, 64)
	var wg sync.WaitGroup
	wg.Add(2)
	go func() {
		defer wg.Done()
		for i := int64(1); i <= 200000; i++ {
			ch <- i
		}
	}()
	go func() {
		defer wg.Done()
		for i := int64(1); i <= 200000; i++ {
			ch <- i
		}
	}()
	go func() {
		wg.Wait()
		close(ch)
	}()

	var total int64
	for v := range ch {
		total += v
	}
	fmt.Println(total)
}
