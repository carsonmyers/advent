defmodule Adv.Code do
  @moduledoc """
  Code views: a program listing with a program counter and annotations, for puzzles with a
  little VM (create one with `Adv.code/4`).

      c = Adv.code(ctx, :prog, lines(input), title: "Program", pc: 0)
      Adv.Code.pc(c, 3)
      Adv.Code.annotate(c, 3, "a=7")

  Lines are numbered from 0. Don't `alias Adv.Code` in a module that also uses Elixir's `Code`.
  """
  use Adv.View

  alias Adv.View

  @doc "Move the program counter to `line`."
  @spec pc(View.t(), non_neg_integer()) :: :ok
  defdelegate pc(view, line), to: :adv_code

  @doc "Replace the text of `line`."
  @spec edit_line(View.t(), non_neg_integer(), String.t()) :: :ok
  defdelegate edit_line(view, line, text), to: :adv_code

  @doc "Insert a line before `line`."
  @spec insert_line(View.t(), non_neg_integer(), String.t()) :: :ok
  defdelegate insert_line(view, line, text), to: :adv_code

  @doc "Delete `line`."
  @spec delete_line(View.t(), non_neg_integer()) :: :ok
  defdelegate delete_line(view, line), to: :adv_code

  @doc "Annotate `line` with `text` (an empty string removes the annotation)."
  @spec annotate(View.t(), non_neg_integer(), term()) :: :ok
  defdelegate annotate(view, line, text), to: :adv_code

  @doc "Highlight `lines` with `style`."
  @spec highlight(View.t(), Enumerable.t(), View.style()) :: :ok
  def highlight(view, lines, style), do: :adv_code.highlight(view, Enum.to_list(lines), style)

  @doc "Replace the listing and the program counter (`nil`: none)."
  @spec snapshot(View.t(), [String.t()], non_neg_integer() | nil) :: :ok
  def snapshot(view, lines, pc \\ nil), do: :adv_code.snapshot(view, lines, pc)
end
