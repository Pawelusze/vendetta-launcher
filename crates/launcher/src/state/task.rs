use std::future::Future;
use std::sync::Arc;

use cobble_core::CoreState;
use cobble_core::error::Result;
use gpui::Context;
use tokio::task::JoinHandle;

use crate::state::store::AppStore;

pub fn spawn_core<S: 'static, T: Send + 'static, F>(
    cx: &mut Context<S>,
    work: impl FnOnce(Arc<CoreState>) -> F,
    done: impl FnOnce(&mut S, Result<T>, &mut Context<S>) + 'static,
) where
    F: Future<Output = Result<T>> + Send + 'static,
{
    let bridge = AppStore::of(cx).bridge;
    let task = bridge.runtime.spawn(work(bridge.core.clone()));
    finish(cx, task, done);
}

pub fn spawn_core_blocking<S: 'static, T: Send + 'static>(
    cx: &mut Context<S>,
    work: impl FnOnce(&CoreState) -> Result<T> + Send + 'static,
    done: impl FnOnce(&mut S, Result<T>, &mut Context<S>) + 'static,
) {
    let bridge = AppStore::of(cx).bridge;
    let core = bridge.core.clone();
    let task = bridge.runtime.spawn_blocking(move || work(&core));
    finish(cx, task, done);
}

fn finish<S: 'static, T: 'static>(
    cx: &mut Context<S>,
    task: JoinHandle<Result<T>>,
    done: impl FnOnce(&mut S, Result<T>, &mut Context<S>) + 'static,
) {
    cx.spawn(async move |this, cx| {
        let result = task.await.unwrap_or_else(|err| Err(err.into()));
        let _ = this.update(cx, |state, cx| done(state, result, cx));
    })
    .detach();
}
