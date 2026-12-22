// Razorwing (Titania). Channelled: Dex Pixia and Diwata while energy lasts.
// Cast animation 1.4 s (article). 50% evasion while on (article, revision
// 2822521): enemy shots miss that often (rule defense.evasion). Razorflies
// are not simulated yet.
fn on_cast(a) {
    a.rule("frame.cast_times");
    a.channel("Dex Pixia");
    a.cast_time(1.4);
    a.defense(#{evasion: 0.5});
    a.note("Razorflies are not simulated");
}
