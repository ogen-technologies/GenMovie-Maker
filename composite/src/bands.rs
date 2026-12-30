//! Bandes de lignes disjointes. Un seul traitement à la fois peut mobiliser des
//! fils auxiliaires, même pendant un export et une lecture simultanés.
use std::{ops::Range, sync::Mutex, thread};

const PIXELS_PER_WORKER: usize = 128 * 1024;
static ACTIVE: Mutex<()> = Mutex::new(());

pub(super) fn render<'a, T: Send>(
    output: &'a mut [T],
    width: usize,
    draw: impl Fn(Range<usize>, &'a mut [T]) + Sync,
) {
    let rows = output.len() / width;
    let limit = (output.len() / PIXELS_PER_WORKER).min(8);
    if limit < 2 {
        return draw(0..rows, output);
    }
    let Ok(_active) = ACTIVE.try_lock() else {
        return draw(0..rows, output);
    };
    let workers = thread::available_parallelism().map_or(1, |n| n.get().min(limit));
    if workers < 2 {
        return draw(0..rows, output);
    }
    // Plusieurs bandes par fil permettent au fil appelant de reprendre
    // le travail restant, même en cas d'échec de création d'un auxiliaire.
    let height = rows.div_ceil(workers * 4);
    let pending = Mutex::new(output.chunks_mut(width * height).enumerate());
    let work = || loop {
        let next = pending.lock().unwrap_or_else(|e| e.into_inner()).next();
        let Some((i, band)) = next else { break };
        let start = i * height;
        draw(start..start + band.len() / width, band);
    };
    thread::scope(|scope| {
        for _ in 1..workers {
            if thread::Builder::new()
                .stack_size(256 * 1024)
                .spawn_scoped(scope, work)
                .is_err()
            {
                break;
            }
        }
        work();
    });
}

#[cfg(test)]
pub(super) fn serial<T>(run: impl FnOnce() -> T) -> T {
    let _active = ACTIVE.lock().unwrap_or_else(|e| e.into_inner());
    run()
}
