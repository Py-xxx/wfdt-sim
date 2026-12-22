// Discharge (Volt). Stuns everyone within range; stunned enemies arc
// Electricity at each other every 0.5 s while stunned (Discharge@2821598).
fn on_cast(a) {
    a.cast_time(1.0);
    a.rule("frame.cast_times");
    a.rule("ability.discharge");
    a.rule("ability.disarm");
    let r = a.value("electric pulse range");
    let s = a.value("stun duration");
    a.mark(#{ seconds: s, radius: r, immobilize: true, disarm: true });
    a.pulse(#{
        hit: #{ type: "Electricity", damage: a.value("Electricity damage/second") / 2.0 },
        every: 0.5, targets: 1000, radius: r, seconds: s,
    });
    a.note("arc damage falling to 50% at the edge of range, and the arcs' 8 m reach, are not modelled");
}
