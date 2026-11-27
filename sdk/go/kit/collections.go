package kit

import (
	"cmp"
	"fmt"
	"reflect"
	"sort"
	"strings"
)

// ---------------------------------------------------------------- Counter

// Counter counts occurrences of keys. The zero value is not usable; use NewCounter.
type Counter[K comparable] struct {
	m     map[K]int
	order []K // first-seen order, for deterministic iteration
}

// CountEntry is one (key, count) pair.
type CountEntry[K comparable] struct {
	Key   K
	Count int
}

// NewCounter returns a counter seeded with items (each counted once).
func NewCounter[K comparable](items ...K) *Counter[K] {
	c := &Counter[K]{m: map[K]int{}}
	for _, it := range items {
		c.Add(it, 1)
	}
	return c
}

// Add adds n to k's count (n defaults to 1).
func (c *Counter[K]) Add(k K, n ...int) {
	d := 1
	if len(n) > 0 {
		d = n[0]
	}
	if _, ok := c.m[k]; !ok {
		c.order = append(c.order, k)
	}
	c.m[k] += d
}

// Get returns k's count (0 if never added).
func (c *Counter[K]) Get(k K) int { return c.m[k] }

// Len is the number of distinct keys.
func (c *Counter[K]) Len() int { return len(c.m) }

// Total is the sum of all counts.
func (c *Counter[K]) Total() int {
	t := 0
	for _, v := range c.m {
		t += v
	}
	return t
}

// Keys returns the distinct keys in first-seen order.
func (c *Counter[K]) Keys() []K { return append([]K(nil), c.order...) }

// MostCommon returns all entries sorted by count descending, then by key ascending in natural
// order (numbers numerically, strings lexically, Points row-major, else by fmt.Sprint).
func (c *Counter[K]) MostCommon() []CountEntry[K] {
	out := make([]CountEntry[K], 0, len(c.order))
	for _, k := range c.order {
		out = append(out, CountEntry[K]{k, c.m[k]})
	}
	sort.SliceStable(out, func(i, j int) bool {
		if out[i].Count != out[j].Count {
			return out[i].Count > out[j].Count
		}
		return CompareAny(out[i].Key, out[j].Key) < 0
	})
	return out
}

// CompareAny compares two values of the same type in natural order: numbers numerically,
// strings lexically, bools false<true, Points row-major, values with a Compare(T) int method
// by that method, and anything else by its fmt.Sprint string.
func CompareAny[T any](a, b T) int {
	if pa, ok := any(a).(Point); ok {
		return pa.Compare(any(b).(Point))
	}
	va, vb := reflect.ValueOf(a), reflect.ValueOf(b)
	if va.IsValid() && vb.IsValid() && va.Kind() == vb.Kind() {
		switch va.Kind() {
		case reflect.String:
			return strings.Compare(va.String(), vb.String())
		case reflect.Int, reflect.Int8, reflect.Int16, reflect.Int32, reflect.Int64:
			return cmp.Compare(va.Int(), vb.Int())
		case reflect.Uint, reflect.Uint8, reflect.Uint16, reflect.Uint32, reflect.Uint64, reflect.Uintptr:
			return cmp.Compare(va.Uint(), vb.Uint())
		case reflect.Float32, reflect.Float64:
			return cmp.Compare(va.Float(), vb.Float())
		case reflect.Bool:
			return cmp.Compare(b2i(va.Bool()), b2i(vb.Bool()))
		}
	}
	if c, ok := any(a).(interface{ Compare(T) int }); ok {
		return c.Compare(b)
	}
	return strings.Compare(fmt.Sprint(a), fmt.Sprint(b))
}

func b2i(b bool) int {
	if b {
		return 1
	}
	return 0
}

// ---------------------------------------------------------------- DefaultMap

// DefaultMap is a map that creates missing values with a factory on Get. Plain Go maps already
// default to the zero value, so this is only needed when the default must be constructed
// (e.g. a fresh *Counter or a non-zero value).
type DefaultMap[K comparable, V any] struct {
	M       map[K]V
	factory func() V
}

// NewDefaultMap creates a DefaultMap with the given factory.
func NewDefaultMap[K comparable, V any](factory func() V) *DefaultMap[K, V] {
	return &DefaultMap[K, V]{M: map[K]V{}, factory: factory}
}

// Get returns m[k], inserting factory() first when k is missing.
func (d *DefaultMap[K, V]) Get(k K) V {
	v, ok := d.M[k]
	if !ok {
		v = d.factory()
		d.M[k] = v
	}
	return v
}

// Set stores v under k.
func (d *DefaultMap[K, V]) Set(k K, v V) { d.M[k] = v }

// Len is the number of keys.
func (d *DefaultMap[K, V]) Len() int { return len(d.M) }

// ---------------------------------------------------------------- Interval

// Interval is an inclusive integer range [Lo, Hi].
type Interval struct{ Lo, Hi int }

// Len is Hi - Lo + 1 (0 for an empty interval with Hi < Lo).
func (iv Interval) Len() int { return max(0, iv.Hi-iv.Lo+1) }

// Contains reports Lo <= x <= Hi.
func (iv Interval) Contains(x int) bool { return iv.Lo <= x && x <= iv.Hi }

// Intersect returns the overlap of two intervals, if any.
func (iv Interval) Intersect(o Interval) (Interval, bool) {
	r := Interval{max(iv.Lo, o.Lo), min(iv.Hi, o.Hi)}
	return r, r.Lo <= r.Hi
}

// MergeIntervals sorts and coalesces overlapping or adjacent intervals.
func MergeIntervals(list []Interval) []Interval {
	s := make([]Interval, 0, len(list))
	for _, iv := range list {
		if iv.Lo <= iv.Hi {
			s = append(s, iv)
		}
	}
	sort.Slice(s, func(i, j int) bool { return s[i].Lo < s[j].Lo })
	out := []Interval{}
	for _, iv := range s {
		if n := len(out); n > 0 && iv.Lo <= out[n-1].Hi+1 {
			out[n-1].Hi = max(out[n-1].Hi, iv.Hi)
		} else {
			out = append(out, iv)
		}
	}
	return out
}

// IntervalSet is a set of integers stored as sorted, disjoint, non-adjacent intervals.
// The zero value is an empty set.
type IntervalSet struct{ ivs []Interval }

// Add inserts every integer in iv.
func (s *IntervalSet) Add(iv Interval) {
	s.ivs = MergeIntervals(append(s.ivs, iv))
}

// Remove deletes every integer in iv.
func (s *IntervalSet) Remove(iv Interval) {
	out := s.ivs[:0:0]
	for _, c := range s.ivs {
		if c.Hi < iv.Lo || c.Lo > iv.Hi {
			out = append(out, c)
			continue
		}
		if c.Lo < iv.Lo {
			out = append(out, Interval{c.Lo, iv.Lo - 1})
		}
		if c.Hi > iv.Hi {
			out = append(out, Interval{iv.Hi + 1, c.Hi})
		}
	}
	s.ivs = out
}

// Contains reports whether x is in the set.
func (s *IntervalSet) Contains(x int) bool {
	i := sort.Search(len(s.ivs), func(i int) bool { return s.ivs[i].Hi >= x })
	return i < len(s.ivs) && s.ivs[i].Lo <= x
}

// Total is the number of integers in the set.
func (s *IntervalSet) Total() int {
	t := 0
	for _, c := range s.ivs {
		t += c.Len()
	}
	return t
}

// Intervals returns a copy of the normalized intervals.
func (s *IntervalSet) Intervals() []Interval { return append([]Interval{}, s.ivs...) }

// ---------------------------------------------------------------- UnionFind

// UnionFind is a disjoint-set forest over 0..n-1 with path compression and union by size.
type UnionFind struct {
	parent, size []int
	groups       int
}

// NewUnionFind creates n singleton groups.
func NewUnionFind(n int) *UnionFind {
	u := &UnionFind{parent: make([]int, n), size: make([]int, n), groups: n}
	for i := range u.parent {
		u.parent[i] = i
		u.size[i] = 1
	}
	return u
}

// Find returns the representative of x's group.
func (u *UnionFind) Find(x int) int {
	root := x
	for u.parent[root] != root {
		root = u.parent[root]
	}
	for u.parent[x] != root {
		u.parent[x], x = root, u.parent[x]
	}
	return root
}

// Union merges the groups of a and b; true if they were previously separate.
func (u *UnionFind) Union(a, b int) bool {
	ra, rb := u.Find(a), u.Find(b)
	if ra == rb {
		return false
	}
	if u.size[ra] < u.size[rb] {
		ra, rb = rb, ra
	}
	u.parent[rb] = ra
	u.size[ra] += u.size[rb]
	u.groups--
	return true
}

// Same reports whether a and b are in the same group.
func (u *UnionFind) Same(a, b int) bool { return u.Find(a) == u.Find(b) }

// Size is the size of x's group.
func (u *UnionFind) Size(x int) int { return u.size[u.Find(x)] }

// Groups is the number of groups.
func (u *UnionFind) Groups() int { return u.groups }

// GroupSizes returns the size of every group, largest first.
func (u *UnionFind) GroupSizes() []int {
	out := []int{}
	for i := range u.parent {
		if u.Find(i) == i {
			out = append(out, u.size[i])
		}
	}
	sort.Sort(sort.Reverse(sort.IntSlice(out)))
	return out
}
