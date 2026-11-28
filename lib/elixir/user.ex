defmodule User do
  @moduledoc """
  Your personal shared utility library for Elixir solutions.

  Helpers you write while solving go here (or in more `.ex` files under `lib/elixir`, as many
  modules as you like) and are callable from every Elixir solution, e.g. `User.lcm([4, 6])`.
  Every solution's `[build]` step (`sdk/elixir/build.exs`) compiles all of `lib/elixir/**/*.ex`
  into `.adv/elixir/user/ebin`, which the `-pa` flags of the solution's `[run]` command put on
  the code path. Nothing needs to be required; `import User` makes the calls unqualified. Use
  only the standard library, so solutions keep running anywhere. Unlike the SDK, this library is
  yours to change freely.
  """

  @doc """
  The least common multiple of a list of positive integers (`Integer.gcd/2` is built in, `lcm`
  is not). An example helper: replace or extend it freely.

      iex> User.lcm([4, 6, 10])
      60
  """
  @spec lcm([pos_integer()]) :: pos_integer()
  def lcm(numbers),
    do: Enum.reduce(numbers, 1, fn n, acc -> div(acc * n, Integer.gcd(acc, n)) end)
end
