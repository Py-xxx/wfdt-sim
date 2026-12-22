//! Enemy movement (enemy realism): positions on a 2D plane with the player
//! at the origin, each unit walking a straight course from `pos0` to
//! `dest`. With the enemy AI on, every `STEP` seconds each unit picks a new
//! course (`enemy.ai_movement`): melee units close in, gunners walk into
//! their range band, everyone keeps apart, slows slow them, cover holds
//! them, and pulls (`ability.pull`) drag them together.

use super::*;
use wf_engine::frame::Pull;

/// Seconds between course updates.
pub const STEP: f64 = 0.5;
/// Units push apart to keep this far from each other.
pub const SPACING: f64 = 1.5;
/// Run and walk speeds, m/s.
pub const MELEE_SPEED: f64 = 6.0;
pub const WALK_SPEED: f64 = 4.0;

/// The point `stop` metres from the player on the line from `p`.
pub fn toward_player(p: (f64, f64), stop: f64) -> (f64, f64) {
    let d = (p.0 * p.0 + p.1 * p.1).sqrt();
    if d <= stop || d <= 0.0 {
        return p;
    }
    let k = stop / d;
    (p.0 * k, p.1 * k)
}

/// Where a unit walking from `from` to `to` at `speed` is after `dt` s.
pub fn along(from: (f64, f64), to: (f64, f64), speed: f64, dt: f64) -> (f64, f64) {
    let (dx, dy) = (to.0 - from.0, to.1 - from.1);
    let len = (dx * dx + dy * dy).sqrt();
    let travel = speed * dt.max(0.0);
    if len <= 1e-12 || travel <= 0.0 {
        return from;
    }
    if travel >= len {
        return to;
    }
    let k = travel / len;
    (from.0 + dx * k, from.1 + dy * k)
}

/// The point `to` metres short of `anchor` coming from `p` (or `p` itself
/// when already that close).
fn gather(p: (f64, f64), anchor: (f64, f64), to: f64) -> (f64, f64) {
    let (dx, dy) = (p.0 - anchor.0, p.1 - anchor.1);
    let d = (dx * dx + dy * dy).sqrt();
    if d <= to || d <= 1e-12 {
        return p;
    }
    let k = to / d;
    (anchor.0 + dx * k, anchor.1 + dy * k)
}

/// A pull that is on: (cast, anchor point, pull, unit anchoring it).
type ActivePull<'a> = (usize, (f64, f64), &'a Pull, Option<usize>);

impl<'a> Run<'a> {
    fn set_course(&mut self, u: usize, from: (f64, f64), to: (f64, f64), speed: f64) {
        let t = self.t;
        let un = &mut self.units[u];
        un.pos0 = from;
        un.dest = to;
        un.speed = speed;
        un.move_t = t;
    }

    /// The pulls on now.
    fn pulls(&self) -> Vec<ActivePull<'a>> {
        let t = self.t;
        let mut seen: Vec<ActivePull<'a>> = Vec::new();
        for u in self.alive_units() {
            for &(i, until) in &self.units[u].marks {
                if until <= t {
                    continue;
                }
                let Some(pl) = self.mark_spec(i).and_then(|m| m.pull.as_ref()) else { continue };
                let p = self.pos(u);
                let d = dist(p, (0.0, 0.0));
                match seen.iter_mut().find(|e| e.0 == i) {
                    Some(_) if pl.on_player => {}
                    Some(e) => {
                        let cur = e.3.map(|a| dist(self.pos(a), (0.0, 0.0))).unwrap_or(f64::INFINITY);
                        if d < cur {
                            e.1 = p;
                            e.3 = Some(u);
                        }
                    }
                    None if pl.on_player => seen.push((i, (0.0, 0.0), pl, None)),
                    None => seen.push((i, p, pl, Some(u))),
                }
            }
        }
        // A pull onto the player (Strangledome's dome) holds against others.
        seen.sort_by_key(|e| !e.2.on_player);
        seen
    }

    /// Every unit picks its course for the next STEP seconds.
    pub(super) fn move_tick(&mut self) {
        let t = self.t;
        let alive = self.alive_units();
        if self.ended || alive.is_empty() {
            self.ai.ticking = false;
            return;
        }
        let moving = self.s.scenario.moving;
        let pulls = self.pulls();
        let here: Vec<(usize, (f64, f64))> = alive.iter().map(|&u| (u, self.pos(u))).collect();
        for &(u, p) in &here {
            if self.units[u].dummy {
                continue;
            }
            let guarded = self.units[u].overguard > 0.0;
            // Pulls first: marked by the cast, or within its reach.
            let pulled = if guarded {
                None
            } else {
                pulls.iter().find(|(i, anchor, pl, au)| {
                    *au != Some(u)
                        && (self.units[u].marks.iter().any(|(c, until)| c == i && *until > t)
                            || (pl.reach > 0.0 && dist(p, *anchor) <= pl.reach + HIT_RADIUS))
                })
            };
            let was = self.ai.units[u].pulled;
            self.ai.units[u].pulled = pulled.map(|e| e.0);
            if let Some((i, anchor, pl, _)) = pulled {
                self.rules.add("ability.pull");
                if was != Some(*i) {
                    let name = self.ability_name(*i);
                    self.event(&format!("{name} pulls"));
                }
                let to = gather(p, *anchor, pl.to);
                self.set_course(u, p, to, pl.speed);
                continue;
            }
            let held = !guarded && self.marked(u, |m| m.immobilize).is_some();
            if held || self.ai.units.get(u).is_some_and(|a| a.cover_until > t) || !moving {
                self.set_course(u, p, p, 0.0);
                continue;
            }
            self.rules.add("enemy.ai_movement");
            let tpl = &self.s.templates[self.units[u].template];
            let aim = match &tpl.gun {
                Some(g) => g.aim,
                None if tpl.melee => Aim::Melee,
                None => Aim::Rifle,
            };
            let (lo, hi) = aim.band();
            let d = dist(p, (0.0, 0.0));
            let mut dest = if d > 1e-9 { toward_player(p, d.clamp(lo, hi)) } else { p };
            if d < lo && d > 1e-9 {
                // Too close: back off to the band.
                let k = lo / d;
                dest = (p.0 * k, p.1 * k);
            }
            // Keep apart from neighbours.
            let (mut sx, mut sy) = (0.0, 0.0);
            for &(v, q) in &here {
                if v == u {
                    continue;
                }
                let (dx, dy) = (p.0 - q.0, p.1 - q.1);
                let dd = (dx * dx + dy * dy).sqrt();
                if dd < SPACING {
                    let (ux, uy) = if dd > 1e-9 {
                        (dx / dd, dy / dd)
                    } else {
                        // Same spot: split by index.
                        let a = (u as f64) * 2.399;
                        (a.cos(), a.sin())
                    };
                    sx += ux * (SPACING - dd);
                    sy += uy * (SPACING - dd);
                }
            }
            dest = (dest.0 + sx, dest.1 + sy);
            let base = if aim == Aim::Melee { MELEE_SPEED } else { WALK_SPEED };
            let slow = self.slow_of(u);
            if slow > 0.0 {
                self.rules.add("ability.slow_movement");
            }
            self.set_course(u, p, dest, base * (1.0 - slow));
        }
        self.push(t + STEP, EvKind::Incoming(AiEv::Move));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn courses_stop_at_their_end() {
        assert_eq!(toward_player((20.0, 0.0), 12.0), (12.0, 0.0));
        assert_eq!(toward_player((5.0, 0.0), 12.0), (5.0, 0.0));
        assert_eq!(along((0.0, 0.0), (10.0, 0.0), 4.0, 1.0), (4.0, 0.0));
        assert_eq!(along((0.0, 0.0), (10.0, 0.0), 4.0, 5.0), (10.0, 0.0));
        assert_eq!(gather((10.0, 0.0), (0.0, 0.0), 2.0), (2.0, 0.0));
    }
}
