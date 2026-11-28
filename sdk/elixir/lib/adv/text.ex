defmodule Adv.Text do
  @moduledoc """
  Text views: a block of free text, e.g. a rendered picture or a running transcript (create one
  with `Adv.text/4`).

      t = Adv.text(ctx, :out, "", title: "Output")
      Adv.Text.append(t, "line 1\\n")
  """
  use Adv.View, highlights: false

  alias Adv.View

  @doc "Replace the text."
  @spec set(View.t(), String.t()) :: :ok
  defdelegate set(view, text), to: :adv_text

  @doc "Append to the text."
  @spec append(View.t(), String.t()) :: :ok
  defdelegate append(view, text), to: :adv_text

  @doc "Replace the text (same as `set/2`, as a snapshot)."
  @spec snapshot(View.t(), String.t()) :: :ok
  defdelegate snapshot(view, text), to: :adv_text
end
