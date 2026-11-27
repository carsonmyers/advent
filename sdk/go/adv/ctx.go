package adv

import (
	"bufio"
	"fmt"
	"io"
	"reflect"
	"sort"
	"strings"
	"sync"
	"time"

	"adv.local/sdk/kit"
)

// ProtocolVersion is the protocol version sent in the hello message.
const ProtocolVersion = 1

// SDKName identifies this SDK in the hello message.
const SDKName = "go/0.1"

// flushEvery bounds how long buffered messages may sit in the stdout buffer.
const flushEvery = 50 * time.Millisecond

// Level is a log level.
type Level string

const (
	LevelTrace Level = "trace"
	LevelDebug Level = "debug"
	LevelInfo  Level = "info"
	LevelWarn  Level = "warn"
	LevelError Level = "error"
)

// Ctx is the solution's handle on the companion: logs, progress, watched values, views and
// frames. All output is gated on the verbosity level, so every method may be called
// unconditionally:
//
//	0  answer only (every Ctx method is a no-op)
//	1  + Log, Progress, Value
//	2  + views: declarations and snapshots; patches only mark views dirty and a fresh
//	     snapshot is sent at the next Frame (plus the sticky decorations, see GUIDE.md)
//	3  + every patch as it happens
//
// In plain format (a human running the program) the effective verbosity is at most 1, logs
// and values go to stderr, and nothing but the answer is printed on stdout.
//
// Ctx is safe for concurrent use. *Ctx implements kit.Emitter.
type Ctx struct {
	inv    Invocation
	verb   int
	ndjson bool

	mu       sync.Mutex
	out      *bufio.Writer
	errw     io.Writer
	lastSync time.Time
	views    map[string]*view
	order    []*view
	progress kit.Obj // throttled progress message not yet written
	progLast time.Time
}

var _ kit.Emitter = (*Ctx)(nil)

// NewCtx creates a context writing protocol output to stdout and plain-mode logs to stderr.
// Run creates one for you; NewCtx is for tests and custom drivers. Call Flush when done.
func NewCtx(inv Invocation, stdout, stderr io.Writer) *Ctx {
	c := &Ctx{inv: inv, ndjson: inv.Format == Ndjson, out: bufio.NewWriterSize(stdout, 64<<10), errw: stderr,
		views: map[string]*view{}, lastSync: time.Now()}
	c.verb = min(max(inv.Verbosity, 0), 3)
	if !c.ndjson {
		c.verb = min(c.verb, 1)
	}
	return c
}

// Verbosity is the effective verbosity (0..3; at most 1 in plain format).
func (c *Ctx) Verbosity() int { return c.verb }

// Invocation returns the parsed invocation.
func (c *Ctx) Invocation() Invocation { return c.inv }

// Part is the part being solved (1 or 2).
func (c *Ctx) Part() int { return c.inv.Part }

// IsSample reports whether stdin holds a sample input.
func (c *Ctx) IsSample() bool { return c.inv.Input == Sample }

// write encodes one message; the caller holds c.mu.
func (c *Ctx) write(o kit.Obj) {
	c.out.Write(kit.EncodeJSON(o))
	c.out.WriteByte('\n')
	if now := time.Now(); now.Sub(c.lastSync) >= flushEvery {
		c.out.Flush()
		c.lastSync = now
	}
}

// Flush writes any pending throttled progress and flushes stdout.
func (c *Ctx) Flush() error {
	c.mu.Lock()
	defer c.mu.Unlock()
	c.flushProgress()
	c.lastSync = time.Now()
	return c.out.Flush()
}

// ---------------------------------------------------------------- logs, progress, values

// Log logs its arguments at info level, separated by spaces (like fmt.Println).
func (c *Ctx) Log(args ...any) {
	if c.verb < 1 {
		return
	}
	c.LogAt(LevelInfo, strings.TrimSuffix(fmt.Sprintln(args...), "\n"))
}

// Logf logs a formatted message at info level.
func (c *Ctx) Logf(format string, args ...any) {
	if c.verb < 1 {
		return
	}
	c.LogAt(LevelInfo, fmt.Sprintf(format, args...))
}

// Tracef logs at trace level.
func (c *Ctx) Tracef(format string, args ...any) {
	if c.verb >= 1 {
		c.LogAt(LevelTrace, fmt.Sprintf(format, args...))
	}
}

// Debugf logs at debug level.
func (c *Ctx) Debugf(format string, args ...any) {
	if c.verb >= 1 {
		c.LogAt(LevelDebug, fmt.Sprintf(format, args...))
	}
}

// Warnf logs at warn level.
func (c *Ctx) Warnf(format string, args ...any) {
	if c.verb >= 1 {
		c.LogAt(LevelWarn, fmt.Sprintf(format, args...))
	}
}

// LogAt logs msg at the given level.
func (c *Ctx) LogAt(level Level, msg string) {
	if c.verb < 1 {
		return
	}
	c.mu.Lock()
	defer c.mu.Unlock()
	if !c.ndjson {
		if level == LevelInfo {
			fmt.Fprintln(c.errw, msg)
		} else {
			fmt.Fprintf(c.errw, "[%s] %s\n", level, msg)
		}
		return
	}
	c.write(kit.Obj{"$adv", "log", "level", string(level), "msg", msg})
}

// Progress reports done out of total (total < 0 means unknown) with an optional label.
// Messages are throttled to one per 50ms; the last one is always delivered (and done == total
// is sent immediately).
func (c *Ctx) Progress(done, total int, label ...string) {
	if c.verb < 1 || !c.ndjson {
		return
	}
	o := kit.Obj{"$adv", "progress", "done", max(done, 0)}
	if total >= 0 {
		o = append(o, "total", total)
	}
	if len(label) > 0 && label[0] != "" {
		o = append(o, "label", label[0])
	}
	c.mu.Lock()
	defer c.mu.Unlock()
	c.progress = o
	if now := time.Now(); done >= total && total >= 0 || now.Sub(c.progLast) >= flushEvery {
		c.progLast = now
		c.flushProgress()
	}
}

func (c *Ctx) flushProgress() {
	if c.progress != nil {
		c.write(c.progress)
		c.progress = nil
	}
}

// Value publishes a watched scalar (any JSON-encodable value; latest wins per frame).
func (c *Ctx) Value(name string, v any) {
	if c.verb < 1 {
		return
	}
	c.mu.Lock()
	defer c.mu.Unlock()
	if !c.ndjson {
		fmt.Fprintf(c.errw, "%s = %v\n", name, v)
		return
	}
	c.write(kit.Obj{"$adv", "value", "name", name, "value", v})
}

// reportError writes an error message (used by Run).
func (c *Ctx) reportError(msg string) {
	c.mu.Lock()
	defer c.mu.Unlock()
	if !c.ndjson {
		fmt.Fprintln(c.errw, "error: "+msg)
		return
	}
	c.write(kit.Obj{"$adv", "error", "msg", msg})
}

// ---------------------------------------------------------------- frames and layout

// Frame marks a timeline step boundary (empty label = none). At verbosity 2 it first sends a
// snapshot of every view changed since the previous frame. No-op below verbosity 2.
func (c *Ctx) Frame(label string) {
	if c.verb < 2 {
		return
	}
	c.mu.Lock()
	defer c.mu.Unlock()
	c.flushProgress()
	c.flushDirty()
	if label == "" {
		c.write(kit.Obj{"$adv", "frame"})
	} else {
		c.write(kit.Obj{"$adv", "frame", "label", label})
	}
	c.out.Flush()
	c.lastSync = time.Now()
}

// Framef is Frame with a formatted label.
func (c *Ctx) Framef(format string, args ...any) {
	if c.verb >= 2 {
		c.Frame(fmt.Sprintf(format, args...))
	}
}

// LayoutNode is a layout tree node: a view leaf or a split of children.
type LayoutNode struct {
	view     string
	split    string
	children []LayoutNode
	weights  []float64
}

// Leaf places the view with the given id.
func Leaf(id string) LayoutNode { return LayoutNode{view: id} }

// HSplit places children side by side.
func HSplit(children ...LayoutNode) LayoutNode { return LayoutNode{split: "h", children: children} }

// VSplit stacks children vertically.
func VSplit(children ...LayoutNode) LayoutNode { return LayoutNode{split: "v", children: children} }

// Weights sets relative child sizes of a split.
func (n LayoutNode) Weights(w ...float64) LayoutNode { n.weights = w; return n }

// MarshalJSON encodes {"view":id} or {"split":"h","children":[...],"weights":[...]}.
func (n LayoutNode) MarshalJSON() ([]byte, error) {
	if n.split == "" {
		return kit.Obj{"view", n.view}.MarshalJSON()
	}
	ch := n.children
	if ch == nil {
		ch = []LayoutNode{}
	}
	o := kit.Obj{"split", n.split, "children", ch}
	if len(n.weights) > 0 {
		o = append(o, "weights", n.weights)
	}
	return o.MarshalJSON()
}

// Layout arranges views on screen (verbosity ≥ 2).
func (c *Ctx) Layout(root LayoutNode) {
	if c.verb < 2 {
		return
	}
	c.mu.Lock()
	defer c.mu.Unlock()
	c.write(kit.Obj{"$adv", "layout", "root", root})
}

// ---------------------------------------------------------------- view registry

// view is the companion-side record of a declared view.
type view struct {
	id       string
	kind     string
	snapshot func() any // shadow state → snapshot data; nil = none
	dirty    bool
	decor    decorations
}

// declare registers a view and sends view (+ snapshot). Returns nil below verbosity 2.
func (c *Ctx) declare(id, kind, title string, props any, snapshot func() any) *view {
	if c.verb < 2 {
		return nil
	}
	c.mu.Lock()
	defer c.mu.Unlock()
	v := &view{id: id, kind: kind, snapshot: snapshot}
	if old, ok := c.views[id]; ok {
		for i, o := range c.order {
			if o == old {
				c.order[i] = v
			}
		}
	} else {
		c.order = append(c.order, v)
	}
	c.views[id] = v
	msg := kit.Obj{"$adv", "view", "id", id, "kind", kind}
	if title != "" {
		msg = append(msg, "title", title)
	}
	if props != nil {
		msg = append(msg, "props", props)
	}
	c.write(msg)
	if snapshot != nil {
		if data := snapshot(); data != nil {
			c.write(kit.Obj{"$adv", "snapshot", "id", id, "data", data})
		}
	}
	return v
}

// DeclareView declares (or re-declares) a view whose state lives in the caller; snapshot
// returns its snapshot data. Part of kit.Emitter; built-in handles (Grid, Array, ...) are
// usually more convenient.
func (c *Ctx) DeclareView(id, kind, title string, props any, snapshot func() any) {
	c.declare(id, kind, title, props, snapshot)
}

// PatchView sends ops for view id: emitted at verbosity 3; at verbosity 2 decorations are
// recorded and the view is marked dirty (snapshot at the next Frame). Part of kit.Emitter.
func (c *Ctx) PatchView(id string, ops ...kit.Obj) {
	if c.verb < 2 || len(ops) == 0 {
		return
	}
	c.mu.Lock()
	defer c.mu.Unlock()
	if c.verb >= 3 {
		c.writePatch(id, ops)
		return
	}
	if v := c.views[id]; v != nil {
		for _, op := range ops {
			v.decor.apply(op)
		}
		v.dirty = true
	}
}

func (c *Ctx) writePatch(id string, ops []kit.Obj) {
	c.write(kit.Obj{"$adv", "patch", "id", id, "ops", ops})
}

// flushDirty sends snapshot + decorations for every dirty view (caller holds c.mu).
func (c *Ctx) flushDirty() {
	for _, v := range c.order {
		if !v.dirty {
			continue
		}
		v.dirty = false
		if v.snapshot != nil {
			if data := v.snapshot(); data != nil {
				c.write(kit.Obj{"$adv", "snapshot", "id", v.id, "data", data})
			}
		}
		if ops := v.decor.ops(); len(ops) > 0 {
			c.writePatch(v.id, ops)
		}
	}
}

// finish flushes dirty views and pending progress at the end of a run.
func (c *Ctx) finish() {
	c.mu.Lock()
	defer c.mu.Unlock()
	c.flushProgress()
	if c.verb == 2 {
		c.flushDirty()
	}
}

// ---------------------------------------------------------------- decorations (verbosity 2)

// decorations is the sticky, non-snapshot part of a view's state, kept only at verbosity 2 so
// it can be re-sent after each frame snapshot (a snapshot clears highlights in the renderer).
// It is generic over op shapes:
//   - "highlight": per style, an ordered set of the elements of every list field (cells,
//     indices, keys, ids, nodes, edges, lines, addrs); styles are re-sent in order of last use.
//   - "clear_highlight": drops one style, or all.
//   - "marker" (keyed by x,y), "pointer" (by name; null removes), "annotate" (by line; ""
//     removes), "clear_markers".
//
// Every other op is a data op that the view's shadow state already reflects.
type decorations struct {
	styles []*hlStyle
	keyed  map[string]keyedOp
	seq    int
}

type hlStyle struct {
	style  string
	fields []string
	sets   map[string]*elemSet
}

type elemSet struct {
	seen  map[string]bool
	elems []any
}

type keyedOp struct {
	seq int
	op  kit.Obj
}

func (d *decorations) reset() { d.styles, d.keyed = nil, nil }

func (d *decorations) put(key string, op kit.Obj) {
	if d.keyed == nil {
		d.keyed = map[string]keyedOp{}
	}
	d.seq++
	d.keyed[key] = keyedOp{d.seq, op}
}

func (d *decorations) apply(op kit.Obj) bool {
	switch op.Str("op") {
	case "highlight":
		style := op.Str("style")
		var hs *hlStyle
		for i, s := range d.styles {
			if s.style == style {
				hs = s
				d.styles = append(d.styles[:i], d.styles[i+1:]...)
				break
			}
		}
		if hs == nil {
			hs = &hlStyle{style: style, sets: map[string]*elemSet{}}
		}
		d.styles = append(d.styles, hs)
		for i := 0; i+1 < len(op); i += 2 {
			k, _ := op[i].(string)
			if k == "op" || k == "style" {
				continue
			}
			set := hs.sets[k]
			if set == nil {
				set = &elemSet{seen: map[string]bool{}}
				hs.sets[k] = set
				hs.fields = append(hs.fields, k)
			}
			rv := reflect.ValueOf(op[i+1])
			if rv.Kind() != reflect.Slice && rv.Kind() != reflect.Array {
				continue
			}
			for j := 0; j < rv.Len(); j++ {
				e := rv.Index(j).Interface()
				key := string(kit.EncodeJSON(e))
				if !set.seen[key] {
					set.seen[key] = true
					set.elems = append(set.elems, e)
				}
			}
		}
		return true
	case "clear_highlight":
		if s, ok := op.Get("style"); ok && s != nil {
			for i, hs := range d.styles {
				if hs.style == fmt.Sprint(s) {
					d.styles = append(d.styles[:i], d.styles[i+1:]...)
					break
				}
			}
		} else {
			d.styles = nil
		}
		return true
	case "marker":
		d.put("marker:"+op.Str("x")+","+op.Str("y"), op)
		return true
	case "clear_markers":
		for k := range d.keyed {
			if strings.HasPrefix(k, "marker:") {
				delete(d.keyed, k)
			}
		}
		return true
	case "pointer":
		var target any
		if v, ok := op.Get("i"); ok {
			target = v
		} else {
			target, _ = op.Get("addr")
		}
		key := "pointer:" + op.Str("name")
		if target == nil || isNilPtr(target) {
			delete(d.keyed, key)
		} else {
			d.put(key, op)
		}
		return true
	case "annotate":
		key := "annotate:" + op.Str("line")
		if op.Str("text") == "" {
			delete(d.keyed, key)
		} else {
			d.put(key, op)
		}
		return true
	}
	return false
}

func isNilPtr(v any) bool {
	rv := reflect.ValueOf(v)
	return rv.Kind() == reflect.Pointer && rv.IsNil()
}

func (d *decorations) ops() []kit.Obj {
	var out []kit.Obj
	for _, hs := range d.styles {
		op := kit.Obj{"op", "highlight"}
		for _, f := range hs.fields {
			elems := hs.sets[f].elems
			if elems == nil {
				elems = []any{}
			}
			op = append(op, f, elems)
		}
		out = append(out, append(op, "style", hs.style))
	}
	if len(d.keyed) > 0 {
		ks := make([]keyedOp, 0, len(d.keyed))
		for _, k := range d.keyed {
			ks = append(ks, k)
		}
		sort.Slice(ks, func(i, j int) bool { return ks[i].seq < ks[j].seq })
		for _, k := range ks {
			out = append(out, k.op)
		}
	}
	return out
}
