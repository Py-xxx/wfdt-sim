// Toxic Lash (Saryn). An Extra Hit of Toxin on every weapon hit, and while
// it is on, weapon hits burst Spores (Toxic Lash@2833607).
fn on_cast(a) {
    a.rule("ability.toxic_lash");
    a.rule("ability.burst_spreads");
    let d = a.value("duration");
    a.buff("extra_hit:Toxin", a.value("added gun damage"), d);
    a.burst(#{ seconds: d });
    a.refreshable();
    a.note("melee weapons get twice the Extra Hit; the gun value is used for every weapon");
    a.note("the Extra Hit's guaranteed Toxin proc and the second Extra Hit on spored enemies are not modelled");
}
