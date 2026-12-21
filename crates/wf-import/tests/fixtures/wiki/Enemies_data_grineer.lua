return {
	Bombard = {
		General = {
			Description = "Long range missile attack",
			Faction = "Grineer",
			Image = "BombardDE.png",
			InternalName = "/Lotus/Types/Enemies/Grineer/AIWeek/RocketBombard",
			--Introduced = "?",
			Link = "Bombard",
			Name = "Bombard",
			Scans = 3,
			Type = "Heavy Ranged",
			Weapons = { "Sheev" },
		},
		Stats = {
			Attacks = {
				{
					AttackName = "Shot Damage",
					DamageDistribution = {
						Blast = 1
					},
					TotalDamage = 25
				},
				{
					AttackName = "Radial Damage",
					DamageDistribution = {
						Blast = 1
					},
					TotalDamage = 40
				}
			},
			Health = 300,
			EximusHealth = 300,
			Armor = 500,
			Affinity = 500,
			BaseLevel = 4,
			Multis = { "Head: 3.0x" },
		}
	},
	Butcher = {
		General = {
			Description = "Blade attacks cause Critical Damage",
			Faction = "Grineer",
			Image = "ButcherDE.png",
			InternalName = "/Lotus/Types/Enemies/Grineer/AIWeek/BladeSawman",
			Introduced = "Vanilla",
			Link = "Butcher",
			Name = "Butcher",
			Scans = 20,
			Type = "Melee",
			Weapons = { "Cleaver" },
		},
		Stats = {
			Attacks = {
				{
					AttackName = "Melee Damage",
					DamageDistribution = {
						Slash = 1
					},
					TotalDamage = 30,
					StatusChance = 0
				},
			},
			Health = 50,
			EximusHealth = 50,
			Armor = 5,
			Affinity = 50,
			BaseLevel = 1,
			Multis = { "Head: 3.0x" },
		}
	},
	["Elite Lancer"] = {
		General = {
			Description = "High Damage",
			Faction = "Grineer",
			Image = "EliteRifleLancerAvatar.png",
			InternalName = "/Lotus/Types/Enemies/Grineer/AIWeek/EliteRifleLancer",
			--Introduced = "?",
			Link = "Elite Lancer",
			Name = "Elite Lancer",
			Scans = 5,
			Type = "Ranged",
			Weapons = { "Hind", "Sheev" },
		},
		Stats = {
			Attacks = {
				{
					AttackName = "Shot Damage",
					DamageDistribution = {
						Impact = 0.4,
						Puncture = 0.2,
						Slash = 0.4
					},
					TotalDamage = 6,
					BurstCount = 5,
					StatusChance = 0.05,
				},
				{
					AttackName = "Grenade Damage",
					DamageDistribution = {
						Blast = 1
					},
					TotalDamage = 80
				},
			},
			Health = 150,
			EximusHealth = 150,
			Armor = 200,
			Affinity = 150,
			BaseLevel = 1,
			Multis = { "Head: 3.0x" },
		}
	},
	["Heavy Gunner"] = {
		General = {
			Description = "High damage minigun",
			Faction = "Grineer",
			Image = "HeavyGunnerDE.png",
			InternalName = "/Lotus/Types/Enemies/Grineer/AIWeek/MinigunBombard",
			--Introduced = "?",
			Link = "Heavy Gunner",
			Name = "Heavy Gunner",
			Scans = 3,
			Type = "Heavy Ranged",
			Weapons = { "Gorgon", "Sheev" },
		},
		Stats = {
			Attacks = {
				{
					AttackName = "Shot Damage",
					DamageDistribution = {
						Impact = 0.75,
						Puncture = 0.15,
						Slash = 0.1
					},
					TotalDamage = 8,
					StatusChance = 0.05,
				}
			},
			Health = 300,
			EximusHealth = 300,
			Armor = 500,
			Affinity = 500,
			BaseLevel = 8,
			Multis = { "Head: 3.0x" },
		}
	},
	Lancer = {
		General = {
			Description = "Heavily armored",
			Faction = "Grineer",
			Image = "LancerDE.png",
			InternalName = "/Lotus/Types/Enemies/Grineer/AIWeek/RifleLancer",
			--Introduced = "?",
			Link = "Lancer",
			Name = "Lancer",
			Scans = 20,
			Type = "Ranged",
			Weapons = { "Grakata", "Sheev" },
		},
		Stats = {
			Attacks = {
				{
					AttackName = "Shot Damage",
					DamageDistribution = {
						Impact = 0.2,
						Puncture = 0.2,
						Slash = 0.6
					},
					TotalDamage = 3,
					StatusChance = 0,
				},
				{
					AttackName = "Grenade Damage",
					DamageDistribution = {
						Blast = 1
					},
					TotalDamage = 80
				},
			},
			Health = 100,
			EximusHealth = 100,
			Armor = 100,
			Affinity = 50,
			BaseLevel = 1,
			Multis = { "Head: 3.0x" },
		}
	},
	Napalm = {
		General = {
			Description = "Creates fire hazards",
			Faction = "Grineer",
			Image = "IncendiaryBombardAvatar.png",
			InternalName = "/Lotus/Types/Enemies/Grineer/AIWeek/IncendiaryBombard",
			--Introduced = "?",
			Link = "Napalm",
			Name = "Napalm",
			Scans = 3,
			Type = "Ranged",
			Weapons = { "Sheev" },
		},
		Stats = {
			Attacks = {
				{
					AttackName = "Napalm Shot Damage",
					DamageDistribution = {
						Heat = 1
					},
					TotalDamage = 50
				},
				{
					AttackName = "Napalm AoE Damage",
					DamageDistribution = {
						Heat = 1
					},
					TotalDamage = 50
				},
			},
			Health = 600,
			EximusHealth = 600,
			Armor = 500,
			Affinity = -1,
			BaseLevel = 6,
			Multis = { "Head: 3.0x" },
		}
	},
	Scorpion = {
		General = {
			Description = "Lethal melee unit with ranged harpoon attack",
			Faction = "Grineer",
			Image = "ScorpionDE.png",
			InternalName = "/Lotus/Types/Enemies/Grineer/AIWeek/MacheteWoman",
			--Introduced = "?",
			Link = "Scorpion",
			Name = "Scorpion",
			Scans = 10,
			Type = "Melee",
			Weapons = { "Machete" },
		},
		Stats = {
			Attacks = {
				{
					AttackName = "Melee Damage",
					DamageDistribution = {
						Impact = 1
					},
					TotalDamage = 50,
					StatusChance = 0.1,
				},
				{
					AttackName = "Hook Damage",
					DamageDistribution = {
						Impact = 0.3333,
						Puncture = 0.3333,
						Slash = 0.3334,
					},
					TotalDamage = 25,
				},
			},
			Health = 150,
			EximusHealth = 150,
			Armor = 150,
			Affinity = -1,
			BaseLevel = 10,
			Multis = { "Head: 3.0x" },
		}
	},
	Seeker = {
		General = {
			Description = "Heavily armored",
			Faction = "Grineer",
			Image = "SeekerDE.png",
			InternalName = "/Lotus/Types/Enemies/Grineer/GrineerMarinePistol",
			Introduced = "6.3",
			Link = "Seeker",
			Name = "Seeker",
			Scans = 5,
			Type = "Ranged Support",
			Weapons = { "Kraken", "Sheev" },
		},
		Stats = {
			Attacks = {
				{
					AttackName = "Shot Damage",
					DamageDistribution = {
						Impact = 0.75,
						Puncture = 0.125,
						Slash = 0.125
					},
					TotalDamage = 49,
					BurstCount = 2,
					StatusChance = 0.13,
				},
			},
			Health = 100,
			EximusHealth = 100,
			Armor = 200,
			Affinity = 150,
			BaseLevel = 1,
			Multis = { "Head: 3.0x" },
		}
	},
	Trooper = {
		General = {
			Description = "Heavily armored, close range Lancer",
			Faction = "Grineer",
			Image = "ShotgunLancerAvatar.png",
			InternalName = "/Lotus/Types/Enemies/Grineer/AIWeek/ShotgunLancer",
			Introduced = "Vanilla",
			Link = "Trooper",
			Name = "Trooper",
			Scans = 10,
			Type = "Ranged",
			Weapons = { "Sobek", "Sheev" },
		},
		Stats = {
			Attacks = {
				{
					AttackName = "Shot Damage",
					DamageDistribution = {
						Impact = 0.2,
						Puncture = 0.2,
						Slash = 0.6
					},
					TotalDamage = 6,
					Multishot = 5,
					StatusChance = 0.05,
				},
				{
					AttackName = "Grenade Damage",
					DamageDistribution = {
						Blast = 1
					},
					TotalDamage = 80
				},
			},
			Health = 120,
			EximusHealth = 120,
			Armor = 150,
			Affinity = 100,
			BaseLevel = 1,
			Multis = { "Head: 3.0x" },
		}
	},
}
