// Package seq has small combinators over iter.Seq for shaping puzzle input lazily:
//
//	evens := seq.Filter(seq.Map(kit.LinesSeq(in.Text), kit.Atoi), func(n int) bool { return n%2 == 0 })
//	total := seq.Sum(evens)
//
// They are plain functions, not methods: Go methods can't add type parameters, so Map can't be a
// method on a sequence type. Nested calls read inside-out; name intermediate sequences when a
// chain gets long.
//
// Cost (measured, docs/sdk-review/go.md): a chain of these runs about as fast as building
// intermediate slices, allocates nothing for the chain itself, and is about 20% slower than a
// hand-written loop, because each element passes through a function call per stage. A sequence
// can be ranged over again, but every pass redoes all the work. Use slices.Collect, slices.Sorted,
// maps.Collect from the standard library to turn a sequence back into a collection.
package seq

import (
	"iter"

	"adv.local/sdk/kit"
)

// Map yields f(v) for each v of s.
func Map[T, U any](s iter.Seq[T], f func(T) U) iter.Seq[U] {
	return func(yield func(U) bool) {
		for v := range s {
			if !yield(f(v)) {
				return
			}
		}
	}
}

// Filter yields the values of s for which keep returns true.
func Filter[T any](s iter.Seq[T], keep func(T) bool) iter.Seq[T] {
	return func(yield func(T) bool) {
		for v := range s {
			if keep(v) && !yield(v) {
				return
			}
		}
	}
}

// Take yields the first n values of s.
func Take[T any](s iter.Seq[T], n int) iter.Seq[T] {
	return func(yield func(T) bool) {
		if n <= 0 {
			return
		}
		i := 0
		for v := range s {
			if !yield(v) {
				return
			}
			if i++; i == n {
				return
			}
		}
	}
}

// Skip yields the values of s after the first n.
func Skip[T any](s iter.Seq[T], n int) iter.Seq[T] {
	return func(yield func(T) bool) {
		i := 0
		for v := range s {
			if i < n {
				i++
				continue
			}
			if !yield(v) {
				return
			}
		}
	}
}

// Enumerate yields (index, value) pairs, counting from 0.
func Enumerate[T any](s iter.Seq[T]) iter.Seq2[int, T] {
	return func(yield func(int, T) bool) {
		i := 0
		for v := range s {
			if !yield(i, v) {
				return
			}
			i++
		}
	}
}

// Chunk yields consecutive groups of n values; the last group may be shorter. Each group is a new
// slice, so groups can be kept (one allocation per group).
func Chunk[T any](s iter.Seq[T], n int) iter.Seq[[]T] {
	if n <= 0 {
		panic("seq.Chunk: n must be positive")
	}
	return func(yield func([]T) bool) {
		buf := make([]T, 0, n)
		for v := range s {
			buf = append(buf, v)
			if len(buf) == n {
				if !yield(buf) {
					return
				}
				buf = make([]T, 0, n)
			}
		}
		if len(buf) > 0 {
			yield(buf)
		}
	}
}

// Window yields every run of n consecutive values (sliding by one). The yielded slice is reused
// between iterations; copy it (slices.Clone) to keep it. No allocation per window.
func Window[T any](s iter.Seq[T], n int) iter.Seq[[]T] {
	if n <= 0 {
		panic("seq.Window: n must be positive")
	}
	return func(yield func([]T) bool) {
		buf := make([]T, 0, n)
		for v := range s {
			if len(buf) == n {
				copy(buf, buf[1:])
				buf[n-1] = v
			} else {
				buf = append(buf, v)
			}
			if len(buf) == n && !yield(buf) {
				return
			}
		}
	}
}

// Zip yields pairs from a and b until either ends. It drives b with iter.Pull, which runs b on a
// separate coroutine: correct, but noticeably slower per element than the other combinators.
// When both sides are slices, index them in a loop instead.
func Zip[A, B any](a iter.Seq[A], b iter.Seq[B]) iter.Seq2[A, B] {
	return func(yield func(A, B) bool) {
		next, stop := iter.Pull(b)
		defer stop()
		for va := range a {
			vb, ok := next()
			if !ok || !yield(va, vb) {
				return
			}
		}
	}
}

// Sum adds up the values of s.
func Sum[T kit.Number](s iter.Seq[T]) T {
	var t T
	for v := range s {
		t += v
	}
	return t
}

// Count returns the number of values in s.
func Count[T any](s iter.Seq[T]) int {
	n := 0
	for range s {
		n++
	}
	return n
}

// CountFunc returns the number of values in s for which pred returns true.
func CountFunc[T any](s iter.Seq[T], pred func(T) bool) int {
	n := 0
	for v := range s {
		if pred(v) {
			n++
		}
	}
	return n
}

// Reduce folds s into an accumulator, starting from init.
func Reduce[T, A any](s iter.Seq[T], init A, f func(A, T) A) A {
	acc := init
	for v := range s {
		acc = f(acc, v)
	}
	return acc
}
