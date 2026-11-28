//! Deterministic mazes for the demo puzzle, and their answers (so the sample's expected answers
//! are right).

use std::collections::{HashSet, VecDeque};

/// A small linear congruential generator: the same seed, the same maze, on every machine.
struct Lcg(u64);

impl Lcg {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        self.0 >> 33
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

/// A `w`×`h` maze (both odd): a recursive-backtracker maze with `loops` extra openings (so there
/// are several routes), `lanterns` `L`s on open cells, `S` top-left and `E` bottom-right.
pub fn generate(w: usize, h: usize, seed: u64, loops: usize, lanterns: usize) -> String {
    let mut rng = Lcg(seed);
    let mut g = vec![vec!['#'; w]; h];
    let mut stack = vec![(1usize, 1usize)];
    g[1][1] = '.';
    while let Some(&(x, y)) = stack.last() {
        let mut dirs: Vec<(isize, isize)> = vec![(2, 0), (-2, 0), (0, 2), (0, -2)];
        for i in (1..dirs.len()).rev() {
            dirs.swap(i, rng.below(i + 1));
        }
        let next = dirs.into_iter().find_map(|(dx, dy)| {
            let (nx, ny) = (x as isize + dx, y as isize + dy);
            (nx > 0 && ny > 0 && (nx as usize) < w - 1 && (ny as usize) < h - 1 && g[ny as usize][nx as usize] == '#')
                .then_some((nx as usize, ny as usize, dx, dy))
        });
        match next {
            Some((nx, ny, dx, dy)) => {
                g[(y as isize + dy / 2) as usize][(x as isize + dx / 2) as usize] = '.';
                g[ny][nx] = '.';
                stack.push((nx, ny));
            }
            None => {
                stack.pop();
            }
        }
    }
    let mut opened = 0;
    while opened < loops {
        let (x, y) = (1 + rng.below(w - 2), 1 + rng.below(h - 2));
        let horizontal = g[y][x - 1] == '.' && g[y][x + 1] == '.';
        let vertical = g[y - 1][x] == '.' && g[y + 1][x] == '.';
        if g[y][x] == '#' && (horizontal ^ vertical) {
            g[y][x] = '.';
            opened += 1;
        }
    }
    let mut placed = 0;
    while placed < lanterns {
        let (x, y) = (1 + rng.below(w - 2), 1 + rng.below(h - 2));
        if g[y][x] == '.' && (x, y) != (1, 1) && (x, y) != (w - 2, h - 2) {
            g[y][x] = 'L';
            placed += 1;
        }
    }
    g[1][1] = 'S';
    g[h - 2][w - 2] = 'E';
    g.iter().map(|r| r.iter().collect::<String>() + "\n").collect()
}

/// (part 1, part 2): the fewest steps from S to E, and the lanterns reachable from S.
pub fn answers(maze: &str) -> (usize, usize) {
    let g: Vec<Vec<char>> = maze.lines().map(|l| l.chars().collect()).collect();
    let find = |c: char| {
        g.iter().enumerate().find_map(|(y, r)| r.iter().position(|&x| x == c).map(|x| (x, y))).expect("marker")
    };
    let (start, goal) = (find('S'), find('E'));
    let mut seen = HashSet::from([start]);
    let mut queue = VecDeque::from([(start, 0usize)]);
    let (mut steps, mut lit) = (0, 0);
    while let Some(((x, y), d)) = queue.pop_front() {
        if (x, y) == goal {
            steps = d;
        }
        if g[y][x] == 'L' {
            lit += 1;
        }
        for (nx, ny) in [(x + 1, y), (x - 1, y), (x, y + 1), (x, y - 1)] {
            if g[ny][nx] != '#' && seen.insert((nx, ny)) {
                queue.push_back(((nx, ny), d + 1));
            }
        }
    }
    (steps, lit)
}
