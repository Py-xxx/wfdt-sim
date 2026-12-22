return {
	["Corpus Tech"] = {
		General = {
			Abilities = { "Deploy Shield Osprey" },
			Description = "Energy Repeater, deploys Drones",
			Faction = "Corpus",
			Image = "CrewmanTech.png",
			InternalName = "/Lotus/Types/Enemies/Corpus/Spaceman/AIWeek/DeployableSpacemanAgent",
			--Introduced = "?",
			Link = "Corpus Tech",
			Name = "Corpus Tech",
			Planets = { "Venus", "Earth", "Mars", "Jupiter", "Neptune", "Pluto", "Eris", "Europa" },
			Scans = 3,
			Type = "Heavy",
			Weapons = { "Supra", "Prova" },
		},
		Stats = {
			Attacks = {
				{
					AttackName = "Shot Damage",
					DamageDistribution = {
						Impact = 0.1,
						Puncture = 0.75,
						Slash = 0.15,
					},
					TotalDamage = 15,
					StatusChance = 0,
				},
			},
			Health = 700,
			EximusHealth = 700,
			Shield = 250,
			EximusShield = 250,
			Affinity = 500,
			BaseLevel = 15,
			Multis = { "Head: 3.0x" },
		}
	},
	Crewman = {
		General = {
			Description = "",
			Faction = "Corpus",
			Image = "CrewmanNormal.png",
			InternalName = "/Lotus/Types/Enemies/Corpus/Spaceman/AIWeek/RifleSpacemanAgent",
			--Introduced = "?",
			Link = "Crewman",
			Name = "Crewman",
			Scans = 20,
			Type = "Ranged",
			Weapons = { "Dera", "Prova" },
		},
		Stats = {
			Attacks = {
				{
					AttackName = "Shot Damage",
					DamageDistribution = {
						Impact = 0.1,
						Puncture = 0.75,
						Slash = 0.15,
					},
					TotalDamage = 7,
					StatusChance = 0.01,
				},
				{
					AttackName = "Grenade Damage",
					DamageDistribution = {
						Blast = 1
					},
					TotalDamage = 400,
				},
			},
			Health = 90,
			EximusHealth = 90,
			Shield = 120,
			EximusShield = 120,
			Affinity = 50,
			BaseLevel = 1,
			Multis = { "Head: 3.0x" },
		}
	},
}
