use super::*;

pub(super) struct Nx1Lane;

const SOURCE_REQUIRED: &str = "NX1 assets require the source fastfile adapter, not a PC zone image";

impl ZoneLane for Nx1Lane {
    fn game(&self) -> ZoneGame {
        ZoneGame::Nx1
    }
    fn capabilities(&self) -> &'static [(PreparedCapability, LaneStatus)] {
        &[]
    }
    fn load_world(
        &self,
        _: &Path,
        _: &ZoneImage,
        _: &LoadProgress,
        _: asset_model::SharedXModelSurfaces,
        _: crate::MaterialCatalog,
        _: &mut std::collections::BTreeMap<
            String,
            Result<crate::FilmVision, crate::FilmVisionParseError>,
        >,
    ) -> LoadedWorld {
        LoadedWorld::with_gap(
            WorldDrawPolicy::default(),
            PreparedCapability::PreparedWorld,
            SOURCE_REQUIRED,
            None,
        )
    }
    fn load_common_mp(
        &self,
        _: &Path,
        _: &ZoneImage,
        _: &LoadProgress,
        _: bool,
        material_seed: crate::MaterialCatalog,
    ) -> CommonCensus {
        CommonCensus {
            material_population: material_seed,
            report: vec![SOURCE_REQUIRED.into()],
            ..Default::default()
        }
    }
    fn load_material_population(
        &self,
        _: &Path,
        _: &ZoneImage,
        _: &LoadProgress,
        material_seed: crate::MaterialCatalog,
    ) -> MaterialPopulation {
        MaterialPopulation {
            materials: material_seed,
            report: vec![SOURCE_REQUIRED.into()],
            ..Default::default()
        }
    }
}
