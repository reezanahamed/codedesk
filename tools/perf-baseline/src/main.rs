//! An empty Tauri window with the test server, nothing else. `pnpm perf:baseline`
//! measures its start and memory: the part of the app's budgets that WebKitGTK
//! itself costs on this machine.

use std::time::Instant;

use tauri::webview::PageLoadEvent;

fn main() -> Result<(), tauri::Error> {
    let launched = Instant::now();
    tauri::Builder::default()
        // Listens only when the test runner sets `TAURI_WEBDRIVER_PORT`.
        .plugin(tauri_plugin_wdio_webdriver::init())
        // `pnpm perf:baseline` waits for this line to time the start, like the app's.
        .on_page_load(move |_, payload| {
            if payload.event() == PageLoadEvent::Finished {
                eprintln!("page loaded ms={}", launched.elapsed().as_millis());
            }
        })
        .run(tauri::generate_context!())
}
