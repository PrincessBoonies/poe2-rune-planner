//! Finds the picks that put the best set of different runes on the last Remnant. Exact, not a guess.
//!
//! Runes are bits, and every rune has a value. Every Remnant that goes off earlier passes the runes in its crowned slots;
//! the last one keeps its own runes and gets everything that was passed. A rune counts once.
//! Remnants that can add one rune each are a matching problem (rune to Remnant); Remnants that can add two at once are
//! tried out, and a branch stops as soon as it cannot beat the best result.

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Choice {
    /// runes that stand on the Remnant
    pub own: u64,
    /// runes that it passes on
    pub pass: u64,
    /// only decides between picks that are equally good for the last Remnant
    pub worth: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Best {
    /// value of the different runes on the last Remnant
    pub total: u32,
    pub last: usize,
    /// index of the choice for every Remnant
    pub pick: Vec<usize>,
}

/// Throw away masks that are part of another one.
fn biggest(mut l: Vec<u64>) -> Vec<u64> {
    l.sort_unstable_by_key(|m| (std::cmp::Reverse(m.count_ones()), *m));
    l.dedup();
    let mut o: Vec<u64> = Vec::new();
    for m in l {
        if !o.iter().any(|z| z | m == *z) {
            o.push(m);
        }
    }
    o
}

/// What the runes count, and the runes from the best to the worst.
struct Value {
    of: [u32; 64],
    order: [u8; 64],
}

impl Value {
    fn new(v: &[u32]) -> Value {
        let mut order: [u8; 64] = std::array::from_fn(|i| i as u8);
        let of = std::array::from_fn(|i| v.get(i).copied().unwrap_or(0));
        order.sort_by_key(|&b| std::cmp::Reverse(of[b as usize]));
        Value { of, order }
    }

    fn sum(&self, mut m: u64) -> u32 {
        let mut s = 0;
        while m != 0 {
            s += self.of[m.trailing_zeros() as usize];
            m &= m - 1;
        }
        s
    }
}

/// More sets than this never happen (a set is a Remnant, or a second rune that it can pass).
const SETS: usize = 128;

/// The most that these Remnants can add if each adds at most one rune.
/// Best rune first: whatever can be added together stays possible when a place has to be changed for another rune.
fn matching(sets: &[u64], v: &Value) -> u32 {
    fn go(b: u8, sets: &[u64], tried: &mut u128, has: &mut [u8; SETS]) -> bool {
        for (i, s) in sets.iter().enumerate() {
            if s >> b & 1 == 1 && *tried >> i & 1 == 0 {
                *tried |= 1 << i;
                if has[i] == 255 || go(has[i], sets, tried, has) {
                    has[i] = b;
                    return true;
                }
            }
        }
        false
    }
    let sets = &sets[..sets.len().min(SETS)];
    let all = sets.iter().fold(0, |a, b| a | b);
    let mut has = [255; SETS];
    let mut sum = 0;
    for &b in v.order.iter().filter(|&&b| all >> b & 1 == 1) {
        if go(b, sets, &mut 0, &mut has) {
            sum += v.of[b as usize];
        }
    }
    sum
}

fn rec(base: u64, one: &[u64], two: &[Vec<u64>], v: &Value, best: &mut u32) {
    let free = |m: &u64| m & !base;
    let mut sets: Vec<u64> = one.iter().map(free).collect();
    let low = v.sum(base) + matching(&sets, v);
    if two.is_empty() {
        *best = (*best).max(low);
        return;
    }
    // two limits that can never be passed: every Remnant adds its best pair, or any runes of its pairs without repeats
    let top: Vec<u32> = two.iter().map(|l| l.iter().map(|m| v.sum(free(m))).max().unwrap_or(0)).collect();
    if low + top.iter().sum::<u32>() <= *best {
        return;
    }
    for l in two {
        let u = l.iter().fold(0, |a, b| a | b) & !base;
        let most = l.iter().map(|m| free(m).count_ones()).max().unwrap_or(0);
        sets.extend(std::iter::repeat_n(u, most as usize));
    }
    if v.sum(base) + matching(&sets, v) <= *best {
        return;
    }
    // start with the Remnant that can add the most
    let i = (0..two.len()).max_by_key(|&i| (top[i], std::cmp::Reverse(two[i].len()))).unwrap();
    let mut rest = two.to_vec();
    let mut next = biggest(rest.swap_remove(i).iter().map(free).collect());
    next.sort_by_key(|&m| std::cmp::Reverse(v.sum(m)));
    for m in next {
        rec(base | m, one, &rest, v, best);
    }
}

/// Best value if the last Remnant has one of `tops` and the others pass one mask of their list each.
/// Results that are not above `floor` come back as `floor`.
fn value(tops: &[u64], givers: &[Vec<u64>], v: &Value, floor: u32) -> u32 {
    let mut best = floor;
    for &top in tops {
        let mut base = top;
        for g in givers.iter().filter(|g| g.len() == 1) {
            base |= g[0];
        }
        let (mut one, mut two) = (Vec::new(), Vec::new());
        for g in givers.iter().filter(|g| g.len() > 1) {
            let l = biggest(g.iter().map(|m| m & !base).collect());
            if l[0] == 0 {
                continue;
            }
            if l[0].count_ones() == 1 {
                one.push(l.iter().fold(0, |a, b| a | b));
            } else {
                two.push(l);
            }
        }
        rec(base, &one, &two, v, &mut best);
    }
    best
}

fn masks(c: &[Choice], own: bool) -> Vec<u64> {
    biggest(c.iter().map(|c| if own { c.own } else { c.pass }).collect())
}

/// Best result for every possible last Remnant (0 = cannot be the last one).
fn totals(rem: &[Vec<Choice>], v: &Value) -> Vec<u32> {
    let pass: Vec<Vec<u64>> = rem.iter().map(|c| masks(c, false)).collect();
    (0..rem.len())
        .map(|f| {
            let g: Vec<Vec<u64>> = (0..rem.len()).filter(|&i| i != f && !pass[i].is_empty()).map(|i| pass[i].clone()).collect();
            if rem[f].is_empty() { 0 } else { value(&masks(&rem[f], true), &g, v, 0) }
        })
        .collect()
}

/// Chooses between picks that are equally good for the last Remnant: together the most valuable rewards.
struct Rewards<'a> {
    v: &'a Value,
    last: usize,
    total: u32,
    /// for every Remnant that takes part: its index and its choices (index, mask, worth), the best reward first
    todo: Vec<(usize, Vec<(usize, u64, f64)>)>,
    /// the most that all rewards from here on can be worth
    rest: Vec<f64>,
    /// masks that are still possible for every Remnant
    lists: Vec<Vec<u64>>,
    pick: Vec<usize>,
    best: Option<(f64, Vec<usize>)>,
    /// how many more combinations may be tried; the first complete one is found in any case
    tries: u32,
}

impl Rewards<'_> {
    fn still_possible(&self) -> bool {
        let l = &self.lists;
        let g: Vec<Vec<u64>> = (0..l.len()).filter(|&i| i != self.last && !l[i].is_empty()).map(|i| l[i].clone()).collect();
        value(&l[self.last], &g, self.v, self.total.saturating_sub(1)) == self.total
    }

    fn go(&mut self, depth: usize, worth: f64) {
        if depth == self.todo.len() {
            self.best = Some((worth, self.pick.clone()));
            return;
        }
        let i = self.todo[depth].0;
        for n in 0..self.todo[depth].1.len() {
            let (k, mask, w) = self.todo[depth].1[n];
            if let Some((best, _)) = &self.best {
                // the next choices are worth even less
                if self.tries == 0 || worth + w + self.rest[depth + 1] <= best + 1e-3 {
                    return;
                }
            }
            self.tries = self.tries.saturating_sub(1);
            let old = std::mem::replace(&mut self.lists[i], vec![mask]);
            if self.still_possible() {
                self.pick[i] = k;
                self.go(depth + 1, worth + w);
            }
            self.lists[i] = old;
        }
    }
}

/// The picks for a given last Remnant and its best value, and what the rewards are worth together.
fn picks(rem: &[Vec<Choice>], last: usize, total: u32, v: &Value, tries: u32) -> (f64, Best) {
    let choices = |i: usize| {
        let mut l: Vec<(usize, u64, f64)> = rem[i].iter().enumerate().map(|(k, c)| (k, if i == last { c.own } else { c.pass }, c.worth as f64)).collect();
        l.sort_by(|a, b| b.2.total_cmp(&a.2).then(a.0.cmp(&b.0)));
        // for the last Remnant the same runes are the same, whatever the reward is
        let mut seen = Vec::new();
        l.retain(|c| !seen.contains(&c.1) && { seen.push(c.1); true });
        l
    };
    let mut todo: Vec<(usize, Vec<(usize, u64, f64)>)> = (0..rem.len()).filter(|&i| !rem[i].is_empty()).map(|i| (i, choices(i))).collect();
    // start where the reward makes the biggest difference
    let spread = |l: &[(usize, u64, f64)]| l[0].2 - l[l.len() - 1].2;
    todo.sort_by(|a, b| spread(&b.1).total_cmp(&spread(&a.1)).then(a.0.cmp(&b.0)));
    let mut rest = vec![0.0; todo.len() + 1];
    for d in (0..todo.len()).rev() {
        rest[d] = rest[d + 1] + todo[d].1[0].2;
    }
    let lists = (0..rem.len()).map(|i| masks(&rem[i], i == last)).collect();
    let mut r = Rewards { v, last, total, todo, rest, lists, pick: vec![0; rem.len()], best: None, tries };
    r.go(0, 0.0);
    let (worth, pick) = r.best.unwrap_or_default();
    (worth, Best { total, last, pick })
}

/// Enough to find the best rewards for a normal map, and never long.
const TRIES: u32 = 300;

/// The best plan. `may_last[i]` = Remnant i may be the last one; `keep` stays the last one if it is as good as any other.
/// `values[r]` = what rune r counts.
pub fn solve(rem: &[Vec<Choice>], may_last: &[bool], keep: Option<usize>, values: &[u32]) -> Option<Best> {
    solve_with(rem, may_last, keep, values, TRIES)
}

pub fn solve_with(rem: &[Vec<Choice>], may_last: &[bool], keep: Option<usize>, values: &[u32], tries: u32) -> Option<Best> {
    let v = &Value::new(values);
    let t = totals(rem, v);
    let ok = |i: &usize| may_last[*i] && !rem[*i].is_empty();
    let top = (0..rem.len()).filter(ok).map(|i| t[i]).max()?;
    if let Some(k) = keep.filter(|k| *k < rem.len() && ok(k) && t[*k] == top) {
        return Some(picks(rem, k, top, v, tries).1);
    }
    let all = (0..rem.len()).filter(ok).filter(|&i| t[i] == top).map(|i| picks(rem, i, top, v, tries));
    all.max_by(|a, b| a.0.total_cmp(&b.0).then(b.1.last.cmp(&a.1.last))).map(|b| b.1)
}

/// The runes that a set of picks really gives; used to check the solver.
pub fn result(rem: &[Vec<Choice>], b: &Best) -> u64 {
    (0..rem.len()).filter(|&i| !rem[i].is_empty()).fold(0, |m, i| m | if i == b.last { rem[i][b.pick[i]].own } else { rem[i][b.pick[i]].pass })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rewards(rem: &[Vec<Choice>], pick: &[usize]) -> f64 {
        (0..rem.len()).filter(|&i| !rem[i].is_empty()).map(|i| rem[i][pick[i]].worth as f64).sum()
    }

    /// slow but simple: try every combination; the best value, and the best rewards with that value
    fn brute(rem: &[Vec<Choice>], v: &Value) -> (u32, f64) {
        fn go(i: usize, last: usize, m: u64, worth: f64, rem: &[Vec<Choice>], v: &Value, best: &mut (u32, f64)) {
            if i == rem.len() {
                let r = (v.sum(m), worth);
                if r > *best {
                    *best = r;
                }
            } else if rem[i].is_empty() {
                go(i + 1, last, m, worth, rem, v, best);
            } else {
                for c in &rem[i] {
                    go(i + 1, last, m | if i == last { c.own } else { c.pass }, worth + c.worth as f64, rem, v, best);
                }
            }
        }
        let mut best = (0, 0.0);
        for l in (0..rem.len()).filter(|&l| !rem[l].is_empty()) {
            go(0, l, 0, 0.0, rem, v, &mut best);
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
            let v = Value::new(&values);
            let rem: Vec<Vec<Choice>> = (0..1 + r(6))
                .map(|_| {
                    (0..r(6))
                        .map(|_| {
                            let own = (0..2 + r(4)).fold(0, |m, _| m | 1u64 << r(runes));
                            let pass = (0..r(4)).fold(0, |m, _| m | 1u64 << r(runes)) & own;
                            Choice { own, pass, worth: r(100) as f32 }
                        })
                        .collect()
                })
                .collect();
            let b = solve_with(&rem, &vec![true; rem.len()], None, &values, u32::MAX);
            let (want, worth) = brute(&rem, &v);
            assert_eq!(b.as_ref().map_or(0, |b| b.total), want, "round {round}: {rem:?}");
            if let Some(b) = b {
                assert_eq!(v.sum(result(&rem, &b)), want, "round {round}: picks do not give the promised value");
                assert_eq!(rewards(&rem, &b.pick), worth, "round {round}: better rewards are possible");
                // with few tries the runes are still the best ones
                let few = solve_with(&rem, &vec![true; rem.len()], None, &values, 0).unwrap();
                assert_eq!(v.sum(result(&rem, &few)), want, "round {round}");
            }
        }
    }

    #[test]
    fn better_reward_wins_a_tie() {
        let c = |own, pass, worth| Choice { own, pass, worth };
        // the first Remnant adds rune 3 with either reward: take the one worth more
        let rem = vec![vec![c(0b1001, 0b1000, 1.0), c(0b1010, 0b1000, 50.0), c(0b0011, 0b0001, 99.0)], vec![c(0b0111, 0, 0.0)]];
        let b = solve(&rem, &[true, true], None, &[1; 4]).unwrap();
        assert_eq!((b.total, b.last, b.pick[0]), (4, 1, 1));
    }

    #[test]
    fn a_better_rune_beats_two_weak_ones() {
        let c = |own, pass| Choice { own, pass, worth: 0.0 };
        // runes 1 + 2, or rune 3
        let rem = vec![vec![c(0b0110, 0b0110), c(0b1000, 0b1000)], vec![c(0b0001, 0)]];
        let pick = |values: &[u32]| solve(&rem, &[false, true], None, values).unwrap().pick[0];
        assert_eq!((pick(&[1, 1, 1, 1]), pick(&[1, 1, 1, 5])), (0, 1));
    }
}
