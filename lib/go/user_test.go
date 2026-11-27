package user

import "testing"

func TestSum(t *testing.T) {
	if Sum([]int{1, 2, 3}) != 6 || Sum([]float64{}) != 0 {
		t.Fatal("Sum")
	}
}
