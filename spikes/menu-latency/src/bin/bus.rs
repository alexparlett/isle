//! Route A's bus leg: a context menu's tree served as Isle's apps serve their menu bar,
//! fetched as the compositor fetches it, timed.

use std::{sync::Arc, time::Instant};

use isle_menus::export::{MenuBar, MenuItem};

fn tree() -> Vec<MenuItem> {
    let mut top = MenuItem::new(1, "Context");
    for i in 0..12 {
        top.children.push(isle_menus::export::Entry::Item(MenuItem::new(10 + i, format!("Item {i}"))));
    }
    vec![top]
}

fn report(name: &str, mut us: Vec<u128>) {
    us.sort();
    let p = |q: f64| us[((us.len() - 1) as f64 * q) as usize];
    println!("{name}: n={} p50={}us p95={}us max={}us", us.len(), p(0.5), p(0.95), us[us.len() - 1]);
}

#[tokio::main]
async fn main() -> zbus::Result<()> {
    let app = zbus::Connection::session().await?;
    let path = "/spike/menu";
    app.object_server().at(path, MenuBar::new(tree(), Arc::new(|_| {}))).await?;
    let service = app.unique_name().unwrap().to_string();
    let shell = zbus::Connection::session().await?;
    for _ in 0..20 {
        isle_menus::dbusmenu::fetch(&shell, &service, path).await?;
    }
    let mut whole = Vec::new();
    for _ in 0..300 {
        let t = Instant::now();
        isle_menus::dbusmenu::fetch(&shell, &service, path).await?;
        whole.push(t.elapsed().as_micros());
    }
    report("fetch (AboutToShow + GetLayout, proxy made each time)", whole);
    let proxy = zbus::Proxy::new(&shell, service.as_str(), path, "com.canonical.dbusmenu").await?;
    let mut layout = Vec::new();
    for _ in 0..300 {
        let t = Instant::now();
        let _: (u32, (i32, std::collections::HashMap<String, zbus::zvariant::OwnedValue>, Vec<zbus::zvariant::OwnedValue>)) =
            proxy.call("GetLayout", &(0i32, -1i32, Vec::<String>::new())).await?;
        layout.push(t.elapsed().as_micros());
    }
    report("GetLayout alone", layout);
    let menubar = MenuBar::new(tree(), Arc::new(|_| {}));
    let mut update = Vec::new();
    for i in 0..300 {
        let mut t2 = tree();
        t2[0].label = format!("Context {i}");
        let t = Instant::now();
        menubar.update(&app, path, t2).await?;
        update.push(t.elapsed().as_micros());
    }
    report("app side: update and signal", update);
    Ok(())
}
