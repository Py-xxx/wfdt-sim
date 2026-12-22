// Miasma (Saryn). Viral damage each second to everyone in range for its
// duration, x4 on spored enemies, a guaranteed Viral proc on cast; spored
// enemies that die while sickened spread their spores (Miasma@2821586).
fn on_cast(a) {
    a.cast_time(1.5);
    a.rule("frame.cast_times");
    a.rule("ability.miasma");
    a.rule("ability.infected_multiplier");
    let r = a.value("range");
    let s = a.value("duration");
    a.strike(#{ hits: [#{ type: "Viral", damage: 1.0 }], radius: r, procs: true });
    a.pulse(#{
        hit: #{ type: "Viral", damage: a.value("Viral damage") },
        every: 1.0,
        targets: 1000,
        radius: r,
        seconds: s + 0.5,
        count: s.floor(),
        infected_multiplier: a.raw("Spores damage multiplier"),
    });
    a.mark(#{ seconds: s, radius: r, spread_on_death: true });
    a.note("the brief stun on cast is not modelled");
}
