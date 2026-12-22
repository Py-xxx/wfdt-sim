// Tribute (Titania). Cast animation 1 s (article). Its aura buffs help
// companions and Razorflies (Full Moon) or defence, none of them the
// weapon, so it only costs time and energy here.
fn on_cast(a) {
    a.rule("frame.cast_times");
    a.cast_time(1.0);
    a.note("Full Moon (Razorflies, companions), Thorns, Dust and Entangle are not simulated");
}
