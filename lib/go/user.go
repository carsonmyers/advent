// Package user is your personal shared utility library for Go solutions.
//
// It lives at lib/go in the adv project (module adv.local/user). Every solution scaffolded
// from the Go template already requires it through a replace directive in its go.mod, so any
// helper you add here can be imported from every solution:
//
//	import "adv.local/user"
//	...
//	total := user.Sum(in.Ints())
//
// Put helpers here that you find yourself copying between days. If a helper would be useful to
// every adv user, consider proposing it for the kit instead (sdk/spec/KIT.md, spec-first).
// The module has no dependencies; if you add some, list them in lib/go/go.mod.
package user

// Number is any built-in integer or floating-point type.
type Number interface {
	~int | ~int8 | ~int16 | ~int32 | ~int64 |
		~uint | ~uint8 | ~uint16 | ~uint32 | ~uint64 | ~uintptr |
		~float32 | ~float64
}

// Sum adds up xs (0 for an empty slice). An example helper: replace or extend it freely.
func Sum[T Number](xs []T) T {
	var s T
	for _, x := range xs {
		s += x
	}
	return s
}
