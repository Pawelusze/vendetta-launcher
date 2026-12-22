use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use cobble_core::CoreState;
use cobble_core::events::{ConsoleWatchCheck, CoreEvent, EventSink};
use cobble_core::paths::Paths;
use futures::channel::mpsc::{UnboundedReceiver, UnboundedSender, unbounded};
use tokio::runtime::{Builder, Runtime};

pub struct CoreBridge {
    pub core: Arc<CoreState>,
    pub runtime: Arc<Runtime>,
    pub console_watching: Arc<AtomicBool>,
}

impl CoreBridge {
    pub fn start() -> Result<(Self, UnboundedReceiver<CoreEvent>), String> {
        let root = Paths::default_root().ok_or_else(|| "cannot resolve app data dir".to_owned())?;
        let runtime = Arc::new(
            Builder::new_multi_thread()
                .worker_threads(4)
                .enable_all()
                .thread_name("cobble-core")
                .build()
                .map_err(|e| e.to_string())?,
        );
        let (tx, rx): (UnboundedSender<CoreEvent>, UnboundedReceiver<CoreEvent>) = unbounded();
        let sink: EventSink = Arc::new(move |event| {
            let _ = tx.unbounded_send(event);
        });
        let console_watching = Arc::new(AtomicBool::new(false));
        let watch_flag = console_watching.clone();
        let watch_check: ConsoleWatchCheck = Arc::new(move || watch_flag.load(Ordering::Relaxed));

        let startup = CoreState::build(root, runtime.handle().clone(), sink, watch_check)
            .map_err(|e| e.to_string())?;
        let core = Arc::new(startup.state);

        if !startup.abandoned_installs.is_empty() {
            let abandoned = startup.abandoned_installs;
            runtime.spawn_blocking(move || {
                for dir in abandoned {
                    let _ = std::fs::remove_dir_all(dir);
                }
            });
        }
        let auth = Arc::clone(&core.auth);
        runtime.spawn(async move {
            let _ = auth.session().await;
        });

        Ok((
            Self {
                core,
                runtime,
                console_watching,
            },
            rx,
        ))
    }
}
