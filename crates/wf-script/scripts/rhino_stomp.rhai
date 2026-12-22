// Rhino Stomp (Rhino; Helminth). Blast to every enemy in range, then a 97.5%
// slow that nearly stops them for the duration (Rhino Stomp@2821542). Only
// the second, full-range damage instance is dealt (ability.rhino_stomp_inner).
fn on_cast(a) {
    a.rule("ability.rhino_stomp");
    a.rule("ability.rhino_stomp_inner");
    let r = a.value("range");
    a.strike(#{ hits: [#{ type: "Blast", damage: a.value("Blast damage") }], radius: r });
    a.mark(#{ seconds: a.value("duration"), radius: r, slow: a.raw("slow"), immobilize: true });
}
