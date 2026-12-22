// Collective Curse (Kullervo). Chains the enemies in a 65 degree cone; the
// player's weapon and ability damage to one reaches the others at 50%
// (x Strength, at most 100%), ignoring armor (Collective Curse@2821479).
fn on_cast(a) {
    a.rule("ability.collective_curse");
    a.rule("ability.curse_share");
    let share = a.value("damage redirection");
    let cap = a.raw("dmg redirection cap");
    if share > cap { share = cap; }
    a.mark(#{ seconds: a.value("duration"), radius: a.value("wave distance"), cone: a.raw("cone angle"), curse: share });
}
