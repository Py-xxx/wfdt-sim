return {
	["Corrupted Lancer"] = {
		General = {
			Description = "",
			Faction = "Orokin",
			Image = "OrokinRifleLancerAvatar.png",
			InternalName = "/Lotus/Types/Enemies/Orokin/RifleLancer",
			--Introduced = "?",
			Link = "Corrupted Lancer",
			Name = "Corrupted Lancer",
			Scans = 20,
			Type = "Ranged",
			Weapons = { "Grataka", "Sheev" },
		},
		Stats = {
			Attacks = {
				{
					AttackName = "Shot Damage",
					DamageDistribution = {
						Impact = 0.2,
						Puncture = 0.2,
						Slash = 0.6,
					},
                    TotalDamage = 3,
					StatusChance = 0,
				},
				{
					AttackName = "Grenade Damage",
					DamageDistribution = {
						Blast = 1,
					},
                    TotalDamage = 400,
					StatusChance = 0,
				},
			},
			Health = 100,
			EximusHealth = 100,
			Armor = 200,
			Affinity = 50,
			BaseLevel = 1,
			Multis = { "Head: 3.0x" },
		}
	},
}
