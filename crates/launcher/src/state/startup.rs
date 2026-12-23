use std::sync::Arc;
use std::time::Duration;

use cobble_core::catalog::{self, ProjectKind, SearchQuery, SearchSort};
use cobble_core::game::loader::LoaderKind;

use crate::render::blocks::{block_for, grass_block};
use crate::render::textures::{
    BlockFacesRgba, SkinSpec, compose_block, fetch_skin_rgba, prefetch_hits_media, skin_of,
};
use crate::runtime::CoreBridge;

const WARM_UP_DELAY: Duration = Duration::from_millis(350);
const WARM_UP_HITS: usize = 12;

// Decode local surfaces while GPUI creates the window and Metal pipelines.
// Never wait for the network, pack artwork or sign lettering on the UI thread.
pub struct StartupScene {
    pub faces: std::sync::mpsc::Receiver<(String, BlockFacesRgba)>,
    pub skins: std::sync::mpsc::Receiver<(SkinSpec, image::RgbaImage)>,
}

pub fn preload_scene(bridge: &CoreBridge) -> StartupScene {
    let (face_tx, faces) = std::sync::mpsc::channel();
    let (skin_tx, skins) = std::sync::mpsc::channel();
    let snapshot = bridge.core.snapshot();
    let active = snapshot
        .accounts
        .entries
        .iter()
        .find(|a| Some(&a.id) == snapshot.accounts.active.as_ref());
    let skin = skin_of(active);
    let fallback = skin.url.is_some().then(|| skin_of(None));
    for spec in std::iter::once(skin).chain(fallback) {
        let core = bridge.core.clone();
        let tx = skin_tx.clone();
        bridge.runtime.spawn(async move {
            if let Some(img) = fetch_skin_rgba(&core, &spec).await {
                let _ = tx.send((spec, img));
            }
        });
    }
    let center = snapshot
        .instances
        .iter()
        .position(|i| Some(&i.id) == snapshot.selected_instance.as_ref())
        .unwrap_or(0);
    let mut blocks: Vec<_> = snapshot
        .instances
        .iter()
        .enumerate()
        .filter(|(index, _)| index.abs_diff(center) <= 3)
        .map(|(_, inst)| block_for(inst, None))
        .collect();
    if blocks.is_empty() {
        blocks.push(grass_block());
    }
    for mut block in blocks {
        block.icon = None;
        block.sign = None;
        let core = bridge.core.clone();
        let tx = face_tx.clone();
        bridge.runtime.spawn(async move {
            if let Some(data) = compose_block(&core, None, &block).await {
                let _ = tx.send((block.id, data));
            }
        });
    }
    StartupScene { faces, skins }
}

pub fn warm_up_catalog(bridge: &Arc<CoreBridge>, mods_target: Option<(String, LoaderKind)>) {
    let warm = bridge.clone();
    bridge.runtime.spawn(async move {
        tokio::time::sleep(WARM_UP_DELAY).await;
        let http = &warm.core.http;
        let modpacks = first_page(ProjectKind::Modpack, None, None);
        let mods = async {
            let (version, loader) = mods_target?;
            let query = first_page(ProjectKind::Mod, Some(version), Some(loader));
            catalog::search(http, &query).await.ok()
        };
        let (_, modpacks, mods) = tokio::join!(
            catalog::categories(http),
            catalog::search(http, &modpacks),
            mods,
        );
        for (page, covers) in [(modpacks.ok(), 2), (mods, 0)] {
            let Some(page) = page else {
                continue;
            };
            let hits = &page.hits[..page.hits.len().min(WARM_UP_HITS)];
            prefetch_hits_media(&warm.runtime, warm.core.clone(), hits, covers);
        }
    });
}

fn first_page(
    kind: ProjectKind,
    game_version: Option<String>,
    loader: Option<LoaderKind>,
) -> SearchQuery {
    SearchQuery {
        text: String::new(),
        kind,
        game_version,
        loader,
        sort: SearchSort::Relevance,
        offset: 0,
        category: None,
        side: None,
    }
}
