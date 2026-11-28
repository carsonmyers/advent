defmodule Adv.Input do
  @moduledoc """
  Input helpers with the kit's semantics (`sdk/spec/KIT.md`, section 1). They take the raw input
  string a part receives. `import Adv.Input` in a solution to call them unqualified.

  The full kit is `Adv.Kit` (which has these three functions too, plus `blocks`, `grid`,
  `parse`, ...): import one of the two modules, not both, or the shared names are ambiguous.
  """

  @doc """
  The input's lines: split on `\\n`, strip one trailing `\\r` from each line, drop trailing empty
  lines. `"a\\nb\\n"` and `"a\\nb"` both give `["a", "b"]`; `""` gives `[]`.

      iex> Adv.Input.lines("a\\r\\nb\\n\\n")
      ["a", "b"]
  """
  @spec lines(String.t()) :: [String.t()]
  def lines(input), do: :adv.lines(input)

  @doc """
  Every integer in the text: each run of digits, with a leading `-` counted as a sign only if
  the character before it is not alphanumeric (or the `-` starts the text). So `"x=-3"` gives
  `[-3]`, `"5-8"` gives `[5, 8]` and `"a-1"` gives `[1]`.

      iex> Adv.Input.ints("p=-3,4 v=5-8")
      [-3, 4, 5, 8]
  """
  @spec ints(String.t()) :: [integer()]
  def ints(input) do
    ~r/(?:(?<![A-Za-z0-9])-)?\d+/
    |> Regex.scan(input)
    |> Enum.map(fn [m] -> String.to_integer(m) end)
  end

  @doc """
  `ints/1` of each of `lines/1`: one list of integers per line (`[]` for an empty line).

      iex> Adv.Input.int_rows("1 2\\n\\n-3")
      [[1, 2], [], [-3]]
  """
  @spec int_rows(String.t()) :: [[integer()]]
  def int_rows(input), do: input |> lines() |> Enum.map(&ints/1)
end
