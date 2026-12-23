use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use cobble_core::catalog::{
    self, CategoryTag, PackEntry, ProjectDetails, SearchHit, SearchPage, SearchQuery, Update,
};
use cobble_core::error::Result;
use cobble_core::game::install::{self, LwjglVersions};
use cobble_core::game::loader::{self, LoaderKind};
use cobble_core::runner::profiler::Sample;
use image::RgbaImage;

use crate::render::blocks::BlockDef;
use crate::render::pixelfont::PixelFont;
use crate::render::textures::{
    BlockFacesRgba, SkinSpec, cached_remote_banner_min, compose_block, fetch_skin_rgba,
    load_cracks, load_local_image, load_remote_banner, prefetch_hits_media,
    preload_block_catalog_thumbs,
};
use crate::runtime::CoreBridge;

const COVER_WIDTH: u32 = 1120;

impl CoreBridge {
    pub async fn search_projects(&self, query: SearchQuery) -> Result<SearchPage> {
        self.try_run(|core| async move { catalog::search(&core.http, &query).await })
            .await
    }

    pub async fn project_details(&self, id: String) -> Result<ProjectDetails> {
        self.try_run(|core| async move { catalog::details(&core.http, &id).await })
            .await
    }

    pub async fn pack_contents(&self, version_id: String) -> Result<Vec<PackEntry>> {
        self.try_run(|core| async move { catalog::pack_contents(&core.http, &version_id).await })
            .await
    }

    pub async fn categories(&self) -> Result<Vec<CategoryTag>> {
        self.try_run(|core| async move { catalog::categories(&core.http).await })
            .await
    }

    pub async fn mod_requirements(
        &self,
        instance_id: String,
    ) -> Result<HashMap<String, Vec<String>>> {
        self.try_run(|core| async move {
            let target = core.instances.get(&instance_id)?;
            catalog::requirements(&core.http, &target).await
        })
        .await
    }

    pub async fn content_updates(&self, instance_id: String) -> Result<Vec<Update>> {
        self.try_run(|core| async move {
            let target = core.instances.get(&instance_id)?;
            catalog::updates(&core.http, &core.paths, &target).await
        })
        .await
    }

    pub async fn available_versions(
        &self,
        game_version: String,
        loader: Option<LoaderKind>,
    ) -> Option<(Option<Vec<String>>, Option<LwjglVersions>)> {
        self.run(|core| async move {
            let loaders = async {
                match loader {
                    Some(kind) => loader::versions(&core.http, kind, &game_version).await.ok(),
                    None => Some(Vec::new()),
                }
            };
            let lwjgl = install::lwjgl_versions(&core.http, &core.paths, &game_version);
            let (loaders, lwjgl) = tokio::join!(loaders, lwjgl);
            (loaders, lwjgl.ok())
        })
        .await
    }

    pub async fn sample(&self, instance_id: String) -> Option<Sample> {
        self.run(|core| async move { core.runner.sample(instance_id).await })
            .await
            .flatten()
    }

    pub async fn prism_profile(&self) -> Option<String> {
        self.run(|core| async move { core.auth.prism_profile().await })
            .await
            .flatten()
    }

    pub async fn pixel_font(&self) -> Option<Arc<PixelFont>> {
        self.run(|core| async move { PixelFont::load(&core).await })
            .await
            .flatten()
    }

    pub async fn block_faces(
        &self,
        font: Option<Arc<PixelFont>>,
        block: BlockDef,
    ) -> Option<BlockFacesRgba> {
        self.run(|core| async move { compose_block(&core, font.as_deref(), &block).await })
            .await
            .flatten()
    }

    pub async fn cracks(&self) -> Vec<RgbaImage> {
        self.run(|core| async move { load_cracks(&core).await })
            .await
            .unwrap_or_default()
    }

    pub async fn skin(&self, spec: SkinSpec) -> Option<RgbaImage> {
        self.run(|core| async move { fetch_skin_rgba(&core, &spec).await })
            .await
            .flatten()
    }

    pub async fn preload_block_thumbs(&self) {
        self.run(|core| async move { preload_block_catalog_thumbs(&core).await })
            .await;
    }

    pub async fn local_image(&self, path: PathBuf, size: u32, nearest: bool) {
        self.run(|_| async move { load_local_image(&path, size, nearest).await })
            .await;
    }

    pub fn prefetch_media(&self, hits: &[SearchHit], covers: usize) {
        prefetch_hits_media(&self.runtime, self.core.clone(), hits, covers);
    }

    pub fn prefetch_project(&self, id: &str, cover: Option<&str>) {
        if catalog::cached_details(id).is_none() {
            let core = self.core.clone();
            let id = id.to_owned();
            self.runtime.spawn(async move {
                let _ = catalog::details(&core.http, &id).await;
            });
        }
        let Some(url) = cover.filter(|url| !cached_remote_banner_min(url, COVER_WIDTH)) else {
            return;
        };
        let core = self.core.clone();
        let url = url.to_owned();
        self.runtime.spawn(async move {
            let _ = load_remote_banner(&core, &url, COVER_WIDTH).await;
        });
    }
}
