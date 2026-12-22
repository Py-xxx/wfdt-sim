// Condemn (Harrow). Chains enemies in its path in place (Condemn@2821444).
fn on_cast(a) {
    a.one_handed();
    a.rule("ability.condemn");
    a.rule("ability.disarm");
    a.mark(#{ seconds: a.value("duration"), radius: a.value("range"), immobilize: true, disarm: true });
    a.note("the wave is taken to reach every enemy within range; shields per enemy are not modelled");
}
