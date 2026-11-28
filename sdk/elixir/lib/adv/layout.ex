defmodule Adv.Layout do
  @moduledoc """
  Layout trees for `Adv.layout/2`. A child is a view handle, a view id (string or atom) or
  another node; `weights` are the children's relative sizes.

      Adv.layout(ctx, Adv.Layout.row([map, Adv.Layout.column([:regs, :code])], [2, 1]))
  """

  @typedoc "A layout node (a map), a view handle or a view id."
  @type child :: map() | Adv.View.t() | String.t() | atom()

  @doc "Children side by side (an `h` split)."
  @spec row([child()], [number()]) :: map()
  def row(children, weights \\ []), do: :adv_layout.row(children, weights)

  @doc "Children stacked top to bottom (a `v` split)."
  @spec column([child()], [number()]) :: map()
  def column(children, weights \\ []), do: :adv_layout.column(children, weights)

  @doc "A leaf showing one view (a handle or an id)."
  @spec view(Adv.View.t() | String.t() | atom()) :: map()
  defdelegate view(view), to: :adv_layout
end
