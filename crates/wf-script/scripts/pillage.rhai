// Pillage (Hildryn; through the Helminth for 50 energy). A pulse from 8 m x
// Range grows for 2 s x Duration, taking shields or armor from the enemies it
// reaches; they come back to the player as shields and overshields
// (Pillage@2817402).
fn on_cast(a) {
    a.rule("ability.pillage");
    a.rule("ability.pillage_radius");
    a.energy_cost(50);
    a.cast_time(0.75);
    a.one_handed();
    let grow = a.value("expansion duration");
    let start = a.value("pulse initial radius");
    a.mark(#{
        seconds: grow,
        radius: start + 20.0 * grow,
        wave_start: start,
        wave_speed: 20.0,
        pillage: a.value("drain per enemy"),
    });
    a.note("Hildryn's own cast costs shields; the status cleanse isn't modelled");
}
