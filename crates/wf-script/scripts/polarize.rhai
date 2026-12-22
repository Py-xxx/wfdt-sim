// Polarize (Mag). The pulse's True damage (x Strength) to every enemy it
// reaches: 8 m (x Range) at once, then 5.9 m/s for 5 s (x Duration)
// (Polarize@2821495). Shields, shards and armor loss: ability.polarize_parts.
fn on_cast(a) {
    a.cast_time(1.0);
    a.rule("frame.cast_times");
    a.one_handed();
    a.rule("ability.polarize");
    a.rule("ability.polarize_parts");
    let reach = a.value("initial pulse radius") + a.raw("pulse travel speed") * a.value("pulse travel time");
    a.strike(#{ hits: [#{ type: "True", damage: a.value("True damage and shield restoration") }], radius: reach });
}
