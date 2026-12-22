# Test fixtures

Trimmed copies of real source data, captured 2026-12-21, so tests run offline.

- `Export*_en.json`: entries from DE's Public Export
  (`origin.warframe.com/PublicExport`), cut down to a few weapons, mods and
  Warframes.
- `wiki/*.lua`: entries from the WARFRAME Wiki data modules
  (`Module:Weapons/data/*`, `Module:Mods/data`, `Module:Warframes/data`,
  `Module:Enemies/data/grineer`) at
  wiki.warframe.com, by the wiki's contributors, licensed **CC BY-SA**. Only
  the listed entries were kept; the content of each entry is unchanged.
  Arca Plasmor and Paris were added to `Weapons_data_primary.lua` on
  2026-12-22 for the Condition Overload tests.
- `ExportRelicArcane_en.json` (added 2026-12-22): six arcanes and one relic
  from the export's relic and arcane manifest.
- `wiki/Arcane_data.lua` (added 2026-12-22): the same six arcanes from
  `Module:Arcane/data`, same source and licence as the other modules.
- `wiki/Condition Overload (Mechanic).wiki`: the whole wikitext of that
  article (revision 2826494), same source and licence.

- `wiki/Enemies_data_<faction>.lua` for every faction but Grineer (added
  2026-12-22): one or two entries each from the other `Module:Enemies/data/*`
  modules, same source and licence; entries unchanged.

- `ExportSentinels_en.json` and `wiki/Companions_data.lua` (added
  2026-12-22): Carrier Prime, Adarza Kavat, Smeeta Kavat and Panzer
  Vulpaphyla from the export's sentinel manifest; the same four plus Dorma
  Hound from `Module:Companions/data` (same source and licence as the other
  modules); entries unchanged.

Regenerate from fresh downloads with the script used to make them (not in the
repo); expected values in `tests/import.rs` must then be re-checked.

- `wiki/Fire Blast.wiki`, `wiki/Inferno.wiki`, `wiki/Immolation.wiki` (added
  2026-12-22): the wikitext of those articles (revisions 2821422, 2821423,
  2823544) up to the infobox's `| interactions` field, same source and
  licence; the kept part is unchanged.

- `wiki/Companion (incapacitation).wiki` and `wiki/Hound (Companion) parts.wiki`
  (added 2026-12-22): the incapacitation paragraph of the Companion article
  (revision 2826089) and the Core and Bracket galleries of Hound (Companion)
  (revision 2833726), same source and licence; the kept part is unchanged.
  `wf-engine/src/pet.rs` checks its constants against them.
