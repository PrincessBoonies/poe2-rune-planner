//! Finds the picks that put the most different runes on the last Remnant. Exact, not a guess.
//!
//! Runes are bits. Every Remnant that goes off earlier passes the runes in its crowned slots; the last one keeps its own
//! runes and gets everything that was passed. A rune counts once.
//! Remnants that can add one rune each are a matching problem (Remnant to rune); Remnants that can add two at once are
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
    /// different runes on the last Remnant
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

/// How many different runes can these Remnants add if each adds at most one?
fn matching(sets: &[u64]) -> u32 {
    fn go(i: usize, sets: &[u64], seen: &mut u64, own: &mut [u8; 64]) -> bool {
        loop {
            let m = sets[i] & !*seen;
            if m == 0 {
                return false;
            }
            let b = m.trailing_zeros() as usize;
            *seen |= 1 << b;
            if own[b] == 255 || go(own[b] as usize, sets, seen, own) {
                own[b] = i as u8;
                return true;
            }
        }
    }
    let mut own = [255u8; 64];
    (0..sets.len()).filter(|&i| go(i, sets, &mut 0, &mut own)).count() as u32
}

fn rec(base: u64, one: &[u64], two: &[Vec<u64>], best: &mut u32) {
    let free = |m: &u64| m & !base;
    let mut sets: Vec<u64> = one.iter().map(free).collect();
    if two.is_empty() {
        *best = (*best).max(base.count_ones() + matching(&sets));
        return;
    }
    for l in two {
        let u = l.iter().fold(0, |a, b| a | b) & !base;
        let most = l.iter().map(|m| free(m).count_ones()).max().unwrap();
        sets.extend(std::iter::repeat_n(u, most as usize));
    }
    if base.count_ones() + matching(&sets) <= *best {
        return;
    }
    let i = (0..two.len()).min_by_key(|&i| two[i].len()).unwrap();
    let mut rest = two.to_vec();
    for m in biggest(rest.swap_remove(i).iter().map(free).collect()) {
        rec(base | m, one, &rest, best);
    }
}

/// Most runes if the last Remnant has one of `tops` and the others pass one mask of their list each.
/// Results that are not above `floor` come back as `floor`.
fn value(tops: &[u64], givers: &[Vec<u64>], floor: u32) -> u32 {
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
        rec(base, &one, &two, &mut best);
    }
    best
}

fn masks(c: &[Choice], own: bool) -> Vec<u64> {
    biggest(c.iter().map(|c| if own { c.own } else { c.pass }).collect())
}

/// Best result for every possible last Remnant (0 = cannot be the last one).
pub fn totals(rem: &[Vec<Choice>]) -> Vec<u32> {
    let pass: Vec<Vec<u64>> = rem.iter().map(|c| masks(c, false)).collect();
    (0..rem.len())
        .map(|f| {
            let g: Vec<Vec<u64>> = (0..rem.len()).filter(|&i| i != f && !pass[i].is_empty()).map(|i| pass[i].clone()).collect();
            if rem[f].is_empty() { 0 } else { value(&masks(&rem[f], true), &g, 0) }
        })
        .collect()
}

/// The picks for a given last Remnant. Among equally good picks the most valuable rewards are chosen.
pub fn picks(rem: &[Vec<Choice>], last: usize) -> Best {
    let mut lists: Vec<Vec<u64>> = (0..rem.len()).map(|i| masks(&rem[i], i == last)).collect();
    let all = |l: &[Vec<u64>], floor: u32| {
        let g: Vec<Vec<u64>> = (0..l.len()).filter(|&i| i != last && !l[i].is_empty()).map(|i| l[i].clone()).collect();
        value(&l[last], &g, floor)
    };
    let total = all(&lists, 0);
    let mut pick = vec![0; rem.len()];
    // start where the reward makes the biggest difference
    let spread = |c: &[Choice]| c.iter().map(|c| c.worth).fold(0f32, f32::max) - c.iter().map(|c| c.worth).fold(f32::MAX, f32::min);
    let mut order: Vec<usize> = (0..rem.len()).filter(|&i| !rem[i].is_empty()).collect();
    order.sort_by(|&a, &b| spread(&rem[b]).total_cmp(&spread(&rem[a])).then(a.cmp(&b)));
    for i in order {
        let mut c: Vec<usize> = (0..rem[i].len()).collect();
        c.sort_by(|&a, &b| rem[i][b].worth.total_cmp(&rem[i][a].worth).then(a.cmp(&b)));
        let mut tried: Vec<u64> = Vec::new();
        for k in c {
            let m = if i == last { rem[i][k].own } else { rem[i][k].pass };
            if tried.contains(&m) {
                continue;
            }
            tried.push(m);
            let keep = std::mem::replace(&mut lists[i], vec![m]);
            if all(&lists, total - 1) == total {
                pick[i] = k;
                break;
            }
            lists[i] = keep;
        }
    }
    Best { total, last, pick }
}

/// The best plan. `may_last[i]` = Remnant i may be the last one; `keep` stays the last one if it is as good as any other.
pub fn solve(rem: &[Vec<Choice>], may_last: &[bool], keep: Option<usize>) -> Option<Best> {
    let t = totals(rem);
    let ok = |i: &usize| may_last[*i] && !rem[*i].is_empty();
    let top = (0..rem.len()).filter(ok).map(|i| t[i]).max()?;
    if let Some(k) = keep.filter(|k| *k < rem.len() && ok(k) && t[*k] == top) {
        return Some(picks(rem, k));
    }
    let worth = |b: &Best| b.pick.iter().enumerate().filter(|(i, _)| !rem[*i].is_empty()).map(|(i, &k)| rem[i][k].worth as f64).sum::<f64>();
    (0..rem.len()).filter(ok).filter(|&i| t[i] == top).map(|i| picks(rem, i)).max_by(|a, b| worth(a).total_cmp(&worth(b)).then(b.last.cmp(&a.last)))
}

/// What a set of picks really gives; used to check the solver.
pub fn count(rem: &[Vec<Choice>], b: &Best) -> u32 {
    (0..rem.len()).filter(|&i| !rem[i].is_empty()).fold(0u64, |m, i| m | if i == b.last { rem[i][b.pick[i]].own } else { rem[i][b.pick[i]].pass }).count_ones()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// slow but simple: try every combination
    fn brute(rem: &[Vec<Choice>]) -> u32 {
        fn go(i: usize, last: usize, m: u64, rem: &[Vec<Choice>]) -> u32 {
            if i == rem.len() {
                return m.count_ones();
            }
            rem[i].iter().map(|c| go(i + 1, last, m | if i == last { c.own } else { c.pass }, rem)).max().unwrap_or_else(|| go(i + 1, last, m, rem))
        }
        (0..rem.len()).filter(|&l| !rem[l].is_empty()).map(|l| go(0, l, 0, rem)).max().unwrap_or(0)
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
        for round in 0..3000 {
            let runes = 6 + r(8);
            let rem: Vec<Vec<Choice>> = (0..1 + r(6))
                .map(|_| {
                    (0..r(6))
                        .map(|_| {
                            let own = (0..2 + r(4)).fold(0, |m, _| m | 1u64 << r(runes));
                            let pass = (0..r(3)).fold(0, |m, _| m | 1u64 << r(runes)) & own;
                            Choice { own, pass, worth: r(100) as f32 }
                        })
                        .collect()
                })
                .collect();
            let b = solve(&rem, &vec![true; rem.len()], None);
            let want = brute(&rem);
            assert_eq!(b.as_ref().map_or(0, |b| b.total), want, "round {round}: {rem:?}");
            if let Some(b) = b {
                assert_eq!(count(&rem, &b), want, "round {round}: picks do not give the promised total");
            }
        }
    }

    #[test]
    fn better_reward_wins_a_tie() {
        let c = |own, pass, worth| Choice { own, pass, worth };
        // the first Remnant adds rune 3 with either reward: take the one worth more
        let rem = vec![vec![c(0b1001, 0b1000, 1.0), c(0b1010, 0b1000, 50.0), c(0b0011, 0b0001, 99.0)], vec![c(0b0111, 0, 0.0)]];
        let b = solve(&rem, &[true, true], None).unwrap();
        assert_eq!((b.total, b.last, b.pick[0]), (4, 1, 1));
    }
}
