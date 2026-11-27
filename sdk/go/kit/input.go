package kit

import (
	"fmt"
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
	scanNumbers(text, false, true, func(s string) {
		n, err := strconv.Atoi(s)
		if err != nil {
			panic(fmt.Sprintf("kit.Ints: %q does not fit in an int", s))
		}
		out = append(out, n)
	})
	return out
}

// Uints returns every run of digits in text (signs ignored).
func Uints(text string) []int {
	out := []int{}
	scanNumbers(text, false, false, func(s string) {
		n, err := strconv.Atoi(s)
		if err != nil {
			panic(fmt.Sprintf("kit.Uints: %q does not fit in an int", s))
		}
		out = append(out, n)
	})
	return out
}

// Floats is like Ints but also matches a fractional part (\d+(\.\d+)?).
func Floats(text string) []float64 {
	out := []float64{}
	scanNumbers(text, true, true, func(s string) {
		f, err := strconv.ParseFloat(s, 64)
		if err != nil {
			panic(fmt.Sprintf("kit.Floats: bad number %q", s))
		}
		out = append(out, f)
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

func scanNumbers(s string, frac, signed bool, emit func(string)) {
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
		emit(s[start:j])
		i = j
	}
}
