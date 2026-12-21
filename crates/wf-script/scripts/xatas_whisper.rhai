// Xata's Whisper (Xaku). An extra Void hit per damage instance.
fn on_cast(a) {
    a.rule("ability.xatas_whisper");
    a.refreshable();
    a.buff("extra_hit:Void", a.value("Void damage bonus"), a.value("duration"));
}
