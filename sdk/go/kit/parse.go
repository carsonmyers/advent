package kit

import (
	"fmt"
	"iter"
	"regexp"
	"strconv"
	"strings"
	"sync"
)

// Parsed holds the captures of a successful Parse. Values are string, int64 or float64
// depending on the placeholder ({} / {:w} → string, {:d} → int64, {:f} → float64).
// Names is nil for patterns with unnamed placeholders.
//
// The accessors take a key k of type any: an int is a capture index, a string is a capture
// name. Any other key type panics. (Go methods can't have type parameters, so this is the
// only way to have one accessor for both; it costs about 0.5 ns per call over a typed index
// and does not allocate, see docs/sdk-review/go.md.)
type Parsed struct {
	Values []any
	Names  []string
}

// Len is the number of captures.
func (p Parsed) Len() int { return len(p.Values) }

// IsNamed reports whether the pattern used named placeholders.
func (p Parsed) IsNamed() bool { return p.Names != nil }

// Get returns the named capture and whether it exists.
func (p Parsed) Get(name string) (any, bool) {
	for i, n := range p.Names {
		if n == name {
			return p.Values[i], true
		}
	}
	return nil, false
}

func (p Parsed) value(k any) any {
	switch k := k.(type) {
	case int:
		if k < 0 || k >= len(p.Values) {
			panic(fmt.Sprintf("kit.Parsed: index %d out of range (%d captures)", k, len(p.Values)))
		}
		return p.Values[k]
	case string:
		v, ok := p.Get(k)
		if !ok {
			panic(fmt.Sprintf("kit.Parsed: no capture named %q", k))
		}
		return v
	}
	panic(fmt.Sprintf("kit.Parsed: key must be an int index or a string name, got %T", k))
}

// Any returns capture k (an int index or a string name).
func (p Parsed) Any(k any) any { return p.value(k) }

// Int returns capture k as an int64 (string captures are converted; panics if not numeric).
func (p Parsed) Int(k any) int64 { return toInt64(p.value(k)) }

// Float returns capture k as a float64.
func (p Parsed) Float(k any) float64 { return toFloat(p.value(k)) }

// Str returns capture k as a string.
func (p Parsed) Str(k any) string { return fmt.Sprint(p.value(k)) }

// Int2 returns two captures as int64s: x, y := p.Int2(0, 1) or p.Int2("x", "y").
func (p Parsed) Int2(a, b any) (int64, int64) { return p.Int(a), p.Int(b) }

// Int3 returns three captures as int64s.
func (p Parsed) Int3(a, b, c any) (int64, int64, int64) { return p.Int(a), p.Int(b), p.Int(c) }

// Str2 returns two captures as strings.
func (p Parsed) Str2(a, b any) (string, string) { return p.Str(a), p.Str(b) }

// Str3 returns three captures as strings.
func (p Parsed) Str3(a, b, c any) (string, string, string) { return p.Str(a), p.Str(b), p.Str(c) }

// Ints returns every capture as an int64, in order (panics on a non-numeric capture).
func (p Parsed) Ints() []int64 {
	out := make([]int64, len(p.Values))
	for i, v := range p.Values {
		out[i] = toInt64(v)
	}
	return out
}

// Map returns the named captures as a map (empty for unnamed patterns).
func (p Parsed) Map() map[string]any {
	m := make(map[string]any, len(p.Names))
	for i, n := range p.Names {
		m[n] = p.Values[i]
	}
	return m
}

func toInt64(v any) int64 {
	switch x := v.(type) {
	case int64:
		return x
	case int:
		return int64(x)
	case float64:
		return int64(x)
	case string:
		n, err := strconv.ParseInt(strings.TrimSpace(x), 10, 64)
		if err != nil {
			panic(fmt.Sprintf("kit.Parsed: %q is not an int", x))
		}
		return n
	}
	panic(fmt.Sprintf("kit.Parsed: %v is not an int", v))
}

func toFloat(v any) float64 {
	switch x := v.(type) {
	case int64:
		return float64(x)
	case int:
		return float64(x)
	case float64:
		return x
	case string:
		f, err := strconv.ParseFloat(strings.TrimSpace(x), 64)
		if err != nil {
			panic(fmt.Sprintf("kit.Parsed: %q is not a float", x))
		}
		return f
	}
	panic(fmt.Sprintf("kit.Parsed: %v is not a float", v))
}

type pattern struct {
	re    *regexp.Regexp
	types []byte // 's', 'd', 'f'
	names []string
}

var patternCache sync.Map // string → *pattern

func compilePattern(pat string) *pattern {
	if p, ok := patternCache.Load(pat); ok {
		return p.(*pattern)
	}
	var re strings.Builder
	re.WriteString(`(?s)^`)
	var lit strings.Builder
	flush := func() {
		re.WriteString(regexp.QuoteMeta(lit.String()))
		lit.Reset()
	}
	p := &pattern{}
	named, unnamed := false, false
	for i := 0; i < len(pat); i++ {
		c := pat[i]
		switch {
		case c == '{' && i+1 < len(pat) && pat[i+1] == '{':
			lit.WriteByte('{')
			i++
		case c == '}' && i+1 < len(pat) && pat[i+1] == '}':
			lit.WriteByte('}')
			i++
		case c == '{':
			end := strings.IndexByte(pat[i:], '}')
			if end < 0 {
				panic(fmt.Sprintf("kit.Parse: unclosed placeholder in %q", pat))
			}
			spec := pat[i+1 : i+end]
			i += end
			name, typ, _ := strings.Cut(spec, ":")
			flush()
			switch typ {
			case "":
				re.WriteString(`(.*?)`)
				p.types = append(p.types, 's')
			case "w":
				re.WriteString(`(\S+)`)
				p.types = append(p.types, 's')
			case "d":
				re.WriteString(`(-?\d+)`)
				p.types = append(p.types, 'd')
			case "f":
				re.WriteString(`(-?\d+(?:\.\d+)?)`)
				p.types = append(p.types, 'f')
			default:
				panic(fmt.Sprintf("kit.Parse: unknown placeholder type %q in %q", typ, pat))
			}
			if name == "" {
				unnamed = true
			} else {
				named = true
			}
			p.names = append(p.names, name)
		default:
			lit.WriteByte(c)
		}
	}
	flush()
	re.WriteString(`$`)
	if named && unnamed {
		panic(fmt.Sprintf("kit.Parse: pattern %q mixes named and unnamed placeholders", pat))
	}
	if !named {
		p.names = nil
	}
	p.re = regexp.MustCompile(re.String())
	patternCache.Store(pat, p)
	return p
}

// Parse matches s against a scanf-style pattern (see KIT.md): {} lazy string, {:d} int,
// {:f} float, {:w} non-space word; {name:d} etc. for named captures; {{ and }} are literal
// braces. The whole string must match; otherwise it returns (Parsed{}, false).
// Panics on a malformed pattern or one that mixes named and unnamed placeholders.
func Parse(pattern, s string) (Parsed, bool) {
	p := compilePattern(pattern)
	m := p.re.FindStringSubmatch(s)
	if m == nil {
		return Parsed{}, false
	}
	vals := make([]any, len(p.types))
	for i, t := range p.types {
		raw := m[i+1]
		switch t {
		case 'd':
			n, err := strconv.ParseInt(raw, 10, 64)
			if err != nil {
				panic(fmt.Sprintf("kit.Parse: %q does not fit in an int64", raw))
			}
			vals[i] = n
		case 'f':
			f, _ := strconv.ParseFloat(raw, 64)
			vals[i] = f
		default:
			vals[i] = raw
		}
	}
	return Parsed{Values: vals, Names: p.names}, true
}

// MustParse is Parse that panics, with the pattern and the text, when s doesn't match.
func MustParse(pattern, s string) Parsed {
	p, ok := Parse(pattern, s)
	if !ok {
		panic(fmt.Sprintf("kit.MustParse: %q does not match %q", s, pattern))
	}
	return p
}

// MustParseLines applies Parse to each of Lines(text) and panics on the first line that
// doesn't match, naming its 1-based line number and text. Use ParseLines to get nil for
// non-matching lines instead.
func MustParseLines(pattern, text string) []Parsed {
	ls := Lines(text)
	out := make([]Parsed, len(ls))
	for i, l := range ls {
		p, ok := Parse(pattern, l)
		if !ok {
			panic(fmt.Sprintf("kit.MustParseLines: line %d %q does not match %q", i+1, l, pattern))
		}
		out[i] = p
	}
	return out
}

// ParseSeq yields (line index, Parsed) for each of Lines(text), lazily, and panics like
// MustParseLines on a line that doesn't match.
func ParseSeq(pattern, text string) iter.Seq2[int, Parsed] {
	return func(yield func(int, Parsed) bool) {
		i := 0
		for l := range LinesSeq(text) {
			p, ok := Parse(pattern, l)
			if !ok {
				panic(fmt.Sprintf("kit.ParseSeq: line %d %q does not match %q", i+1, l, pattern))
			}
			if !yield(i, p) {
				return
			}
			i++
		}
	}
}

// ParseLines applies Parse to each of Lines(text). Non-matching lines give nil.
func ParseLines(pattern, text string) []*Parsed {
	ls := Lines(text)
	out := make([]*Parsed, len(ls))
	for i, l := range ls {
		if p, ok := Parse(pattern, l); ok {
			out[i] = &p
		}
	}
	return out
}
