defmodule Adv.Internal do
  @moduledoc false
  # Conversions shared by `Adv` and the view modules: Elixir terms -> what the Erlang host
  # (`:adv`, `:adv_<kind>`) expects, with Elixir notation where the host would use Erlang's.

  @doc "Text: strings as they are, atoms and numbers in their usual form, other terms inspected."
  def text(s) when is_binary(s), do: s
  def text(a) when is_atom(a), do: Atom.to_string(a)
  def text(n) when is_integer(n), do: Integer.to_string(n)
  def text(f) when is_float(f), do: Float.to_string(f)
  def text(t), do: inspect(t)

  @doc "`nil` -> `:undefined` (the host's \"no value\"), anything else as it is."
  def undef(nil), do: :undefined
  def undef(x), do: x

  @doc """
  A JSON value the host's encoder writes the Elixir way: `nil` is null, map keys are strings,
  structs, tuples, pids and improper lists are their `inspect/1` text.
  """
  def json(nil), do: :null
  def json(x) when is_binary(x) or is_number(x) or is_boolean(x) or is_atom(x), do: x
  def json(%_{} = s), do: inspect(s)
  def json(m) when is_map(m), do: Map.new(m, fn {k, v} -> {text(k), json(v)} end)

  def json(l) when is_list(l) do
    if List.improper?(l), do: inspect(l), else: Enum.map(l, &json/1)
  end

  def json(t), do: inspect(t)

  @doc "Map-view entries: a map, or a list of `{key, value}` (keyword lists included)."
  def entries(nil), do: []
  def entries(m) when is_map(m), do: Map.new(m, fn {k, v} -> {text(k), json(v)} end)
  def entries(l) when is_list(l), do: Enum.map(l, fn {k, v} -> {text(k), json(v)} end)

  @doc """
  Constructor options: `nil` (none), a title (string or atom), or a keyword list / map with
  `:title`, `:props` and the given kind-specific keys. Returns `{host_opts, builders}`: the map
  for the host constructor (`title`, `props` and the keys in `host_keys`) and the remaining
  options, to apply with the kind module's builder of the same name.
  """
  def view_opts(nil, _host_keys, _builder_keys), do: {%{}, []}
  def view_opts(title, _, _) when is_binary(title) or is_atom(title), do: {%{title: title}, []}

  def view_opts(opts, host_keys, builder_keys) when is_map(opts),
    do: view_opts(Map.to_list(opts), host_keys, builder_keys)

  def view_opts(opts, host_keys, builder_keys) when is_list(opts) do
    opts = Keyword.validate!(opts, [:title, :props] ++ host_keys ++ builder_keys)
    {host, builders} = Keyword.split(opts, [:title, :props | host_keys])

    host =
      Map.new(host, fn
        {:props, p} -> {:props, Map.new(p || [], fn {k, v} -> {text(k), json(v)} end)}
        kv -> kv
      end)

    {host, builders}
  end

  @doc "Apply builder options (`palette: ...`) with `module.name(view, value)`."
  def build(view, module, builders) do
    Enum.reduce(builders, view, fn {name, value}, v -> apply(module, name, [v, value]) end)
  end
end
