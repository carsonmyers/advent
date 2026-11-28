/// Kit conformance runner for F# (sdk/spec/GUIDE.md): runs every case in $ADV_SPEC_DIR/*.json
/// (default sdk/spec/kit) through the F# facade (sdk/fsharp/src/Kit.fs), not the C# host's API,
/// so the kit is tested as F# solutions see it. Prints PASS/FAIL per case plus a summary; exits 1
/// on any failure, including an unknown adapter. `-q` prints only failures.
///
/// From the repo root: dotnet run --project sdk/fsharp/conformance/Conformance.fsproj -- [-q]
/// The case files are parsed with System.Text.Json; results are encoded with the host's
/// `Json.Encode` (F# lists, tuples, options unwrapped by the adapters, `Map` as an object) and
/// compared as JSON.
module Adv.Conformance

open System
open System.Globalization
open System.IO
open System.Text.Json
open System.Text.Json.Nodes
open Adv

exception UnknownAdapter of string

// ------------------------------------------------------------------ case arguments

let private num<'T> (n: JsonNode) : 'T = n.GetValue<'T>()
let private I (a: JsonObject) (k: string) : int = num<int> a[k]
let private L (a: JsonObject) (k: string) : int64 = num<int64> a[k]
let private S (a: JsonObject) (k: string) : string = num<string> a[k]
let private C (a: JsonObject) (k: string) : char = (S a k)[0]
let private items (n: JsonNode) : JsonNode list = n.AsArray() |> Seq.toList
let private P (n: JsonNode) : Point = Point(num<int> n[0], num<int> n[1])
let private Iv (n: JsonNode) : Interval = Interval.create (num<int64> n[0]) (num<int64> n[1])
let private longs (n: JsonNode) : int64 list = items n |> List.map num<int64>
let private pairs (n: JsonNode) : (int64 * int64) list = items n |> List.map (fun p -> num<int64> p[0], num<int64> p[1])
let private edges (n: JsonNode) : (string * string) list = items n |> List.map (fun e -> num<string> e[0], num<string> e[1])

/// Directed adjacency in edge order.
let private adjacency (n: JsonNode) : string -> string list =
    let adj =
        edges n
        |> List.groupBy fst
        |> List.map (fun (k, es) -> k, List.map snd es)
        |> Map.ofList
    fun node -> Map.tryFind node adj |> Option.defaultValue []

/// A JSON scalar (number, string, bool, null) as a .NET value, for heterogeneous item lists.
let private scalar (n: JsonNode) : obj =
    match n with
    | null -> null
    | :? JsonValue as v ->
        match v.TryGetValue<int64>() with
        | true, l -> box l
        | _ ->
            match v.TryGetValue<float>() with
            | true, f -> box f
            | _ ->
                match v.TryGetValue<bool>() with
                | true, b -> box b
                | _ -> box (v.GetValue<string>())
    | _ -> invalidArg "n" "not a scalar"

let private opt (o: 'a option) : obj =
    match o with
    | Some v -> box v
    | None -> null

/// The grid-search setup shared by bfs_grid, bfs_reachable and astar_grid.
let private gridSearch (inp: string) (a: JsonObject) =
    let g = grid inp
    let start = g |> Grid.find (C a "start")
    let goal = if a.ContainsKey "goal" then g |> Grid.tryFind (C a "goal") else None
    let wall = C a "wall"
    let nbrs p = g |> Grid.neighbors4 p |> List.filter (fun q -> g[q] <> wall)
    start, goal, nbrs

// ------------------------------------------------------------------ adapters

let private run (fn: string) (inp: string) (a: JsonObject) : obj =
    let G () = grid inp
    match fn with
    | "lines" -> box (lines inp)
    | "blocks" -> box (blocks inp)
    | "words" -> box (words inp)
    | "chars" -> box (chars inp)
    | "ints" -> box (ints inp)
    | "uints" -> box (uints inp)
    | "floats" -> box (floats inp)
    | "int_rows" -> box (intRows inp)
    | "parse" -> opt (parse (S a "pattern") inp)
    | "parse_lines" -> box (parseLines (S a "pattern") inp |> Array.map opt)
    | "grid_dims" -> let g = G () in box [ Grid.width g; Grid.height g ]
    | "grid_to_string" -> box (G () |> Grid.toString)
    | "grid_get" -> opt (G () |> Grid.tryGet (Point(I a "x", I a "y")))
    | "grid_get_wrap" -> box (G () |> Grid.getWrap (Point(I a "x", I a "y")))
    | "grid_find" -> opt (G () |> Grid.tryFind (C a "v"))
    | "grid_find_all" -> box (G () |> Grid.findAll (C a "v"))
    | "grid_count" -> box (G () |> Grid.count (C a "v"))
    | "grid_neighbors4" -> box (G () |> Grid.neighbors4 (Point(I a "x", I a "y")))
    | "grid_neighbors8" -> box (G () |> Grid.neighbors8 (Point(I a "x", I a "y")))
    | "grid_transpose" -> box (G () |> Grid.transpose |> Grid.toString)
    | "grid_rotate_cw" -> box (G () |> Grid.rotateCw |> Grid.toString)
    | "grid_rotate_ccw" -> box (G () |> Grid.rotateCcw |> Grid.toString)
    | "grid_rows" -> box (G () |> Grid.rows)
    | "grid_cols" -> box (G () |> Grid.cols)
    | "grid_set" ->
        let g = G ()
        g |> Grid.set (Point(I a "x", I a "y")) (C a "v")
        box (Grid.toString g)
    | "digit_grid" -> box (digitGrid inp |> Grid.rows)
    | "manhattan" -> box (manhattan (P a["a"]) (P a["b"]))
    | "dir_delta" -> box (Dir.ofChar (C a "c") |> Dir.delta)
    | "dir_turn" ->
        let turn =
            match S a "turn" with
            | "left" -> Dir.turnLeft
            | "right" -> Dir.turnRight
            | "reverse" -> Dir.reverse
            | t -> invalidArg "turn" $"bad turn '{t}'"
        box (Dir.ofChar (C a "c") |> turn |> Dir.toChar)
    | "dir_arrow" -> box (Dir.ofChar (C a "c") |> Dir.arrow)
    | "point_neighbors4" -> box (P a["p"] |> Point.neighbors4)
    | "point_sort" -> box (items a["points"] |> List.map P |> List.sort)
    | "counter_most_common" -> box (words inp |> Counter.ofSeq |> Counter.mostCommon)
    | "interval_merge" -> box (pairs a["intervals"] |> List.map Interval.ofTuple |> Interval.merge)
    | "interval_total" ->
        box (pairs a["intervals"] |> List.map Interval.ofTuple |> Interval.merge |> List.sumBy Interval.len)
    | "interval_intersect" -> opt (Interval.intersect (Iv a["a"]) (Iv a["b"]))
    | "interval_len" -> box (Iv a["a"] |> Interval.len)
    | "intervalset_ops" ->
        let s = IntervalSet.empty ()
        for op in items a["ops"] do
            let lo, hi = num<int64> op[1], num<int64> op[2]
            match num<string> op[0] with
            | "add" -> s |> IntervalSet.add lo hi
            | "remove" -> s |> IntervalSet.remove lo hi
            | o -> invalidArg "ops" $"bad op '{o}'"
        box (Map [ "intervals", box (IntervalSet.intervals s); "total", box (IntervalSet.total s) ])
    | "union_find" ->
        let uf = UnionFind.create (I a "n")
        let merges = items a["unions"] |> List.map (fun u -> uf |> UnionFind.union (num<int> u[0]) (num<int> u[1]))
        box (Map [ "groups", box (UnionFind.groups uf); "sizes", box (UnionFind.groupSizes uf); "merges", box merges ])
    | "bfs_grid" ->
        let start, goal, nbrs = gridSearch inp a
        let r = start |> bfsTo (Option.get goal) nbrs
        match r.GoalDist, r.Path with
        | Some d, Some path -> box (Map [ "dist", box d; "path_len", box path.Length ])
        | _ -> null
    | "bfs_reachable" ->
        let start, _, nbrs = gridSearch inp a
        box (bfs nbrs start).Dist.Count
    | "dfs_order" -> box (S a "start" |> dfs (adjacency a["edges"]))
    | "dijkstra_digits" ->
        let g = digitGrid inp
        let goal = Point(Grid.width g - 1, Grid.height g - 1)
        let r = Point.zero |> dijkstraTo goal (fun p -> g |> Grid.neighbors4 p |> List.map (fun q -> q, g[q]))
        opt r.GoalDist
    | "astar_grid" ->
        let start, goal, nbrs = gridSearch inp a
        let goal = Option.get goal
        start
        |> astar (manhattan goal) goal (fun p -> nbrs p |> List.map (fun q -> q, 1))
        |> Option.map fst
        |> opt
    | "flood_fill_size" -> box (G () |> floodFill (Point(I a "x", I a "y")) |> List.length)
    | "regions_sizes" -> box (G () |> regions |> List.map List.length |> List.sortDescending)
    | "topo_sort" -> opt (items a["nodes"] |> List.map num<string> |> topoSort (edges a["edges"]))
    | "find_cycle_lcg" ->
        let mul, add, md = L a "mul", L a "add", L a "mod"
        let step x = (x * mul + add) % md
        let mu, lam = L a "start" |> findCycle step
        box (Map [ "mu", mu; "lambda", lam; "nth", L a "start" |> nthState step (L a "n") ])
    | "gcd" -> box (gcd (L a "a") (L a "b"))
    | "lcm" -> box (lcm (longs a["values"]))
    | "crt" -> crt (longs a["residues"]) (longs a["moduli"]) |> Option.map (fun (x, m) -> [ x; m ]) |> opt
    | "shoelace" -> box (shoelace (pairs a["points"]))
    | "lattice_points" ->
        let r = latticePoints (pairs a["points"])
        box (Map [ "interior", r.Interior; "boundary", r.Boundary ])
    | "combinations" -> box (items a["items"] |> List.map scalar |> combinations (I a "k") |> List.ofSeq)
    | "permutations" -> box (items a["items"] |> List.map scalar |> permutations |> List.ofSeq)
    | "binary_search_square" ->
        let t = L a "threshold"
        box (binarySearch (fun x -> x * x >= t) (L a "lo") (L a "hi"))
    | "count_paths_dag" ->
        let adj = adjacency a["edges"]
        let target = S a "to"
        let count = memoizeRec (fun self n -> if n = target then 1L else adj n |> List.sumBy self)
        box (count (S a "from"))
    | _ -> raise (UnknownAdapter fn)

// ------------------------------------------------------------------ comparison

let private str (n: JsonNode) = if isNull n then "null" else n.ToJsonString()

/// Deep equality: numbers numerically (floats within 1e-9 absolute or relative), key order ignored.
let rec private same (a: JsonNode) (b: JsonNode) : bool =
    match a, b with
    | null, null -> true
    | null, _
    | _, null -> false
    | (:? JsonArray as xa), (:? JsonArray as xb) ->
        xa.Count = xb.Count && Seq.forall2 same xa xb
    | (:? JsonObject as oa), (:? JsonObject as ob) ->
        oa.Count = ob.Count
        && oa
           |> Seq.forall (fun kv ->
               let mutable w: JsonNode = null
               ob.TryGetPropertyValue(kv.Key, &w) && same kv.Value w)
    | (:? JsonValue as va), (:? JsonValue as vb) ->
        let ka, kb = va.GetValueKind(), vb.GetValueKind()
        if ka = JsonValueKind.Number && kb = JsonValueKind.Number then
            match va.TryGetValue<int64>(), vb.TryGetValue<int64>() with
            | (true, la), (true, lb) -> la = lb
            | _ ->
                let da, db = va.GetValue<float>(), vb.GetValue<float>()
                let diff = abs (da - db)
                diff <= 1e-9 || diff <= 1e-9 * max (abs da) (abs db)
        else
            ka = kb && va.ToJsonString() = vb.ToJsonString()
    | _ -> false

// ------------------------------------------------------------------ main

[<EntryPoint>]
let main argv =
    CultureInfo.DefaultThreadCurrentCulture <- CultureInfo.InvariantCulture
    CultureInfo.CurrentCulture <- CultureInfo.InvariantCulture
    Console.OutputEncoding <- Text.UTF8Encoding(false)
    let verbose = not (Array.contains "-q" argv)
    let trace = not (String.IsNullOrEmpty(Environment.GetEnvironmentVariable "ADV_CONFORMANCE_TRACE"))
    let dir =
        match Environment.GetEnvironmentVariable "ADV_SPEC_DIR" with
        | null
        | "" -> Path.GetFullPath(Path.Combine(__SOURCE_DIRECTORY__, "..", "..", "spec", "kit"))
        | d -> d
    let files =
        if Directory.Exists dir then
            Directory.GetFiles(dir, "*.json") |> Array.sortWith (fun x y -> String.CompareOrdinal(x, y))
        else
            [||]
    if files.Length = 0 then
        eprintfn "no spec files in %s" dir
        1
    else
        let mutable passed = 0
        let mutable failed = 0
        for path in files do
            let suite = JsonNode.Parse(File.ReadAllText path)
            let name =
                match suite["suite"] with
                | null -> Path.GetFileName path
                | s -> s.GetValue<string>()
            for c in suite["cases"].AsArray() do
                let label = $"""{name}/{c["name"].GetValue<string>()}"""
                let expect = c["expect"]
                let outcome =
                    try
                        let args =
                            match c["args"] with
                            | :? JsonObject as o -> o
                            | _ -> JsonObject()
                        let input =
                            match c["input"] with
                            | null -> ""
                            | i -> i.GetValue<string>()
                        let result = run (c["fn"].GetValue<string>()) input args
                        Ok(JsonNode.Parse(Json.Encode result))
                    with
                    | UnknownAdapter fn -> Error $"unknown adapter '{fn}'"
                    | e ->
                        if trace then eprintfn "%O" e
                        Error $"expected {str expect} got exception {e.GetType().Name}: {e.Message}"
                match outcome with
                | Ok got when same expect got ->
                    passed <- passed + 1
                    if verbose then printfn "PASS %s" label
                | Ok got ->
                    failed <- failed + 1
                    printfn "FAIL %s: expected %s got %s" label (str expect) (str got)
                | Error msg ->
                    failed <- failed + 1
                    printfn "FAIL %s: %s" label msg
        printfn "fsharp kit conformance: %d passed, %d failed" passed failed
        if failed = 0 then 0 else 1
