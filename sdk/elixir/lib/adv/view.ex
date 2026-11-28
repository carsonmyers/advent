defmodule Adv.View do
  @moduledoc """
  What every view shares. Views are created with the constructors of `Adv` (`Adv.grid/4`,
  `Adv.array/4`, ...) and changed with the functions of their kind's module (`Adv.Grid`,
  `Adv.Array`, ...), which also re-export `title/2`, `prop/3` and the `clear_highlight`
  functions of this module.

  A view is a handle (an opaque term of the Erlang host). Below verbosity 2, or in `plain`
  format, every constructor returns the inert handle `:adv_null_view` and every view function
  accepts it and does nothing, so solutions call view functions unconditionally. Use
  `Adv.viz?/1` only to skip expensive preparation.

  **Builders** (`title/2`, `prop/3`, `Adv.Grid.palette/2`, ...) return the handle, so they pipe;
  they are free right after the constructor (before any other output). **Ops** return `:ok` and
  are coalesced into `patch` lines.

  View functions work only in the process running the part (the host keeps the view state in
  that process); calls from other processes are ignored.

  Conventions: text arguments (ids, titles, labels, styles, keys) are strings, atoms or
  numbers; styles are `:current`, `:frontier`, `:visited`, `:path`, `:good`, `:bad`, `:dim` or
  `"#rrggbb"`; `nil` means "no value"; points are `{x, y}` or `[x, y]`.
  """

  alias Adv.Internal

  @typedoc "A view handle (opaque); `:adv_null_view` when views are off."
  @type t :: {:adv_view, atom() | String.t(), String.t()} | :adv_null_view

  @typedoc "A highlight style: `:current`, `:frontier`, `:visited`, `:path`, `:good`, `:bad`, `:dim` or `\"#rrggbb\"`."
  @type style :: atom() | String.t()

  @typedoc "A point `{x, y}` or `[x, y]`."
  @type point :: {integer(), integer()} | [integer()]

  @doc "Set the view's title (a builder: returns the view)."
  @spec title(t(), String.t() | atom()) :: t()
  def title(view, title), do: :adv_view.title(view, title)

  @doc """
  Set one prop of the view's `view` message (`palette`, `sorted`, `directed`, ...; a builder).
  The value is sent as JSON (`nil` is null, maps get string keys).
  """
  @spec prop(t(), String.t() | atom(), term()) :: t()
  def prop(view, key, value), do: :adv_view.prop(view, key, Internal.json(value))

  @doc "Clear the highlights of one style, or all of them when `style` is `nil`."
  @spec clear_highlight(t(), style() | nil) :: :ok
  def clear_highlight(view, style \\ nil), do: :adv_view.clear_highlight(view, style)

  @doc "Clear every highlight."
  @spec clear_highlights(t()) :: :ok
  def clear_highlights(view), do: :adv_view.clear_highlights(view)

  @doc "The view's id (a string), or `nil` for the null view."
  @spec id(t()) :: String.t() | nil
  def id(view), do: none(:adv_view.id(view))

  @doc "The view's kind (an atom such as `:grid`, a string for custom kinds), or `nil`."
  @spec kind(t()) :: atom() | String.t() | nil
  def kind(view), do: none(:adv_view.kind(view))

  @doc "True for a live view, false for the null view (views off)."
  @spec enabled?(t()) :: boolean()
  def enabled?(view), do: :adv_view.enabled(view)

  defp none(:undefined), do: nil
  defp none(x), do: x

  @doc false
  # The re-exports every kind module shares (`use Adv.View, highlights: true`).
  defmacro __using__(opts) do
    highlights = Keyword.get(opts, :highlights, true)

    quote do
      @doc "Set the view's title (a builder). See `Adv.View.title/2`."
      @spec title(Adv.View.t(), String.t() | atom()) :: Adv.View.t()
      defdelegate title(view, title), to: Adv.View

      @doc "Set one prop of the view (a builder). See `Adv.View.prop/3`."
      @spec prop(Adv.View.t(), String.t() | atom(), term()) :: Adv.View.t()
      defdelegate prop(view, key, value), to: Adv.View

      if unquote(highlights) do
        @doc "Clear the highlights of one style, or all of them when `style` is `nil`."
        @spec clear_highlight(Adv.View.t(), Adv.View.style() | nil) :: :ok
        defdelegate clear_highlight(view, style \\ nil), to: Adv.View

        @doc "Clear every highlight."
        @spec clear_highlights(Adv.View.t()) :: :ok
        defdelegate clear_highlights(view), to: Adv.View
      end
    end
  end
end
