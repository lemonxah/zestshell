use futures_util::stream::{self, Stream};
use std::path::Path;
use tokio::sync::mpsc;
use zestshell_common::watch::Watch;

pub fn follow<T: Send + 'static>(
    file: &Path,
    load: fn(&Path) -> T,
) -> impl Stream<Item = T> + use<T> {
    let (tell, told) = mpsc::unbounded_channel();
    let file = file.to_owned();
    std::thread::spawn(move || {
        let watch = Watch::new(std::slice::from_ref(&file)).ok()?;
        while tell.send(load(&file)).is_ok() {
            watch.wait().ok()?;
        }
        Some(())
    });
    stream::unfold(told, |mut told| async {
        told.recv().await.map(|value| (value, told))
    })
}
