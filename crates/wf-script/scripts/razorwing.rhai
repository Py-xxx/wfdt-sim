// Razorwing (Titania). Channelled: Dex Pixia and Diwata while energy lasts.
// Cast animation 1.4 s (article). Razorflies are not simulated yet.
fn on_cast(a) {
    a.channel("Dex Pixia");
    a.cast_time(1.4);
    a.note("Razorflies and the 50% evasion are not simulated");
}
