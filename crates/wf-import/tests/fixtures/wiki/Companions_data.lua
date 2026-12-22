return {
	["Companions"] = {
		["Adarza Kavat"] = {
			Armor = 300,
			Attacks = {
				{
					AttackName = "Adarza Claws",
					CritChance = 0.3,
					CritMultiplier = 2.5,
					Damage = { Puncture = 45, Slash = 45 },
					StatusChance = 0.05,
					TotalDamage = 90
				}
			},
			Category = "Pets",
			CodexSecret = false,
			CompatibilityTags = { "KAVAT_MOD" },
			Description = "Piercing eyes reflect deadly instincts.",
			Energy = 100,
			Health = 310,
			Icon = "IconAdarza.png",
			Image = "AdarzaKavat.png",
			InternalName = "/Lotus/Types/Game/CatbrowPet/MirrorCatbrowPetPowerSuit",
			Introduced = "Specters of the Rail",
			Link = "Adarza Kavat",
			Name = "Adarza Kavat",
			Polarities = { "Penjaga", "Penjaga" },
			ProductCategory = "KubrowPets",
			SellPrice = 0,
			Shield = 230,
			SquadPortrait = "AdarzaKavatLargePortrait.png",
			Stamina = 8,
			Tradable = false,
			Type = "Kavat" 
		},
		["Carrier Prime"] = {
			Armor = 150,
			BuildPrice = 15000,
			BuildQuantity = 1,
			BuildTime = 86400,
			Category = "Sentinels",
			CodexSecret = false,
			CompatibilityTags = { "SENTINEL_MOD" },
			Components = {
				{
					Description = "This ornate sentinel is an excellent example of late Orokin craftsmanship and styling.",
					Image = "blueprint.png",
					InternalName = "/Lotus/Types/Recipes/SentinelRecipes/PrimeCarrierSentinelBlueprint",
					ItemCount = 1,
					Name = "Blueprint",
					Tradable = true 
				},
				{
					Description = "A prime sentinel-crafting component.",
					Image = "prime-carapace.png",
					InternalName = "/Lotus/Types/Recipes/Weapons/WeaponParts/PrimeCarrierCarapace",
					ItemCount = 1,
					Name = "Carapace",
					Tradable = true 
				},
				{
					Description = "A prime sentinel-crafting component.",
					Image = "prime-cerebrum.png",
					InternalName = "/Lotus/Types/Recipes/Weapons/WeaponParts/PrimeCarrierCerebrum",
					ItemCount = 1,
					Name = "Cerebrum",
					Tradable = true 
				},
				{
					Description = "Ancient energy cell from the Orokin era.Locations: Ceres, Saturn, and Deimos.",
					Image = "orokin-cell.png",
					InternalName = "/Lotus/Types/Items/MiscItems/OrokinCell",
					ItemCount = 6,
					Name = "Orokin Cell",
					Tradable = false 
				},
				{
					Description = "A prime sentinel-crafting component.",
					Image = "prime-systems.png",
					InternalName = "/Lotus/Types/Recipes/Weapons/WeaponParts/PrimeCarrierSystems",
					ItemCount = 1,
					Name = "Systems",
					Tradable = true 
				} 
			},
			ConsumeOnBuild = true,
			Description = "This ornate sentinel is an excellent example of late Orokin craftsmanship and styling.",
			Energy = 100,
			EstimatedVaultDate = "2017 05 30",
			Health = 650,
			Image = "CarrierPrime.png",
			InternalName = "/Lotus/Types/Sentinels/SentinelPowersuits/PrimeCarrierPowerSuit",
			Introduced = "16.11",
			Link = "Carrier/Prime",
			Name = "Carrier Prime",
			Polarities = { "Penjaga", "Penjaga", "Madurai", "Penjaga", "Vazarin", "Penjaga" },
			ProductCategory = "Sentinels",
			SellPrice = 5000,
			Shield = 300,
			SkipBuildTimePrice = 30,
			SquadPortrait = "CarrierPrimeLargePortrait.png",
			Stamina = 8,
			Tradable = true,
			Type = "Sentinel",
			VaultDate = "2017 05 30",
			Vaulted = true 
		},
		["Dorma Hound"] = {
			BuildPrice = 50000,
			BuildQuantity = 1,
			BuildTime = 86400,
			Category = "Pets",
			Components = {
				{
					Description = "",
					Image = "blueprint.png",
					InternalName = "/Lotus/Types/Recipes/ZanukaPetParts/ZanukaPetPartHeadABlueprint",
					ItemCount = 1,
					Name = "Blueprint",
					Tradable = false 
				},
				{
					Description = "Soft metal used in microelectronics and energy weapons.Locations: Mars and Uranus.",
					Image = "gallium.png",
					InternalName = "/Lotus/Types/Items/MiscItems/Gallium",
					ItemCount = 5,
					Name = "Gallium",
					Tradable = false 
				},
				{
					Description = "Controls the electrical flow throughout the circuitry within robotic organisms.Acquired by disassembling Mirewinder Servofish.",
					Image = "mirewinder-parallel-biode.png",
					InternalName = "/Lotus/Types/Items/Fish/Solaris/FishParts/CorpusFishParralelBiodeItem",
					ItemCount = 10,
					Name = "Mirewinder Parallel Biode",
					Tradable = false 
				},
				{
					Description = "Polished and cut to perfection.Location: Old Man Suumbaat in Cetus",
					Image = "radian-sentirum.png",
					InternalName = "/Lotus/Types/Items/Gems/Eidolon/EidolonGemACutAItem",
					ItemCount = 2,
					Name = "Radian Sentirum",
					Tradable = false 
				},
				{
					Description = "Discharged specter particles form an inert dust that can be collected and re-energized for various robotic projects.",
					ExcludeFromCodex = true,
					Image = "spectral-debris.png",
					InternalName = "/Lotus/Types/Items/MiscItems/SpecterParticleResidue",
					ItemCount = 5,
					Name = "Spectral Debris",
					Tradable = false 
				} 
			},
			ConsumeOnBuild = true,
			CritChance = 0,
			CritMultiplier = 0,
			DamagePerShot = { 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0 },
			Description = "Hounds are powerful robotic comanions optimized for combat. They are programmed to excel at battlefield control and can be configured for countless scenarios.",
			Disposition = 1,
			FireRate = 0,
			Image = "DormaHound.png",
			InternalName = "/Lotus/Types/Friendly/Pets/ZanukaPets/ZanukaPetParts/ZanukaPetPartHeadA",
			Introduced = "30.5",
			Link = "Model#Dorma",
			Mastery = 0,
			Name = "Dorma Hound",
			ProductCategory = "Pistols",
			SkipBuildTimePrice = 25,
			SquadPortrait = "DormaHoundLargePortrait.png",
			StatusChance = 0,
			TotalDamage = 0,
			Tradable = false,
			Type = "Hound" 
		},
		["Panzer Vulpaphyla"] = {
			Armor = 300,
			Attacks = {
				{
					AttackName = "Panzer Claws",
					CritChance = 0.25,
					CritMultiplier = 2,
					Damage = { Slash = 45, Toxin = 45 },
					StatusChance = 0.125,
					TotalDamage = 90
				}
			},
			Category = "Pets",
			CodexSecret = false,
			CompatibilityTags = { "VULPAPHYLA_MOD" },
			Description = "Fast and foxy, Vulpaphyla are agile allies to bring along on your next adventure.",
			Energy = 100,
			Health = 680,
			Icon = "IconPanzer.png",
			Image = "PanzerVulpaphyla.png",
			InternalName = "/Lotus/Types/Friendly/Pets/CreaturePets/ArmoredInfestedCatbrowPetPowerSuit",
			Introduced = "29",
			Link = "Panzer Vulpaphyla",
			Name = "Panzer Vulpaphyla",
			Polarities = { "Penjaga" },
			ProductCategory = "KubrowPets",
			SellPrice = 0,
			Shield = 370,
			SquadPortrait = "PanzerVulpaphylaLargePortrait.png",
			Stamina = 8,
			Tradable = false,
			Type = "Vulpaphyla" 
		},
		["Smeeta Kavat"] = {
			Armor = 300,
			Attacks = {
				{
					AttackName = "Smeeta Claws",
					CritChance = 0.2,
					CritMultiplier = 2,
					Damage = { Slash = 80 },
					StatusChance = 0.075,
					TotalDamage = 80
				}
			},
			Category = "Pets",
			CodexSecret = false,
			CompatibilityTags = { "KAVAT_MOD" },
			Description = "This sly feline is playful yet devious.",
			Energy = 100,
			Health = 390,
			Icon = "IconSmeeta.png",
			Image = "SmeetaKavat.png",
			InternalName = "/Lotus/Types/Game/CatbrowPet/CheshireCatbrowPetPowerSuit",
			Introduced = "Specters of the Rail",
			Link = "Smeeta Kavat",
			Name = "Smeeta Kavat",
			ProductCategory = "KubrowPets",
			Polarities = { "Penjaga", "Penjaga" },
			SellPrice = 0,
			Shield = 230,
			SquadPortrait = "SmeetaKavatLargePortrait.png",
			Stamina = 8,
			Tradable = false,
			Type = "Kavat" 
		}, 
	}
}