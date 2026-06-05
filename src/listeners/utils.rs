pub async fn wait_for_watch(rx: &tokio::sync::watch::Receiver<bool>) {
    let mut rx = rx.clone();
    if *rx.borrow() {
        return;
    }
    while rx.changed().await.is_ok() {
        if *rx.borrow() {
            return;
        }
    }
}
