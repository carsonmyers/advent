//! Kit conformance runner (see `sdk/spec/GUIDE.md`).
//!
//! Reads every `*.json` in `$ADV_SPEC_DIR` (default `<repo>/sdk/spec/kit`), runs each case through
//! its adapter, prints `PASS`/`FAIL` per case and a summary, and exits non-zero on any failure or
//! unknown adapter. `harness = false`: run with `cargo test -p adv-sdk --test conformance`.

use adv_sdk::kit::*;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::PathBuf;

type R = Result<Value, String>;

fn arg<'a>(args: &'a Value, k: &str) -> Result<&'a Value, String> {
    args.get(k).ok_or_else(|| format!("missing arg {k:?}"))
}
fn arg_i(args: &Value, k: &str) -> Result<i64, String> {
    arg(args, k)?.as_i64().ok_or_else(|| format!("arg {k:?} is not an int"))
}
fn arg_s<'a>(args: &'a Value, k: &str) -> Result<&'a str, String> {
    arg(args, k)?.as_str().ok_or_else(|| format!("arg {k:?} is not a string"))
}
fn arg_c(args: &Value, k: &str) -> Result<char, String> {
    arg_s(args, k)?.chars().next().ok_or_else(|| format!("arg {k:?} is empty"))
}
fn arg_ints(args: &Value, k: &str) -> Result<Vec<i64>, String> {
    arg(args, k)?
        .as_array()
        .ok_or("not an array")?
        .iter()
        .map(|v| v.as_i64().ok_or_else(|| "not an int".to_string()))
        .collect()
}
fn to_point(v: &Value) -> Result<Point, String> {
    let a = v.as_array().ok_or("point is not an array")?;
    Ok(Point::new(a[0].as_i64().ok_or("x")?, a[1].as_i64().ok_or("y")?))
}
fn arg_points(args: &Value, k: &str) -> Result<Vec<Point>, String> {
    arg(args, k)?.as_array().ok_or("not an array")?.iter().map(to_point).collect()
}
fn arg_pairs<'a>(args: &'a Value, k: &str) -> Result<Vec<(&'a str, &'a str)>, String> {
    arg(args, k)?
        .as_array()
        .ok_or("not an array")?
        .iter()
        .map(|e| Ok((e[0].as_str().ok_or("edge")?, e[1].as_str().ok_or("edge")?)))
        .collect()
}
fn interval(v: &Value) -> Result<Interval, String> {
    Ok(Interval::new(v[0].as_i64().ok_or("lo")?, v[1].as_i64().ok_or("hi")?))
}
fn intervals(args: &Value, k: &str) -> Result<Vec<Interval>, String> {
    arg(args, k)?.as_array().ok_or("not an array")?.iter().map(interval).collect()
}
fn iv(i: &Interval) -> Value {
    json!([i.lo, i.hi])
}
fn pt(p: Point) -> Value {
    json!([p.x, p.y])
}
fn pts(ps: impl IntoIterator<Item = Point>) -> Value {
    Value::Array(ps.into_iter().map(pt).collect())
}
fn opt_parsed(p: Option<Parsed>) -> Value {
    p.map_or(Value::Null, |p| p.to_json())
}
fn cell_rows(rows: Vec<Vec<char>>) -> Value {
    json!(rows.into_iter().map(|r| r.into_iter().map(String::from).collect::<Vec<_>>()).collect::<Vec<_>>())
}
fn adjacency<'a>(edges: &[(&'a str, &'a str)]) -> HashMap<&'a str, Vec<&'a str>> {
    let mut adj: HashMap<&str, Vec<&str>> = HashMap::new();
    for &(a, b) in edges {
        adj.entry(a).or_default().push(b);
    }
    adj
}

/// Grid search set-up shared by bfs/astar adapters: start, goal and the open-cell neighbors.
fn grid_search(input: &str, args: &Value) -> Result<(Grid<char>, Point, Option<Point>, char), String> {
    let g = grid(input);
    let start = g.find(&arg_c(args, "start")?).ok_or("no start")?;
    let goal = match args.get("goal") {
        Some(_) => g.find(&arg_c(args, "goal")?),
        None => None,
    };
    Ok((g, start, goal, arg_c(args, "wall")?))
}

fn adapter(f: &str, input: &str, args: &Value) -> R {
    let g = || grid(input);
    Ok(match f {
        "lines" => json!(lines(input)),
        "blocks" => json!(blocks(input)),
        "words" => json!(words(input)),
        "chars" => json!(chars(input).into_iter().map(String::from).collect::<Vec<_>>()),
        "ints" => json!(ints(input)),
        "uints" => json!(uints(input)),
        "floats" => json!(floats(input)),
        "int_rows" => json!(int_rows(input)),
        "parse" => opt_parsed(parse(arg_s(args, "pattern")?, input)),
        "parse_lines" => {
            Value::Array(parse_lines(arg_s(args, "pattern")?, input).into_iter().map(opt_parsed).collect())
        }

        "grid_dims" => {
            let g = g();
            json!([g.width(), g.height()])
        }
        "grid_to_string" => json!(g().to_string()),
        "grid_get" => json!(g().get((arg_i(args, "x")?, arg_i(args, "y")?)).map(|c| c.to_string())),
        "grid_get_wrap" => json!(g().get_wrap((arg_i(args, "x")?, arg_i(args, "y")?)).to_string()),
        "grid_find" => g().find(&arg_c(args, "v")?).map_or(Value::Null, pt),
        "grid_find_all" => pts(g().find_all(&arg_c(args, "v")?)),
        "grid_count" => json!(g().count(&arg_c(args, "v")?)),
        "grid_neighbors4" => pts(g().neighbors4((arg_i(args, "x")?, arg_i(args, "y")?))),
        "grid_neighbors8" => pts(g().neighbors8((arg_i(args, "x")?, arg_i(args, "y")?))),
        "grid_transpose" => json!(g().transpose().to_string()),
        "grid_rotate_cw" => json!(g().rotate_cw().to_string()),
        "grid_rotate_ccw" => json!(g().rotate_ccw().to_string()),
        "grid_rows" => cell_rows(g().rows().map(|r| r.to_vec()).collect()),
        "grid_cols" => cell_rows(g().cols()),
        "grid_set" => {
            let mut g = g();
            g.set((arg_i(args, "x")?, arg_i(args, "y")?), arg_c(args, "v")?);
            json!(g.to_string())
        }
        "digit_grid" => json!(digit_grid(input).rows().map(|r| r.to_vec()).collect::<Vec<_>>()),

        "manhattan" => json!(manhattan(to_point(arg(args, "a")?)?, to_point(arg(args, "b")?)?)),
        "dir_delta" => {
            let d = Dir::from_char(arg_c(args, "c")?).ok_or("bad dir")?.delta();
            json!([d.x, d.y])
        }
        "dir_turn" => {
            let d = Dir::from_char(arg_c(args, "c")?).ok_or("bad dir")?;
            let d = match arg_s(args, "turn")? {
                "left" => d.turn_left(),
                "right" => d.turn_right(),
                "reverse" => d.reverse(),
                t => return Err(format!("bad turn {t:?}")),
            };
            json!(d.to_char().to_string())
        }
        "dir_arrow" => json!(Dir::from_char(arg_c(args, "c")?).ok_or("bad dir")?.arrow().to_string()),
        "point_neighbors4" => pts(to_point(arg(args, "p")?)?.neighbors4()),
        "point_sort" => {
            let mut v = arg_points(args, "points")?;
            v.sort();
            pts(v)
        }

        "counter_most_common" => {
            let c: Counter<&str> = words(input).into_iter().collect();
            json!(c.most_common().into_iter().map(|(k, n)| json!([k, n])).collect::<Vec<_>>())
        }
        "interval_merge" => json!(Interval::merge(&intervals(args, "intervals")?).iter().map(iv).collect::<Vec<_>>()),
        "interval_total" => {
            json!(Interval::merge(&intervals(args, "intervals")?).iter().map(Interval::len).sum::<i64>())
        }
        "interval_intersect" => {
            interval(arg(args, "a")?)?.intersect(&interval(arg(args, "b")?)?).as_ref().map_or(Value::Null, iv)
        }
        "interval_len" => json!(interval(arg(args, "a")?)?.len()),
        "intervalset_ops" => {
            let mut s = IntervalSet::new();
            for op in arg(args, "ops")?.as_array().ok_or("ops")? {
                let i = Interval::new(op[1].as_i64().ok_or("lo")?, op[2].as_i64().ok_or("hi")?);
                match op[0].as_str() {
                    Some("add") => s.add(i),
                    Some("remove") => s.remove(i),
                    o => return Err(format!("bad op {o:?}")),
                }
            }
            json!({"intervals": s.intervals().iter().map(iv).collect::<Vec<_>>(), "total": s.total()})
        }
        "union_find" => {
            let mut uf = UnionFind::new(arg_i(args, "n")? as usize);
            let mut merges = vec![];
            for u in arg(args, "unions")?.as_array().ok_or("unions")? {
                merges.push(uf.union(u[0].as_u64().ok_or("a")? as usize, u[1].as_u64().ok_or("b")? as usize));
            }
            json!({"groups": uf.groups(), "sizes": uf.group_sizes(), "merges": merges})
        }

        "bfs_grid" => {
            let (g, start, goal, wall) = grid_search(input, args)?;
            let goal = goal.ok_or("no goal")?;
            let r = bfs(start, |&p| g.neighbors4(p).filter(|&q| g[q] != wall), |&p| p == goal);
            match (r.goal_dist(), r.path) {
                (Some(d), Some(p)) => json!({"dist": d, "path_len": p.len()}),
                _ => Value::Null,
            }
        }
        "bfs_reachable" => {
            let (g, start, _, wall) = grid_search(input, args)?;
            json!(bfs_all(start, |&p| g.neighbors4(p).filter(|&q| g[q] != wall)).dist.len())
        }
        "dfs_order" => {
            let edges = arg_pairs(args, "edges")?;
            let adj = adjacency(&edges);
            json!(dfs(arg_s(args, "start")?, |n| adj.get(n).cloned().unwrap_or_default()))
        }
        "dijkstra_digits" => {
            let g = digit_grid(input);
            let end = Point::new(g.width() as i64 - 1, g.height() as i64 - 1);
            let r =
                dijkstra(Point::new(0, 0), |&p| g.neighbors4(p).map(|q| (q, g[q])).collect::<Vec<_>>(), |&p| p == end);
            json!(r.goal_dist())
        }
        "astar_grid" => {
            let (g, start, goal, wall) = grid_search(input, args)?;
            let goal = goal.ok_or("no goal")?;
            let r = astar(
                start,
                |&p| g.neighbors4(p).filter(|&q| g[q] != wall).map(|q| (q, 1i64)),
                |&p| p.manhattan(goal),
                |&p| p == goal,
            );
            json!(r.map(|r| r.cost))
        }
        "flood_fill_size" => json!(flood_fill(&g(), (arg_i(args, "x")?, arg_i(args, "y")?)).len()),
        "regions_sizes" => {
            let mut v: Vec<usize> = regions(&g()).iter().map(Vec::len).collect();
            v.sort_unstable_by(|a, b| b.cmp(a));
            json!(v)
        }
        "topo_sort" => {
            let nodes: Vec<&str> =
                arg(args, "nodes")?.as_array().ok_or("nodes")?.iter().filter_map(Value::as_str).collect();
            let edges = arg_pairs(args, "edges")?;
            json!(topo_sort(&nodes, &edges))
        }
        "find_cycle_lcg" => {
            let (start, mul, add, m, n) = (
                arg_i(args, "start")?,
                arg_i(args, "mul")?,
                arg_i(args, "add")?,
                arg_i(args, "mod")?,
                arg_i(args, "n")?,
            );
            let step = |x: &i64| (x * mul + add) % m;
            let (mu, lambda) = find_cycle(start, step);
            json!({"mu": mu, "lambda": lambda, "nth": nth_state(start, step, n as u64)})
        }
        "gcd" => json!(gcd(arg_i(args, "a")?, arg_i(args, "b")?)),
        "lcm" => json!(lcm(&arg_ints(args, "values")?)),
        "crt" => json!(crt(&arg_ints(args, "residues")?, &arg_ints(args, "moduli")?).map(|(x, m)| [x, m])),
        "shoelace" => json!(shoelace(&arg_points(args, "points")?)),
        "lattice_points" => {
            let l = lattice_points(&arg_points(args, "points")?);
            json!({"interior": l.interior, "boundary": l.boundary})
        }
        "combinations" => {
            let items = arg(args, "items")?.as_array().ok_or("items")?.clone();
            json!(combinations(&items, arg_i(args, "k")? as usize).collect::<Vec<_>>())
        }
        "permutations" => {
            let items = arg(args, "items")?.as_array().ok_or("items")?.clone();
            json!(permutations(&items).collect::<Vec<_>>())
        }
        "binary_search_square" => {
            let t = arg_i(args, "threshold")?;
            json!(binary_search(arg_i(args, "lo")?, arg_i(args, "hi")?, |x| x * x >= t))
        }
        "count_paths_dag" => {
            let edges = arg_pairs(args, "edges")?;
            let adj = adjacency(&edges);
            let to = arg_s(args, "to")?;
            let mut count = memoize(|rec: &mut dyn FnMut(String) -> u64, n: String| {
                if n == to {
                    1
                } else {
                    adj.get(n.as_str()).map_or(0, |ms| ms.iter().map(|m| rec(m.to_string())).sum())
                }
            });
            json!(count.get(arg_s(args, "from")?.to_string()))
        }
        other => return Err(format!("unknown adapter {other:?}")),
    })
}

/// Deep equality: numbers numerically within 1e-9 (relative or absolute), object key order ignored.
fn same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            if let (Some(x), Some(y)) = (x.as_i64(), y.as_i64()) {
                return x == y;
            }
            let (x, y) = (x.as_f64().unwrap(), y.as_f64().unwrap());
            let d = (x - y).abs();
            d <= 1e-9 || d <= 1e-9 * x.abs().max(y.abs())
        }
        (Value::Array(x), Value::Array(y)) => x.len() == y.len() && x.iter().zip(y).all(|(a, b)| same(a, b)),
        (Value::Object(x), Value::Object(y)) => {
            x.len() == y.len() && x.iter().all(|(k, v)| y.get(k).is_some_and(|w| same(v, w)))
        }
        _ => a == b,
    }
}

fn spec_dir() -> PathBuf {
    std::env::var_os("ADV_SPEC_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../sdk/spec/kit"))
}

fn main() {
    let dir = spec_dir();
    let mut files: Vec<PathBuf> = std::fs::read_dir(&dir)
        .unwrap_or_else(|e| panic!("reading spec dir {}: {e}", dir.display()))
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .collect();
    files.sort();
    let (mut pass, mut fail) = (0, 0);
    for file in files {
        let text = std::fs::read_to_string(&file).unwrap();
        let spec: Value = serde_json::from_str(&text).unwrap_or_else(|e| panic!("{}: {e}", file.display()));
        let suite = spec["suite"].as_str().unwrap_or("?");
        for case in spec["cases"].as_array().map(Vec::as_slice).unwrap_or(&[]) {
            let name = case["name"].as_str().unwrap_or("?");
            let f = case["fn"].as_str().unwrap_or("");
            let input = case["input"].as_str().unwrap_or("");
            let args = case.get("args").cloned().unwrap_or(json!({}));
            let expect = case.get("expect").cloned().unwrap_or(Value::Null);
            let got = std::panic::catch_unwind(|| adapter(f, input, &args)).unwrap_or_else(|p| {
                Err(format!(
                    "panic: {}",
                    p.downcast_ref::<String>()
                        .cloned()
                        .or(p.downcast_ref::<&str>().map(|s| s.to_string()))
                        .unwrap_or_default()
                ))
            });
            match got {
                Ok(v) if same(&v, &expect) => {
                    pass += 1;
                    println!("PASS {suite}/{name}");
                }
                Ok(v) => {
                    fail += 1;
                    println!("FAIL {suite}/{name}: expected {expect} got {v}");
                }
                Err(e) => {
                    fail += 1;
                    println!("FAIL {suite}/{name}: expected {expect} got error: {e}");
                }
            }
        }
    }
    println!("\nrust kit conformance: {pass} passed, {fail} failed ({} cases)", pass + fail);
    if fail > 0 || pass == 0 {
        std::process::exit(1);
    }
}
