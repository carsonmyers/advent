// Package adv is the Go SDK for adv puzzle solutions: it implements the stdin/stdout protocol
// (crates/adv-protocol/GUIDE.md) and hands each part an *Input and a *Ctx.
//
//	func main() { adv.Run(part1, part2) }
//
//	func part1(in *adv.Input, ctx *adv.Ctx) any {
//		g := in.Grid().Show(ctx, "map")
//		...
//		return total
//	}
//
// The kit utility library lives in package adv.local/sdk/kit.
package adv

import (
	"fmt"
	"io"
	"iter"
	"os"
	"runtime/debug"
	"strings"

	"adv.local/sdk/kit"
)

// PartFunc solves one part. The returned value is formatted with fmt.Sprint. Returning a
// non-nil error (or panicking) reports an error and exits non-zero.
type PartFunc func(in *Input, ctx *Ctx) any

// Run parses the invocation from os.Args and ADV_* env vars, reads stdin, runs the requested
// part and prints the answer, then exits (status 0 on success, 1 on a solution error, 2 on
// bad arguments). part2 may be nil while unsolved.
func Run(part1, part2 PartFunc) {
	os.Exit(RunWith(os.Args[1:], os.LookupEnv, os.Stdin, os.Stdout, os.Stderr, part1, part2))
}

// RunWith is Run with explicit process plumbing; it returns the exit status instead of exiting.
func RunWith(args []string, env func(string) (string, bool), stdin io.Reader, stdout, stderr io.Writer, part1, part2 PartFunc) int {
	inv, err := ParseInvocation(args, env)
	if err != nil {
		fmt.Fprintln(stderr, "adv:", err)
		return 2
	}
	ctx := NewCtx(inv, stdout, stderr)
	defer ctx.Flush()
	if ctx.ndjson {
		ctx.mu.Lock()
		ctx.write(kit.Obj{"$adv", "hello", "protocol", ProtocolVersion, "sdk", SDKName})
		ctx.mu.Unlock()
	}
	raw, err := io.ReadAll(stdin)
	if err != nil {
		ctx.reportError("reading stdin: " + err.Error())
		return 1
	}
	var fn PartFunc
	switch inv.Part {
	case 1:
		fn = part1
	case 2:
		fn = part2
	default:
		ctx.reportError(fmt.Sprintf("unsupported part %d", inv.Part))
		return 1
	}
	if fn == nil {
		ctx.reportError(fmt.Sprintf("part %d is not implemented", inv.Part))
		return 1
	}
	result, perr := call(fn, &Input{Text: string(raw)}, ctx)
	ctx.finish()
	if perr == "" {
		if e, ok := result.(error); ok && e != nil {
			perr = e.Error()
		} else if result == nil {
			perr = fmt.Sprintf("part %d returned nil", inv.Part)
		}
	}
	if perr != "" {
		ctx.reportError(perr)
		return 1
	}
	answer := fmt.Sprint(result)
	if ctx.ndjson {
		ctx.mu.Lock()
		ctx.write(kit.Obj{"$adv", "answer", "value", answer})
		ctx.mu.Unlock()
	} else {
		ctx.mu.Lock()
		fmt.Fprintln(ctx.out, answer)
		ctx.mu.Unlock()
	}
	return 0
}

// call runs fn, converting a panic into an error message (the stack goes to stderr).
func call(fn PartFunc, in *Input, ctx *Ctx) (result any, perr string) {
	defer func() {
		if r := recover(); r != nil {
			perr = fmt.Sprintf("panic: %v", r)
			ctx.Flush()
			fmt.Fprintf(ctx.errw, "%s\n%s", perr, debug.Stack())
		}
	}()
	return fn(in, ctx), ""
}

// Input is the puzzle input read from stdin, with the kit shaping functions as methods.
type Input struct {
	// Text is stdin exactly as read (CRLF line endings are not normalized).
	Text string
}

// String returns the raw text.
func (in *Input) String() string { return in.Text }

// Trimmed returns the text without surrounding whitespace.
func (in *Input) Trimmed() string { return strings.TrimSpace(in.Text) }

// Lines: see kit.Lines.
func (in *Input) Lines() []string { return kit.Lines(in.Text) }

// Blocks: see kit.Blocks.
func (in *Input) Blocks() []string { return kit.Blocks(in.Text) }

// Sections is an alias for Blocks.
func (in *Input) Sections() []string { return kit.Blocks(in.Text) }

// Words: see kit.Words.
func (in *Input) Words() []string { return kit.Words(in.Text) }

// Chars: see kit.Chars.
func (in *Input) Chars() []rune { return kit.Chars(in.Text) }

// Ints: see kit.Ints.
func (in *Input) Ints() []int { return kit.Ints(in.Text) }

// Uints: see kit.Uints.
func (in *Input) Uints() []int { return kit.Uints(in.Text) }

// Floats: see kit.Floats.
func (in *Input) Floats() []float64 { return kit.Floats(in.Text) }

// IntRows: see kit.IntRows.
func (in *Input) IntRows() [][]int { return kit.IntRows(in.Text) }

// Grid parses a character grid (kit.ParseGrid).
func (in *Input) Grid() *kit.Grid[rune] { return kit.ParseGrid(in.Text) }

// DigitGrid parses a digit grid (kit.DigitGrid).
func (in *Input) DigitGrid() *kit.Grid[int] { return kit.DigitGrid(in.Text) }

// Parse matches the whole (trimmed) input against a pattern (kit.Parse).
func (in *Input) Parse(pattern string) (kit.Parsed, bool) {
	return kit.Parse(pattern, strings.TrimRight(in.Text, "\r\n"))
}

// ParseLines applies a pattern to every line (kit.ParseLines).
func (in *Input) ParseLines(pattern string) []*kit.Parsed { return kit.ParseLines(pattern, in.Text) }

// MustParse is Parse that panics when the input doesn't match (kit.MustParse).
func (in *Input) MustParse(pattern string) kit.Parsed {
	return kit.MustParse(pattern, strings.TrimRight(in.Text, "\r\n"))
}

// MustParseLines applies a pattern to every line and panics on the first line that doesn't
// match, with its line number (kit.MustParseLines).
func (in *Input) MustParseLines(pattern string) []kit.Parsed {
	return kit.MustParseLines(pattern, in.Text)
}

// Lazy versions (iter.Seq); see kit.LinesSeq for their cost.

// LinesSeq yields the lines lazily (kit.LinesSeq).
func (in *Input) LinesSeq() iter.Seq[string] { return kit.LinesSeq(in.Text) }

// BlocksSeq yields the blank-line-separated blocks lazily (kit.BlocksSeq).
func (in *Input) BlocksSeq() iter.Seq[string] { return kit.BlocksSeq(in.Text) }

// WordsSeq yields the words lazily (kit.WordsSeq).
func (in *Input) WordsSeq() iter.Seq[string] { return kit.WordsSeq(in.Text) }

// IntsSeq yields the integers lazily (kit.IntsSeq).
func (in *Input) IntsSeq() iter.Seq[int] { return kit.IntsSeq(in.Text) }

// ParseSeq yields (line index, Parsed) for every line, panicking on a line that doesn't match
// (kit.ParseSeq).
func (in *Input) ParseSeq(pattern string) iter.Seq2[int, kit.Parsed] {
	return kit.ParseSeq(pattern, in.Text)
}
