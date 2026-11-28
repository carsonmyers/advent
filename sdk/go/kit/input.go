package kit

import (
	"fmt"
	"iter"
	"strconv"
	"strings"
	"unicode"
	"unicode/utf8"
)

// Lines splits on "\n", strips one trailing "\r" per line and drops trailing empty lines.
// Interior empty lines are kept.
func Lines(text string) []string {
	parts := strings.Split(text, "\n")
	for i, p := range parts {
		parts[i] = strings.TrimSuffix(p, "\r")
	}
	n := len(parts)
	for n > 0 && parts[n-1] == "" {
		n--
	}
	return parts[:n]
}

// Blocks splits on runs of blank lines (empty after stripping "\r"). Each block is its lines
// joined with "\n"; empty blocks are dropped.
func Blocks(text string) []string {
	out := []string{}
	var cur []string
	for _, l := range strings.Split(text, "\n") {
		l = strings.TrimSuffix(l, "\r")
		if l == "" {
			if len(cur) > 0 {
				out = append(out, strings.Join(cur, "\n"))
				cur = cur[:0]
			}
			continue
		}
		cur = append(cur, l)
	}
	if len(cur) > 0 {
		out = append(out, strings.Join(cur, "\n"))
	}
	return out
}

// Sections is an alias for Blocks.
func Sections(text string) []string { return Blocks(text) }

// Words splits on any whitespace, dropping empty strings.
func Words(text string) []string { return strings.Fields(text) }

// Chars returns the Unicode scalar values of s (newlines included).
func Chars(s string) []rune { return []rune(s) }

// Ints returns every integer in text. A '-' directly before the digits is a sign only if it is
// at the start or the character before it is not alphanumeric ("x=-3" → -3, "5-8" → 5, 8).
// Panics if a number does not fit in an int.
func Ints(text string) []int {
	out := []int{}
	scanNumbers(text, false, true, func(s string) bool {
		n, err := strconv.Atoi(s)
		if err != nil {
			panic(fmt.Sprintf("kit.Ints: %q does not fit in an int", s))
		}
		out = append(out, n)
		return true
	})
	return out
}

// Uints returns every run of digits in text (signs ignored).
func Uints(text string) []int {
	out := []int{}
	scanNumbers(text, false, false, func(s string) bool {
		n, err := strconv.Atoi(s)
		if err != nil {
			panic(fmt.Sprintf("kit.Uints: %q does not fit in an int", s))
		}
		out = append(out, n)
		return true
	})
	return out
}

// Floats is like Ints but also matches a fractional part (\d+(\.\d+)?).
func Floats(text string) []float64 {
	out := []float64{}
	scanNumbers(text, true, true, func(s string) bool {
		f, err := strconv.ParseFloat(s, 64)
		if err != nil {
			panic(fmt.Sprintf("kit.Floats: bad number %q", s))
		}
		out = append(out, f)
		return true
	})
	return out
}

// IntRows applies Ints to each of Lines(text). Empty lines give empty rows.
func IntRows(text string) [][]int {
	ls := Lines(text)
	out := make([][]int, len(ls))
	for i, l := range ls {
		out[i] = Ints(l)
	}
	return out
}

func isDigit(c byte) bool { return c >= '0' && c <= '9' }

func scanNumbers(s string, frac, signed bool, emit func(string) bool) {
	i := 0
	for i < len(s) {
		if !isDigit(s[i]) {
			i++
			continue
		}
		j := i
		for j < len(s) && isDigit(s[j]) {
			j++
		}
		if frac && j+1 < len(s) && s[j] == '.' && isDigit(s[j+1]) {
			j++
			for j < len(s) && isDigit(s[j]) {
				j++
			}
		}
		start := i
		if signed && i > 0 && s[i-1] == '-' {
			if i == 1 {
				start = i - 1
			} else if r, _ := utf8.DecodeLastRuneInString(s[:i-1]); !unicode.IsLetter(r) && !unicode.IsDigit(r) {
				start = i - 1
			}
		}
		if !emit(s[start:j]) {
			return
		}
		i = j
	}
}

// Atoi parses s (surrounding whitespace ignored) as an int and panics with the text if it
// isn't one. For the many places a puzzle solution would otherwise write its own.
func Atoi(s string) int {
	n, err := strconv.Atoi(strings.TrimSpace(s))
	if err != nil {
		panic(fmt.Sprintf("kit.Atoi: %q is not an int", s))
	}
	return n
}

// Two returns two elements of xs: the first two, or the ones at the two given indices.
//
//	a, b := kit.Two(kit.Ints(line))        // xs[0], xs[1]; extra values are ignored
//	w, d := kit.Two(kit.Words(line), 0, 3)  // xs[0], xs[3]
func Two[T any](xs []T, idx ...int) (T, T) {
	i, j := 0, 1
	switch len(idx) {
	case 0:
	case 2:
		i, j = idx[0], idx[1]
	default:
		panic(fmt.Sprintf("kit.Two: want 0 or 2 indices, got %d", len(idx)))
	}
	return pick(xs, i, "Two"), pick(xs, j, "Two")
}

// Three is Two for three elements: the first three, or the ones at the three given indices.
func Three[T any](xs []T, idx ...int) (T, T, T) {
	i, j, k := 0, 1, 2
	switch len(idx) {
	case 0:
	case 3:
		i, j, k = idx[0], idx[1], idx[2]
	default:
		panic(fmt.Sprintf("kit.Three: want 0 or 3 indices, got %d", len(idx)))
	}
	return pick(xs, i, "Three"), pick(xs, j, "Three"), pick(xs, k, "Three")
}

func pick[T any](xs []T, i int, fn string) T {
	if i < 0 || i >= len(xs) {
		panic(fmt.Sprintf("kit.%s: index %d out of range (len %d)", fn, i, len(xs)))
	}
	return xs[i]
}

// Lazy versions of the input functions. Each returns an iter.Seq that does its work as it is
// ranged over and allocates no result slice. A sequence can be ranged over again, but every
// pass redoes the splitting/scanning. Measured cost (docs/sdk-review/go.md): a chain of these
// and kit/seq combinators runs about as fast as the slice helpers and about 20% slower than a
// hand-written loop. Use them to compose input shaping; collect with slices.Collect.

// LinesSeq yields the same lines as Lines(text), lazily (trailing empty lines are dropped).
func LinesSeq(text string) iter.Seq[string] {
	return func(yield func(string) bool) {
		pending := 0 // empty lines seen but not yet yielded: dropped if nothing follows them
		for l := range strings.SplitSeq(text, "\n") {
			l = strings.TrimSuffix(l, "\r")
			if l == "" {
				pending++
				continue
			}
			for ; pending > 0; pending-- {
				if !yield("") {
					return
				}
			}
			if !yield(l) {
				return
			}
		}
	}
}

// BlocksSeq yields the same blocks as Blocks(text), lazily.
func BlocksSeq(text string) iter.Seq[string] {
	return func(yield func(string) bool) {
		var cur []string
		for l := range strings.SplitSeq(text, "\n") {
			l = strings.TrimSuffix(l, "\r")
			if l != "" {
				cur = append(cur, l)
				continue
			}
			if len(cur) > 0 {
				if !yield(strings.Join(cur, "\n")) {
					return
				}
				cur = cur[:0]
			}
		}
		if len(cur) > 0 {
			yield(strings.Join(cur, "\n"))
		}
	}
}

// WordsSeq yields the same words as Words(text), lazily.
func WordsSeq(text string) iter.Seq[string] { return strings.FieldsSeq(text) }

// IntsSeq yields the same integers as Ints(text), lazily.
func IntsSeq(text string) iter.Seq[int] {
	return func(yield func(int) bool) {
		scanNumbers(text, false, true, func(s string) bool {
			n, err := strconv.Atoi(s)
			if err != nil {
				panic(fmt.Sprintf("kit.IntsSeq: %q does not fit in an int", s))
			}
			return yield(n)
		})
	}
}
