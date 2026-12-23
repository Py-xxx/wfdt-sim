// Gloom (Sevagoth). A channelled aura that grows from 4 to 16 m x Range at
// 2 m/s x Duration: enemies inside are slowed, the player steals life from
// the damage dealt, and it drains energy per enemy inside (Gloom@2816186).
fn on_cast(a) {
    a.channel("");
    a.channel_drain(0.0);
    a.rule("ability.gloom");
    a.rule("ability.aura");
    a.mark(#{
        seconds: 1.0,
        aura: true,
        radius: a.upper("range"),
        wave_start: a.value("range"),
        wave_speed: a.value("range increase"),
        slow: min(a.value("slow"), a.raw("slow cap")),
        drain_per_enemy: a.drain(0.75),
        drain_cap: a.raw("energy drain enemy cap").to_int(),
    });
    a.defense(#{ lifesteal: min(a.value("life steal"), 1.0) });
    a.note("the slow doesn't slow movement; Death Well isn't modelled");
}
