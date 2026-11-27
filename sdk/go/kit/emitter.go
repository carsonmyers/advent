package kit

import (
	"bytes"
	"encoding/json"
	"fmt"
)

// Emitter is the small slice of the SDK context that kit instrumentation needs.
//
// Dependency direction: package adv (the protocol layer) imports kit, so kit cannot import
// adv. Instead kit declares this interface and *adv.Ctx satisfies it. Kit code never writes
// protocol messages itself; it only declares views and hands patch ops to the Emitter, which
// applies the verbosity gating (see package adv):
//
//   - Verbosity() < 2: kit instrumentation is a no-op (Show and WithViz check once up front).
//   - Verbosity() == 2: PatchView marks the view dirty; the Emitter re-sends a snapshot
//     (obtained from the snapshot func passed to DeclareView) at the next Frame.
//   - Verbosity() >= 3: every PatchView call becomes a "patch" message.
type Emitter interface {
	// Verbosity is the effective verbosity level (0..3).
	Verbosity() int
	// Frame marks a timeline step boundary. An empty label is omitted.
	Frame(label string)
	// DeclareView declares (or re-declares, resetting) a view whose state lives in the caller.
	// snapshot returns the view's snapshot data; it is called immediately and whenever the
	// Emitter needs a fresh snapshot (verbosity 2, at frames). props may be nil.
	DeclareView(id, kind, title string, props any, snapshot func() any)
	// PatchView sends incremental ops for a declared view. Each op is an object with an "op" key.
	PatchView(id string, ops ...Obj)
}

// Obj is an ordered JSON object written as alternating keys and values:
//
//	kit.Obj{"op", "set", "x", 1, "y", 2, "v", "#"}  // {"op":"set","x":1,"y":2,"v":"#"}
//
// Keys must be strings. Values are encoded with encoding/json (HTML escaping disabled);
// values that cannot be encoded (NaN, channels, ...) are written as their fmt.Sprint string.
type Obj []any

// MarshalJSON implements json.Marshaler, preserving key order.
func (o Obj) MarshalJSON() ([]byte, error) {
	var b bytes.Buffer
	b.WriteByte('{')
	for i := 0; i+1 < len(o); i += 2 {
		if i > 0 {
			b.WriteByte(',')
		}
		k, ok := o[i].(string)
		if !ok {
			k = fmt.Sprint(o[i])
		}
		writeJSON(&b, k)
		b.WriteByte(':')
		writeJSON(&b, o[i+1])
	}
	b.WriteByte('}')
	return b.Bytes(), nil
}

// Get returns the value stored under key.
func (o Obj) Get(key string) (any, bool) {
	for i := 0; i+1 < len(o); i += 2 {
		if o[i] == key {
			return o[i+1], true
		}
	}
	return nil, false
}

// Str returns the value under key formatted as a string ("" when absent or nil).
func (o Obj) Str(key string) string {
	v, ok := o.Get(key)
	if !ok || v == nil {
		return ""
	}
	if s, ok := v.(string); ok {
		return s
	}
	return fmt.Sprint(v)
}

func writeJSON(b *bytes.Buffer, v any) {
	if o, ok := v.(Obj); ok {
		raw, _ := o.MarshalJSON()
		b.Write(raw)
		return
	}
	var tmp bytes.Buffer
	enc := json.NewEncoder(&tmp)
	enc.SetEscapeHTML(false)
	if err := enc.Encode(v); err != nil {
		tmp.Reset()
		_ = enc.Encode(fmt.Sprint(v))
	}
	b.Write(bytes.TrimRight(tmp.Bytes(), "\n"))
}

// EncodeJSON encodes v (an Obj or any JSON-encodable value) on a single line without a trailing
// newline, using the same rules as Obj.
func EncodeJSON(v any) []byte {
	var b bytes.Buffer
	writeJSON(&b, v)
	return b.Bytes()
}
