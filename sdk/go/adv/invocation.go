package adv

import (
	"fmt"
	"strconv"
	"strings"
)

// Format is the stdout format requested by the companion.
type Format int

const (
	// Plain prints only the answer on stdout; logs go to stderr.
	Plain Format = iota
	// Ndjson prints protocol messages, one JSON object per line.
	Ndjson
)

func (f Format) String() string {
	if f == Ndjson {
		return "ndjson"
	}
	return "plain"
}

// InputKind says whether stdin holds a sample or the real input (informational).
type InputKind int

const (
	Real InputKind = iota
	Sample
)

func (k InputKind) String() string {
	if k == Sample {
		return "sample"
	}
	return "real"
}

// Invocation mirrors adv_protocol::Invocation: how the solution was started.
type Invocation struct {
	Event     string
	Year      int
	Day       int
	Part      int
	Verbosity int
	Format    Format
	Input     InputKind
}

// InvocationError reports a missing or invalid option.
type InvocationError struct {
	Flag    string
	Value   string
	Missing bool
}

func (e *InvocationError) Error() string {
	if e.Missing {
		return "missing required option --" + e.Flag
	}
	return fmt.Sprintf("invalid value %q for --%s", e.Value, e.Flag)
}

// ParseInvocation parses process args (without argv[0]) with env fallback, following
// invocation.rs exactly: --flag value and --flag=value are accepted, the last occurrence wins,
// a trailing "--flag" with no value counts as absent, unknown flags are ignored, and ADV_<FLAG>
// env vars fill in missing flags. --year and --day default to 0 (unknown, for manual runs); --event defaults to "aoc",
// --part to 1, --verbosity to 0, --format to plain and --input to real.
func ParseInvocation(args []string, env func(string) (string, bool)) (Invocation, error) {
	get := func(flag string) (string, bool) {
		long, eq := "--"+flag, "--"+flag+"="
		var found string
		ok := false
		for i := 0; i < len(args); i++ {
			if args[i] == long {
				if i+1 < len(args) {
					found, ok = args[i+1], true
				} else {
					found, ok = "", false
				}
				i++
			} else if strings.HasPrefix(args[i], eq) {
				found, ok = args[i][len(eq):], true
			}
		}
		if ok {
			return found, true
		}
		if env != nil {
			return env("ADV_" + strings.ToUpper(flag))
		}
		return "", false
	}
	num := func(flag string, bits int, def int, required bool) (int, error) {
		v, ok := get(flag)
		if !ok {
			if required {
				return 0, &InvocationError{Flag: flag, Missing: true}
			}
			return def, nil
		}
		// Rust's unsigned FromStr accepts one leading '+'.
		n, err := strconv.ParseUint(strings.TrimPrefix(strings.TrimSpace(v), "+"), 10, bits)
		if err != nil {
			return 0, &InvocationError{Flag: flag, Value: v}
		}
		return int(n), nil
	}
	var inv Invocation
	var err error
	if inv.Year, err = num("year", 32, 0, false); err != nil {
		return inv, err
	}
	if inv.Day, err = num("day", 32, 0, false); err != nil {
		return inv, err
	}
	if inv.Part, err = num("part", 8, 1, false); err != nil {
		return inv, err
	}
	if inv.Verbosity, err = num("verbosity", 8, 0, false); err != nil {
		return inv, err
	}
	switch v, ok := get("format"); {
	case !ok || v == "plain":
		inv.Format = Plain
	case v == "ndjson":
		inv.Format = Ndjson
	default:
		return inv, &InvocationError{Flag: "format", Value: v}
	}
	switch v, ok := get("input"); {
	case !ok || v == "real":
		inv.Input = Real
	case v == "sample":
		inv.Input = Sample
	default:
		return inv, &InvocationError{Flag: "input", Value: v}
	}
	inv.Event = "aoc"
	if v, ok := get("event"); ok {
		inv.Event = v
	}
	return inv, nil
}

// Args renders the invocation as command-line flags (the companion's to_args).
func (inv Invocation) Args() []string {
	return []string{
		"--event", inv.Event,
		"--year", strconv.Itoa(inv.Year),
		"--day", strconv.Itoa(inv.Day),
		"--part", strconv.Itoa(inv.Part),
		"--verbosity", strconv.Itoa(inv.Verbosity),
		"--format", inv.Format.String(),
		"--input", inv.Input.String(),
	}
}

// Env renders the invocation as KEY=VALUE environment entries (the companion's to_env).
func (inv Invocation) Env() []string {
	a := inv.Args()
	out := make([]string, 0, len(a)/2)
	for i := 0; i < len(a); i += 2 {
		out = append(out, "ADV_"+strings.ToUpper(strings.TrimPrefix(a[i], "--"))+"="+a[i+1])
	}
	return out
}
