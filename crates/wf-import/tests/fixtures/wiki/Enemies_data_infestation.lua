return {
	Charger = {
		General = {
			Description = "Fast with weak claw attacks",
			Faction = "Infested",
			Image = "QuadrupedAvatar.png",
			InternalName = "/Lotus/Types/Enemies/Infested/AiWeek/Quadrupeds/Quadruped",
			Introduced = "6",
			Link = "Charger",
			Name = "Charger",
			Scans = 20,
			Type = "Melee",
			Weapons = { "" },
		},
		Stats = {
			Attacks = {
				{
					AttackName = "Melee Damage",
					DamageDistribution = {
						Impact = 1
					},
					TotalDamage = 25,
					StatusChance = 0.1,
				},
			},
			Health = 80,
			EximusHealth = 80,
			Affinity = 50,
			BaseLevel = 1,
			Multis = { "Head: 1.0x" },
		}
	},
}
