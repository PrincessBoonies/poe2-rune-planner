//! Finds the best plan. Exact, not a guess.
//!
//! The Remnant with the longest recipe goes off last, with one of its longest recipes. Every other one passes the runes in
//! its crowned slots on to it, and a rune counts once. Runes are bits, and every rune has a value.
//!
//! What a recipe is worth by itself is known here (`alone`, see `Table::worth`): its own runes act one after the other, wave
//! by wave. A rune that was passed on acts in all waves, and everything on the last Remnant counts `FAR` times. So the best
//! rune to pass on comes first, then the best and longest recipe.
//!
//! Remnants that can add one rune each are a matching problem (rune to Remnant). Remnants that can add more at once are
//! tried out, and a branch stops as soon as it cannot beat the best result.

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Choice {
    /// runes that it passes on
    pub pass: u64,
    /// waves of monsters that it brings
    pub waves: u32,
    /// in how many of them every rune acts because it stands on this Remnant
    pub acts: [u8; 64],
    /// what it is worth by itself
    pub alone: u32,
    /// 0 to 1, only decides between plans that are equally good
    pub extra: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Best {
    /// how good the plan is, see `points`
    pub total: i64,
    pub last: usize,
    /// index of the choice for every Remnant
    pub pick: Vec<usize>,
}

/// A rune that is passed on acts on everything that goes off later, an own rune only on its own Remnant. So it counts like
/// an own rune that is two groups better: to pass on Time is as good as an own Opulent, a plain rune as good as an own Time.
const FAR: i64 = 25;
/// The smallest difference that matters. Everything `extra` together stays below it.
pub const POINT: i64 = 100_000;
/// So many steps are enough for every real map; after that the best plan found so far is taken.
const STEPS: u32 = 4000;

impl Choice {
    fn extra(&self) -> i64 {
        (self.extra.clamp(0.0, 1.0) * 1000.0) as i64
    }

    /// Before the last one.
    fn points(&self) -> i64 {
        self.alone as i64 * POINT + self.extra()
    }

    /// As the last one, without the runes that are passed on to it. What it is worth by itself counts once more, as for
    /// every other one: an own Opulent is better than one that has to be passed on first.
    fn points_last(&self) -> i64 {
        FAR * self.alone as i64 * POINT + self.points()
    }

    /// As the last one: what every rune adds if it is passed on. It acts in the waves that did not have it yet.
    fn bonus(&self, values: &[u32]) -> [i64; 64] {
        std::array::from_fn(|r| FAR * (self.waves as i64 - self.acts[r] as i64) * values.get(r).copied().unwrap_or(0) as i64 * POINT)
    }
}

/// How good a plan is. Remnants without choices do not take part.
pub fn points(rem: &[Vec<Choice>], last: usize, pick: &[usize], values: &[u32]) -> i64 {
    let others = || (0..rem.len()).filter(|&i| i != last && !rem[i].is_empty()).map(|i| &rem[i][pick[i]]);
    let c = &rem[last][pick[last]];
    let (bonus, passed) = (c.bonus(values), others().fold(0, |m, c| m | c.pass));
    c.points_last() + (0..64).filter(|r| passed >> r & 1 == 1).map(|r| bonus[r]).sum::<i64>() + others().map(|c| c.points()).sum::<i64>()
}

/// One way for a Remnant to pass runes on.
#[derive(Clone, Copy)]
struct Way {
    pass: u64,
    /// how much less it is worth by itself than the best recipe of this Remnant
    loss: i64,
    choice: usize,
}

/// What a Remnant (row) gains by adding a rune (column), and the choice for it. Less than 1 = not possible.
type Row = [(i64, usize); 64];

/// The largest gain if every row takes one column at most and every column is taken once at most: the Hungarian method.
/// Gives back the column of every row (64 = none).
fn matching(rows: &[Row], columns: &[u8]) -> (i64, Vec<usize>) {
    let m = columns.len();
    // column 0 is the start of a search, the last one is a way out that is always free and gains nothing
    let (mut u, mut v) = (vec![0i64; rows.len() + 1], vec![0i64; m + 2]);
    let (mut row_of, mut from) = (vec![0usize; m + 2], vec![0usize; m + 2]);
    let (mut least, mut used) = (vec![0i64; m + 2], vec![false; m + 2]);
    for i in 1..=rows.len() {
        row_of[0] = i;
        least.fill(i64::MAX / 4);
        used.fill(false);
        let mut at = 0;
        loop {
            used[at] = true;
            let (r, mut step, mut next) = (row_of[at], i64::MAX / 2, 0);
            for j in 1..m + 2 {
                if used[j] {
                    continue;
                }
                let cost = if j > m { 0 } else { -rows[r - 1][columns[j - 1] as usize].0.max(0) };
                let c = cost - u[r] - v[j];
                if c < least[j] {
                    (least[j], from[j]) = (c, at);
                }
                if least[j] < step {
                    (step, next) = (least[j], j);
                }
            }
            for j in 0..m + 2 {
                if used[j] {
                    u[row_of[j]] += step;
                    v[j] -= step;
                } else {
                    least[j] -= step;
                }
            }
            at = next;
            if row_of[at] == 0 {
                break;
            }
        }
        while at != 0 {
            row_of[at] = row_of[from[at]];
            at = from[at];
        }
        row_of[m + 1] = 0;
    }
    let mut column = vec![64; rows.len()];
    let mut sum = 0;
    for j in 1..=m {
        if row_of[j] > 0 {
            let g = rows[row_of[j] - 1][columns[j - 1] as usize].0;
            if g > 0 {
                column[row_of[j] - 1] = columns[j - 1] as usize;
                sum += g;
            }
        }
    }
    (sum, column)
}

struct Search<'a> {
    rem: &'a [Vec<Choice>],
    values: &'a [u32],
    /// for every Remnant: the value of its best recipe by itself, and its ways to pass runes on
    ways: Vec<(i64, Vec<Way>)>,
    /// for the Remnant that is tried out as the last one: what every rune adds
    bonus: [i64; 64],
    last: usize,
    last_pick: usize,
    /// a plan has to be better than this
    floor: i64,
    best: Option<Best>,
    steps: u32,
}

impl Search<'_> {
    fn gain(&self, mut m: u64) -> i64 {
        let mut s = 0;
        while m != 0 {
            s += self.bonus[m.trailing_zeros() as usize];
            m &= m - 1;
        }
        s
    }

    /// The most that the Remnants in `todo` can add to `have`, and the choices for it if this is exact.
    fn limit(&self, have: u64, todo: &[usize]) -> (i64, Option<Vec<(usize, usize)>>) {
        let mut rows: Vec<Row> = Vec::with_capacity(todo.len() + 4);
        let (mut all, mut exact) = (0u64, true);
        for &i in todo {
            let useful = |w: &&Way| w.pass & !have != 0 && self.gain(w.pass & !have) > w.loss;
            // Remnants that can add several runes at once count as several that share the loss: never too little
            let n = self.ways[i].1.iter().filter(useful).map(|w| (w.pass & !have).count_ones()).max().unwrap_or(0) as i64;
            exact &= n < 2;
            let mut row: Row = [(0, 0); 64];
            for w in self.ways[i].1.iter().filter(useful) {
                let mut m = w.pass & !have;
                while m != 0 {
                    let b = m.trailing_zeros() as usize;
                    let g = self.bonus[b] - w.loss / n;
                    if g > row[b].0 {
                        row[b] = (g, w.choice);
                        all |= 1 << b;
                    }
                    m &= m - 1;
                }
            }
            rows.extend(std::iter::repeat_n(row, n.max(1) as usize));
        }
        let columns: Vec<u8> = (0..64).filter(|b| all >> b & 1 == 1).collect();
        let (sum, column) = matching(&rows, &columns);
        // whoever adds nothing takes its best recipe
        let picks = exact.then(|| todo.iter().enumerate().map(|(n, &i)| (i, if column[n] < 64 { rows[n][column[n]].1 } else { self.ways[i].1[0].choice })).collect());
        (sum, picks)
    }

    /// `sum` = what the plan is worth if everything in `todo` takes its best recipe and adds nothing.
    fn go(&mut self, have: u64, todo: &[usize], sum: i64, done: &mut Vec<(usize, usize)>) {
        self.steps += 1;
        if self.steps > STEPS && self.best.is_some() {
            return;
        }
        let (more, picks) = self.limit(have, todo);
        if sum + more <= self.floor {
            return;
        }
        if let Some(l) = picks {
            self.floor = sum + more;
            let mut pick = vec![0; self.rem.len()];
            pick[self.last] = self.last_pick;
            for &(i, k) in done.iter().chain(&l) {
                pick[i] = k;
            }
            self.best = Some(Best { total: self.floor, last: self.last, pick });
            return;
        }
        // try out the Remnant that can add the most with several runes
        let adds = |s: &Self, w: &Way| s.gain(w.pass & !have) - w.loss;
        let most = |&i: &usize| self.ways[i].1.iter().filter(|w| (w.pass & !have).count_ones() > 1).map(|w| adds(self, w)).max().unwrap_or(0);
        let i = *todo.iter().max_by_key(|i| most(i)).unwrap();
        let rest: Vec<usize> = todo.iter().copied().filter(|&j| j != i).collect();
        let mut l = self.ways[i].1.clone();
        l.sort_by_key(|w| std::cmp::Reverse(adds(self, w)));
        for w in l {
            done.push((i, w.choice));
            self.go(have | w.pass, &rest, sum + adds(self, &w), done);
            done.pop();
        }
    }

    /// Try out Remnant `i` as the last one, with all its longest recipes.
    fn last(&mut self, i: usize) {
        let todo: Vec<usize> = (0..self.rem.len()).filter(|&j| j != i && !self.rem[j].is_empty()).collect();
        let others: i64 = todo.iter().map(|&j| self.ways[j].0).sum();
        let mut l: Vec<(i64, usize)> = Vec::new();
        let rem = self.rem;
        let long = rem[i].iter().map(|c| c.waves).max();
        for (k, c) in rem[i].iter().enumerate().filter(|(_, c)| Some(c.waves) == long) {
            let have = self.take(i, k);
            l.push((c.points_last() + others + self.limit(have, &todo).0, k));
        }
        // the most promising recipe first: most of the others need not be tried out then
        l.sort_by_key(|&(limit, k)| (std::cmp::Reverse(limit), k));
        for (limit, k) in l {
            if limit > self.floor {
                let have = self.take(i, k);
                self.go(have, &todo, rem[i][k].points_last() + others, &mut Vec::new());
            }
        }
    }

    /// Gives back the runes that it is no use to pass on.
    fn take(&mut self, i: usize, k: usize) -> u64 {
        (self.last, self.last_pick) = (i, k);
        self.bonus = self.rem[i][k].bonus(self.values);
        (0..64).filter(|&r| self.bonus[r] <= 0).fold(0, |m, r| m | 1 << r)
    }
}

/// The ways that are not worse in everything than another one; the best recipe by itself comes first.
fn ways(c: &[Choice]) -> (i64, Vec<Way>) {
    let mut l: Vec<(i64, usize)> = c.iter().enumerate().map(|(k, c)| (c.points(), k)).collect();
    l.sort_by_key(|&(v, k)| (std::cmp::Reverse(v), k));
    let top = l.first().map_or(0, |x| x.0);
    let mut o: Vec<Way> = Vec::new();
    for (v, k) in l {
        if !o.iter().any(|w| w.pass | c[k].pass == w.pass) {
            o.push(Way { pass: c[k].pass, loss: top - v, choice: k });
        }
    }
    (top, o)
}

/// The best plan. `may_last[i]` = Remnant i may be the last one: of these the longest is taken, and if several are equally
/// long, the one that gives the best plan. `keep` stays the last one if another one is only a little better.
/// `values[r]` = what rune r counts.
pub fn solve(rem: &[Vec<Choice>], may_last: &[bool], keep: Option<usize>, values: &[u32]) -> Option<Best> {
    let long = |i: usize| rem[i].iter().map(|c| c.waves).max().unwrap_or(0);
    let may = |i: &usize| may_last[*i] && !rem[*i].is_empty();
    let most = (0..rem.len()).filter(may).map(long).max()?;
    let may: Vec<usize> = (0..rem.len()).filter(may).filter(|&i| long(i) == most).collect();
    let ways = rem.iter().map(|c| ways(c)).collect();
    let mut s = Search { rem, values, ways, bonus: [0; 64], last: 0, last_pick: 0, floor: i64::MIN, best: None, steps: 0 };
    let keep = keep.filter(|k| may.contains(k));
    if let Some(k) = keep {
        s.last(k);
        // less than one more plain rune on the last Remnant is no reason to change
        s.floor += FAR * most as i64 * POINT;
    }
    for i in may.into_iter().filter(|&i| Some(i) != keep) {
        s.last(i);
    }
    s.best
}

#[cfg(test)]
mod tests {
    use super::*;

    /// slow but simple: try every combination
    fn brute(rem: &[Vec<Choice>], values: &[u32]) -> i64 {
        fn go(i: usize, last: usize, pick: &mut Vec<usize>, rem: &[Vec<Choice>], values: &[u32], best: &mut i64) {
            if i == rem.len() {
                *best = (*best).max(points(rem, last, pick, values));
                return;
            }
            let long = rem[i].iter().map(|c| c.waves).max();
            for k in (0..rem[i].len().max(1)).filter(|&k| i != last || Some(rem[i][k].waves) == long) {
                pick.push(k);
                go(i + 1, last, pick, rem, values, best);
                pick.pop();
            }
        }
        let long = |i: usize| rem[i].iter().map(|c| c.waves).max().unwrap_or(0);
        let most = (0..rem.len()).map(long).max().unwrap();
        let mut best = 0;
        for l in (0..rem.len()).filter(|&l| !rem[l].is_empty() && long(l) == most) {
            go(0, l, &mut Vec::new(), rem, values, &mut best);
        }
        best
    }

    #[test]
    fn same_as_trying_everything() {
        let mut s = 88172645463325252u64;
        let mut r = |n: u64| {
            s ^= s << 13;
            s ^= s >> 7;
            s ^= s << 17;
            (s >> 20) % n
        };
        for round in 0..6000 {
            let runes = 6 + r(8);
            // every rune the same, groups as in the settings, or any value
            let values: Vec<u32> = (0..runes).map(|_| match round % 3 { 0 => 1, 1 => 5u32.pow(r(5) as u32), _ => 1 + r(40) as u32 }).collect();
            let most = [30, 5000, 2000][round % 3];
            let rem: Vec<Vec<Choice>> = (0..1 + r(6))
                .map(|_| {
                    (0..r(6))
                        .map(|_| {
                            let waves = 1 + r(5);
                            let mut acts = [0; 64];
                            (0..2 + r(4)).for_each(|_| acts[r(runes) as usize] = 1 + r(waves) as u8);
                            let pass = (0..r(4)).fold(0, |m, _| m | 1u64 << r(runes));
                            Choice { pass, waves: waves as u32, acts, alone: r(most) as u32, extra: r(100) as f32 / 100.0 }
                        })
                        .collect()
                })
                .collect();
            let b = solve(&rem, &vec![true; rem.len()], None, &values);
            assert_eq!(b.as_ref().map_or(0, |b| b.total), brute(&rem, &values), "round {round}: {rem:?}");
            if let Some(b) = b {
                assert_eq!(points(&rem, b.last, &b.pick, &values), b.total, "round {round}: the picks do not give the promised value");
            }
        }
    }

    #[test]
    fn the_longest_goes_last() {
        let c = |waves, alone| vec![Choice { pass: 0, waves, acts: [0; 64], alone, extra: 0.0 }];
        let last = |rem: &[Vec<Choice>], may: &[bool], keep| solve(rem, may, keep, &[1]).unwrap().last;
        // the short one is worth more
        let rem = [c(2, 9000), c(3, 2000), c(3, 2003), c(3, 2030)];
        assert_eq!(last(&rem, &[true; 4], None), 3);
        // what the player wants comes first
        assert_eq!(last(&rem, &[true, false, false, false], None), 0);
        // one plain rune more is no reason to change, a better rune is
        assert_eq!(last(&rem[..3], &[true; 3], Some(1)), 1);
        assert_eq!(last(&rem, &[true; 4], Some(1)), 3);
        // longer is always a reason
        assert_eq!(last(&rem, &[true; 4], Some(0)), 3);
        // the last one takes its longest recipe, the others their best one
        let two = || vec![c(2, 9000)[0], c(3, 2000)[0]];
        assert_eq!(solve(&[two(), two()], &[true; 2], Some(0), &[1]).unwrap().pick, [1, 0]);
    }
}
