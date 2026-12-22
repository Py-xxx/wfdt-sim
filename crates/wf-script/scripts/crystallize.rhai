// Crystallize (Citrine). Growths on every enemy in range: hits on them crit
// at 300%; enemies are held in place and take Impact on landing.
fn on_cast(a) {
    a.rule("ability.crystallize");
    a.rule("realism.growth_hits");
    a.rule("ability.disarm");
    let r = a.value("range");
    a.mark(#{ seconds: a.value("duration"), radius: r, growth: true, immobilize: true, disarm: true });
    a.strike(#{ hits: [#{ type: "Impact", damage: a.value("Impact damage") }], radius: r });
    a.note("the 190 degree sight cone is taken to cover every enemy in range");
}
