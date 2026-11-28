package kit

import (
	"fmt"
	"iter"
	"math"
	"math/big"
	"sort"
)

// GCD returns the non-negative greatest common divisor.
func GCD(a, b int) int {
	a, b = abs(a), abs(b)
	for b != 0 {
		a, b = b, a%b
	}
	return a
}

// LCM returns the non-negative least common multiple of values (1 for none, 0 if any is 0).
func LCM(values ...int) int {
	l := 1
	for _, v := range values {
		v = abs(v)
		if v == 0 {
			return 0
		}
		l = l / GCD(l, v) * v
	}
	return l
}

// CRT solves x ≡ residues[i] (mod moduli[i]) for all i with the generalized Chinese remainder
// theorem (moduli need not be coprime). It returns the smallest non-negative x and the combined
// modulus M, or ok=false when there is no solution. Moduli must be positive. Intermediate math
// uses math/big; panics if x or M does not fit in an int (use CRTBig then).
func CRT(residues, moduli []int) (x, m int, ok bool) {
	bx, bm, ok := CRTBig(residues, moduli)
	if !ok {
		return 0, 0, false
	}
	if !bx.IsInt64() || !bm.IsInt64() || bm.Int64() > math.MaxInt {
		panic("kit.CRT: result overflows int; use kit.CRTBig")
	}
	return int(bx.Int64()), int(bm.Int64()), true
}

// CRTBig is CRT with big.Int results.
func CRTBig(residues, moduli []int) (x, m *big.Int, ok bool) {
	if len(residues) != len(moduli) {
		panic("kit.CRT: residues and moduli differ in length")
	}
	x, m = big.NewInt(0), big.NewInt(1)
	for i := range moduli {
		if moduli[i] <= 0 {
			panic(fmt.Sprintf("kit.CRT: modulus %d is not positive", moduli[i]))
		}
		m2 := big.NewInt(int64(moduli[i]))
		r2 := new(big.Int).Mod(big.NewInt(int64(residues[i])), m2)
		g := new(big.Int).GCD(nil, nil, m, m2)
		diff := new(big.Int).Sub(r2, x)
		if new(big.Int).Mod(diff, g).Sign() != 0 {
			return nil, nil, false
		}
		m1g := new(big.Int).Quo(m, g)
		m2g := new(big.Int).Quo(m2, g)
		t := new(big.Int).Quo(diff, g)
		if m2g.Cmp(big.NewInt(1)) != 0 {
			inv := new(big.Int).ModInverse(new(big.Int).Mod(m1g, m2g), m2g)
			t.Mul(t, inv)
		}
		t.Mod(t, m2g)
		x.Add(x, t.Mul(t, m))
		m.Mul(m1g, m2)
		x.Mod(x, m)
	}
	return x, m, true
}

// Shoelace returns the absolute area of a polygon given by its vertices in order.
func Shoelace(points []Point) float64 {
	return float64(abs(twiceArea(points))) / 2
}

func twiceArea(points []Point) int {
	s := 0
	for i, p := range points {
		q := points[(i+1)%len(points)]
		s += p.X*q.Y - q.X*p.Y
	}
	return s
}

// LatticePoints applies Pick's theorem to a lattice polygon given by its vertices in order:
// boundary is the number of lattice points on the edges, interior the number strictly inside.
func LatticePoints(points []Point) (interior, boundary int) {
	for i, p := range points {
		q := points[(i+1)%len(points)]
		boundary += GCD(q.X-p.X, q.Y-p.Y)
	}
	a2 := abs(twiceArea(points))
	interior = (a2 - boundary + 2) / 2
	return interior, boundary
}

// BinarySearch returns the first x in [lo, hi) for which pred is true (pred must be monotone:
// false…false true…true), or hi if there is none.
func BinarySearch(lo, hi int, pred func(int) bool) int {
	if hi <= lo {
		return hi
	}
	return lo + sort.Search(hi-lo, func(i int) bool { return pred(lo + i) })
}

// Memo wraps a recursive function with a cache. f receives the memoized function itself as
// rec, so recursion goes through the cache:
//
//	var count func(string) int
//	count = kit.Memo(func(rec func(string) int, n string) int { ... rec(child) ... })
func Memo[K comparable, V any](f func(rec func(K) V, k K) V) func(K) V {
	cache := map[K]V{}
	var rec func(K) V
	rec = func(k K) V {
		if v, ok := cache[k]; ok {
			return v
		}
		v := f(rec, k)
		cache[k] = v
		return v
	}
	return rec
}

// Memoize caches a non-recursive function. Use a struct key for several arguments.
func Memoize[K comparable, V any](f func(K) V) func(K) V {
	return Memo(func(_ func(K) V, k K) V { return f(k) })
}

// CombinationsSeq yields every k-combination of items in itertools order, lazily. The yielded
// slice is reused between iterations; copy it (slices.Clone) to keep it.
func CombinationsSeq[T any](items []T, k int) iter.Seq[[]T] {
	return func(yield func([]T) bool) { forEachCombination(items, k, yield) }
}

func forEachCombination[T any](items []T, k int, f func([]T) bool) {
	n := len(items)
	if k < 0 || k > n {
		return
	}
	idx := make([]int, k)
	for i := range idx {
		idx[i] = i
	}
	buf := make([]T, k)
	for {
		for i, j := range idx {
			buf[i] = items[j]
		}
		if !f(buf) {
			return
		}
		i := k - 1
		for i >= 0 && idx[i] == i+n-k {
			i--
		}
		if i < 0 {
			return
		}
		idx[i]++
		for j := i + 1; j < k; j++ {
			idx[j] = idx[j-1] + 1
		}
	}
}

// Combinations returns every k-combination of items in itertools order.
func Combinations[T any](items []T, k int) [][]T {
	out := [][]T{}
	forEachCombination(items, k, func(c []T) bool {
		out = append(out, append([]T(nil), c...))
		return true
	})
	return out
}

// PermutationsSeq yields every permutation of items in itertools (lexicographic by position)
// order, lazily. The yielded slice is reused between iterations; copy it to keep it.
func PermutationsSeq[T any](items []T) iter.Seq[[]T] {
	return func(yield func([]T) bool) { forEachPermutation(items, yield) }
}

func forEachPermutation[T any](items []T, f func([]T) bool) {
	n := len(items)
	used := make([]bool, n)
	buf := make([]T, 0, n)
	var rec func() bool
	rec = func() bool {
		if len(buf) == n {
			return f(buf)
		}
		for i := 0; i < n; i++ {
			if used[i] {
				continue
			}
			used[i] = true
			buf = append(buf, items[i])
			if !rec() {
				return false
			}
			buf = buf[:len(buf)-1]
			used[i] = false
		}
		return true
	}
	rec()
}

// Permutations returns every permutation of items in itertools order.
func Permutations[T any](items []T) [][]T {
	out := [][]T{}
	forEachPermutation(items, func(p []T) bool {
		out = append(out, append([]T(nil), p...))
		return true
	})
	return out
}

// Number is the constraint for Sum, Product, Abs and Sign.
type Number interface {
	~int | ~int8 | ~int16 | ~int32 | ~int64 |
		~uint | ~uint8 | ~uint16 | ~uint32 | ~uint64 | ~uintptr |
		~float32 | ~float64
}

// Sum returns the sum of xs (0 for none). For the largest/smallest use slices.Max/slices.Min.
func Sum[T Number](xs []T) T {
	var t T
	for _, x := range xs {
		t += x
	}
	return t
}

// Product returns the product of xs (1 for none).
func Product[T Number](xs []T) T {
	t := T(1)
	for _, x := range xs {
		t *= x
	}
	return t
}

// Abs returns |x|.
func Abs[T Number](x T) T {
	if x < 0 {
		return -x
	}
	return x
}

// Sign returns -1, 0 or 1.
func Sign[T Number](x T) T {
	switch {
	case x < 0:
		return T(0) - 1
	case x > 0:
		return 1
	}
	return 0
}
