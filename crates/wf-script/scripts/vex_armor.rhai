// Vex Armor (Chroma). Fury: base damage per point of health lost and per
// ranged weapon kill; Scorn: armor (a share of base armor) per point of
// shields lost and per melee kill. Recasting keeps what they have
// (Vex Armor@2821419).
fn on_cast(a) {
    a.one_handed();
    a.rule("ability.grow");
    let d = a.value("duration");
    a.grow(#{
        buff: "base_damage",
        per_health_lost: a.value("Fury damage bonus per health point"),
        per_kill: a.value("Fury damage bonus per ranged"),
        kills: "ranged",
        cap: a.value("Fury max damage"),
        seconds: d,
    });
    a.grow(#{
        buff: "armor",
        per_shield_lost: a.value("Scorn armor bonus per shield point"),
        per_kill: a.value("Scorn armor bonus per melee"),
        kills: "melee",
        cap: a.value("Scorn max armor"),
        seconds: d,
    });
    a.refreshable();
    a.note("weak point kills (double Fury) and Fury on Chroma's abilities are not modelled");
}
