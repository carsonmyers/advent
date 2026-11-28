defmodule Adv.Dir do
  @moduledoc """
  Kit directions (`sdk/spec/KIT.md` §2): the atoms `:n`, `:e`, `:s`, `:w`, over the host's
  `:adv_dir`. Every function also accepts anything `from_char/1` does (`?^`, `"R"`, `"w"`...).

      iex> Adv.Dir.from_char("^") |> Adv.Dir.turn_right()
      :e
      iex> Adv.Dir.delta(:w)
      {-1, 0}
  """

  @type t :: :n | :e | :s | :w

  @doc "`[:n, :e, :s, :w]`."
  defdelegate all(), to: :adv_dir
  @doc "A direction from `^>v<`, `URDL` or `NESW` (letters case-insensitive), as a string or codepoint."
  defdelegate from_char(char), to: :adv_dir
  @doc ~S'`"N"`, `"E"`, `"S"` or `"W"`.'
  defdelegate to_char(dir), to: :adv_dir
  @doc ~S'`"^"`, `">"`, `"v"` or `"<"`.'
  defdelegate arrow(dir), to: :adv_dir
  @doc "The unit step `{dx, dy}`: N is `{0, -1}`."
  defdelegate delta(dir), to: :adv_dir
  @doc "Turned 90 degrees counter-clockwise."
  defdelegate turn_left(dir), to: :adv_dir
  @doc "Turned 90 degrees clockwise."
  defdelegate turn_right(dir), to: :adv_dir
  @doc "The opposite direction."
  defdelegate reverse(dir), to: :adv_dir
end
