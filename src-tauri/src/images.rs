//! Entrega à interface os prints e os fundos, pelo endereço `shot://`.

use std::{fs, path::PathBuf};

use launcher_core::{Error, Result, screenshots};
use percent_encoding::percent_decode_str;
use tauri::{
    AppHandle, Manager,
    http::{Request, Response, StatusCode, header},
};
use tokio::sync::Semaphore;

use crate::AppState;

/// Miniaturas feitas ao mesmo tempo; cada uma abre um print inteiro na RAM.
static TURN: Semaphore = Semaphore::const_new(3);

pub async fn respond(app: AppHandle, request: Request<Vec<u8>>) -> Response<Vec<u8>> {
    let path = request.uri().path().to_owned();
    let _turn = TURN.acquire().await;
    let read = tauri::async_runtime::spawn_blocking(move || {
        let file = find(&app, &path)?;
        let kind = if file.extension().is_some_and(|e| e == "png") {
            "image/png"
        } else {
            "image/jpeg"
        };
        Ok::<_, Error>((kind, fs::read(file).map_err(|_| Error::BadImage)?))
    });
    match read.await {
        Ok(Ok((kind, bytes))) => Response::builder()
            .header(header::CONTENT_TYPE, kind)
            // O endereço muda quando a imagem muda.
            .header(header::CACHE_CONTROL, "max-age=31536000, immutable")
            .body(bytes),
        _ => Response::builder()
            .status(StatusCode::NOT_FOUND)
            .body(Vec::new()),
    }
    .unwrap_or_default()
}

fn find(app: &AppHandle, path: &str) -> Result<PathBuf> {
    let state = app.state::<AppState>();
    let parts: Vec<String> = path
        .trim_start_matches('/')
        .split('/')
        .map(|part| percent_decode_str(part).decode_utf8_lossy().into_owned())
        .collect();
    let parts: Vec<&str> = parts.iter().map(String::as_str).collect();
    let instances = &state.instances;
    match parts[..] {
        ["thumb", id, file] => screenshots::thumb(&state.paths, instances, id, file),
        ["full", id, file] => screenshots::path(instances, id, file),
        [kind @ ("background" | "background-small"), id] => Ok(screenshots::background(
            &instances.dir(id)?,
            kind == "background-small",
        )),
        _ => Err(Error::UnsafePath(path.to_owned())),
    }
}
