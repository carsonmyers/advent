package kit

import (
	"fmt"
	"regexp"
	"strconv"
	"strings"
	"sync"
)

// Parsed holds the captures of a successful Parse. Values are string, int or float64
// depending on the placeholder ({} / {:w} → string, {:d} → int, {:f} → float64).
// Names is nil for patterns with unnamed placeholders.
type Parsed struct {
	Values []any
	Names  []string
}

// Len is the number of captures.
func (p Parsed) Len() int { return len(p.Values) }

// Any returns capture i.
func (p Parsed) Any(i int) any { return p.Values[i] }

// Int returns capture i as an int (string captures are converted; panics if not numeric).
func (p Parsed) Int(i int) int { return toInt(p.Values[i]) }

// Float returns capture i as a float64.
func (p Parsed) Float(i int) float64 { return toFloat(p.Values[i]) }

// Str returns capture i as a string.
func (p Parsed) Str(i int) string { return fmt.Sprint(p.Values[i]) }

// IsNamed reports whether the pattern used named placeholders.
func (p Parsed) IsNamed() bool { return p.Names != nil }

// Get returns the named capture.
func (p Parsed) Get(name string) (any, bool) {
	for i, n := range p.Names {
		if n == name {
			return p.Values[i], true
		}
	}
	return nil, false
}

func (p Parsed) must(name string) any {
	v, ok := p.Get(name)
	if !ok {
		panic(fmt.Sprintf("kit.Parsed: no capture named %q", name))
	}
	return v
}

// IntOf returns the named capture as an int.
func (p Parsed) IntOf(name string) int { return toInt(p.must(name)) }

// FloatOf returns the named capture as a float64.
func (p Parsed) FloatOf(name string) float64 { return toFloat(p.must(name)) }

// StrOf returns the named capture as a string.
func (p Parsed) StrOf(name string) string { return fmt.Sprint(p.must(name)) }

// Map returns the named captures as a map (empty for unnamed patterns).
func (p Parsed) Map() map[string]any {
	m := make(map[string]any, len(p.Names))
	for i, n := range p.Names {
		m[n] = p.Values[i]
	}
	return m
}

func toInt(v any) int {
	switch x := v.(type) {
	case int:
		return x
	case float64:
		return int(x)
	case string:
		n, err := strconv.Atoi(strings.TrimSpace(x))
		if err != nil {
			panic(fmt.Sprintf("kit.Parsed: %q is not an int", x))
		}
		return n
	}
	panic(fmt.Sprintf("kit.Parsed: %v is not an int", v))
}

func toFloat(v any) float64 {
	switch x := v.(type) {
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
			n, err := strconv.Atoi(raw)
			if err != nil {
				panic(fmt.Sprintf("kit.Parse: %q does not fit in an int", raw))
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
