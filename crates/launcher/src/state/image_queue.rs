use std::cell::RefCell;
use std::collections::HashSet;
use std::rc::Rc;

use gpui::Context;

use crate::render::blocks::seeded_block;
use crate::render::textures::{
    cached_block_thumb, cached_remote_banner_min, cached_remote_image, load_block_thumb,
    load_remote_banner, load_remote_image,
};
use crate::state::store::AppStore;

#[derive(Clone)]
pub struct ImageQueue {
    pending: Rc<RefCell<HashSet<String>>>,
    limit: usize,
}

impl Default for ImageQueue {
    fn default() -> Self {
        Self::new(32)
    }
}

impl ImageQueue {
    pub fn new(limit: usize) -> Self {
        Self {
            pending: Rc::new(RefCell::new(HashSet::new())),
            limit,
        }
    }

    pub fn ensure_banner<V: 'static>(&self, url: &str, max_w: u32, cx: &mut Context<V>) {
        if self.pending.borrow().len() >= self.limit || cached_remote_banner_min(url, max_w) {
            return;
        }
        let key = format!("bnr:{url}@{max_w}");
        if !self.pending.borrow_mut().insert(key.clone()) {
            return;
        }
        let bridge = AppStore::of(cx).bridge;
        let pending = self.pending.clone();
        let u = url.to_owned();
        cx.spawn(async move |this, cx| {
            let core = bridge.core.clone();
            let _ = bridge
                .runtime
                .spawn(async move { load_remote_banner(&core, &u, max_w).await })
                .await;
            pending.borrow_mut().remove(&key);
            let _ = this.update(cx, |_, cx| cx.notify());
        })
        .detach();
    }

    pub fn ensure_icon<V: 'static>(&self, seed: &str, url: Option<&str>, cx: &mut Context<V>) {
        if self.pending.borrow().len() >= self.limit {
            return;
        }
        let bridge = AppStore::of(cx).bridge;
        if let Some(u) = url
            && cached_remote_image(u).is_none()
        {
            let key = format!("ico:{u}");
            if self.pending.borrow_mut().insert(key.clone()) {
                let pending = self.pending.clone();
                let url_s = u.to_owned();
                let bridge = bridge.clone();
                cx.spawn(async move |this, cx| {
                    let core = bridge.core.clone();
                    let _ = bridge
                        .runtime
                        .spawn(async move { load_remote_image(&core, &url_s).await })
                        .await;
                    pending.borrow_mut().remove(&key);
                    let _ = this.update(cx, |_, cx| cx.notify());
                })
                .detach();
            }
        }
        if url.is_some_and(|u| !matches!(cached_remote_image(u), Some(None))) {
            return;
        }
        let blk = seeded_block(seed);
        let bkey = format!("blk:{}", blk.id);
        if cached_block_thumb(&blk.id).is_none() && self.pending.borrow_mut().insert(bkey.clone()) {
            let pending = self.pending.clone();
            cx.spawn(async move |this, cx| {
                let core = bridge.core.clone();
                let _ = bridge
                    .runtime
                    .spawn(async move { load_block_thumb(&core, &blk).await })
                    .await;
                pending.borrow_mut().remove(&bkey);
                let _ = this.update(cx, |_, cx| cx.notify());
            })
            .detach();
        }
    }
}
