return {
	["Legacyte"] = {
		General = {
			Abilities = {},
			Actor = "",
			CodexSecret = true,
			Description = "With each generation, this Techrot predator becomes stronger, evolving new powers and attacks. Evolving these powerful creatures is metabolically costly for the Techrot, could this be exploited to weaken the Infestation?",
			Faction = "Techrot",
			Missions = {"Legacyte Harvest", "Köbinn West"},
			Image = "Legacyte.png",
			InternalName = "/Lotus/Types/Enemies/WF1999Infested/InfestedWarframeCapture/InfestedCaptureWeaveMutalist",
			Introduced = "38",
			Link = "Legacyte",
			Name = "Legacyte",
			Planets = {"Höllvania"},
			Scans = "",
			Type = "Boss",
			Weapons = {  },
			-- EximusDefault = false,
			-- SteelPathDefault = false,
			-- EmpoweredDefault = false,
		},
		Stats = {
			Attacks = {
                {
					AttackName = "Thrown Glaive Damage",
					DamageDistribution = {
                        Blast = 1,
					},
					TotalDamage = 15,
				},
                {
					AttackName = "Thrown Glaive AoE Damage",
					DamageDistribution = {
                        Blast = 1,
					},
					TotalDamage = 80,
				},
			},
			Affinity = 1500,
			BaseLevel = 1,
			Health = 7500,
			SteelPathHealthBonus = 7500, -- Doesn't seem to have this in practice despite U40 Patchnotes
			ArchimedeaHealthBonus = 7500, -- Doesn't seem to have this in practice despite U40 Patchnotes
			--Multis = { "Head: 4.5x", "Tendril bulbs: 4.5x"}, -- confirm
			ProcResists = {},
			SpawnLevel = 65,
		}
	},
}
