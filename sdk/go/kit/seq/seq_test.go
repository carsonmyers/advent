package seq

import (
	"slices"
	"testing"

	"adv.local/sdk/kit"
)

func TestChain(t *testing.T) {
	evens := Filter(Map(kit.LinesSeq("1\n2\n3\n4\n"), kit.Atoi), func(n int) bool { return n%2 == 0 })
	if got := slices.Collect(evens); !slices.Equal(got, []int{2, 4}) {
		t.Fatal(got)
	}
	if Sum(evens) != 6 || Count(evens) != 2 {
		t.Fatal("re-ranging a sequence should redo the work and give the same result")
	}
	nums := slices.Values([]int{1, 2, 3, 4, 5})
	if got := slices.Collect(Take(Skip(nums, 1), 3)); !slices.Equal(got, []int{2, 3, 4}) {
		t.Fatal(got)
	}
	if got := slices.Collect(Take(nums, 0)); len(got) != 0 {
		t.Fatal(got)
	}
	var chunks [][]int
	for c := range Chunk(nums, 2) {
		chunks = append(chunks, c)
	}
	if len(chunks) != 3 || !slices.Equal(chunks[0], []int{1, 2}) || !slices.Equal(chunks[2], []int{5}) {
		t.Fatal(chunks)
	}
	var wins [][]int
	for w := range Window(nums, 3) {
		wins = append(wins, slices.Clone(w))
	}
	if len(wins) != 3 || !slices.Equal(wins[2], []int{3, 4, 5}) {
		t.Fatal(wins)
	}
	for i, v := range Enumerate(slices.Values([]string{"a", "b"})) {
		if (i == 0) != (v == "a") {
			t.Fatal(i, v)
		}
	}
	var pairs []string
	for a, b := range Zip(slices.Values([]string{"x", "y", "z"}), slices.Values([]int{1, 2})) {
		pairs = append(pairs, a+string(rune('0'+b)))
	}
	if !slices.Equal(pairs, []string{"x1", "y2"}) {
		t.Fatal(pairs)
	}
	if CountFunc(nums, func(n int) bool { return n > 2 }) != 3 || Reduce(nums, "", func(a string, n int) string { return a + "." }) != "....." {
		t.Fatal("CountFunc/Reduce")
	}
}
