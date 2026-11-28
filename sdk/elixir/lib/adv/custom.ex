defmodule Adv.Custom do
  @moduledoc """
  Custom-kind views, rendered by a viewer plugin (with a JSON fallback otherwise). Create one
  with `Adv.custom/5`; data and ops are opaque JSON (maps, lists, numbers, strings; `nil` is
  null, map keys become strings).

      v = Adv.custom(ctx, "my-plot", :p, %{points: []}, title: "Plot")
      Adv.Custom.op(v, %{op: "push", v: 1})
  """
  use Adv.View, highlights: false

  alias Adv.{Internal, View}

  @doc "Send one op (a map such as `%{op: \"push\", v: 1}`)."
  @spec op(View.t(), map()) :: :ok
  def op(view, op), do: :adv_custom.op(view, Internal.json(op))

  @doc "Same as `op/2`."
  @spec patch(View.t(), map()) :: :ok
  def patch(view, op), do: op(view, op)

  @doc "Replace the view's data."
  @spec snapshot(View.t(), term()) :: :ok
  def snapshot(view, data), do: :adv_custom.snapshot(view, Internal.json(data))
end
