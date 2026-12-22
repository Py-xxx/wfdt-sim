// Primal Fury (Wukong). Channelled: the Iron Staff while energy lasts
// (Primal Fury@2821613); the build's weapon should be "Iron Staff".
fn on_cast(a) {
    a.rule("ability.primal_fury");
    a.channel("Iron Staff");
}
