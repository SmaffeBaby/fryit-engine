use super::Project;
use crate::{
    door::Scene,
    importer,
    items::{Item, Pickup},
    massacre, render,
};
use axum::{
    extract::{DefaultBodyLimit, Path, State},
    http::{header, HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::get,
    Json, Router,
};
use std::{error::Error, fs, net::SocketAddr, path::Path as File, process::Command};
mod desktop;
#[cfg(target_os = "macos")]
mod macos;

const FRONTEND: &str = "Engine/frontend";

pub fn launch() -> Result<(), Box<dyn Error>> {
    #[cfg(target_os = "macos")]
    if let Some(root) = macos::project_root()? {
        std::env::set_current_dir(root)?;
        return run();
    }
    build_frontend()?;
    #[cfg(target_os = "macos")]
    return Ok(macos::launch()?);
    #[cfg(not(target_os = "macos"))]
    run()
}

fn build_frontend() -> Result<(), Box<dyn Error>> {
    let npm = if cfg!(windows) { "npm.cmd" } else { "npm" };
    if !File::new(FRONTEND)
        .join("node_modules/.package-lock.json")
        .exists()
        && !Command::new(npm)
            .current_dir(FRONTEND)
            .args(["ci", "--no-audit", "--no-fund"])
            .status()?
            .success()
    {
        return Err("Не удалось установить зависимости редактора".into());
    }
    if !Command::new(npm)
        .current_dir(FRONTEND)
        .args(["run", "build"])
        .status()?
        .success()
    {
        return Err("Не удалось собрать редактор".into());
    }
    Ok(())
}

fn run() -> Result<(), Box<dyn Error>> {
    Project::load()?;
    // Keep the API private to this process and release the socket with the window.
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()?;
    let listener = runtime.block_on(tokio::net::TcpListener::bind((
        std::net::Ipv4Addr::LOCALHOST,
        0,
    )))?;
    let address = listener.local_addr()?;
    let app = Router::new()
        .route(
            "/",
            get(|| async { asset("index.html", "text/html; charset=utf-8") }),
        )
        .route(
            "/studio.js",
            get(|| async { asset("studio.js", "text/javascript") }),
        )
        .route(
            "/studio.css",
            get(|| async { asset("studio.css", "text/css") }),
        )
        .route("/api/project", get(load).put(save))
        .route("/api/mesh/{name}", get(geometry))
        .layer(DefaultBodyLimit::max(8 * 1024 * 1024))
        .layer(axum::middleware::from_fn_with_state(address, local));
    runtime.spawn(async move {
        if let Err(error) = axum::serve(listener, app).await {
            eprintln!("Fryit Studio: {error}");
        }
    });
    desktop::run(format!("http://{address}/"))
}

fn asset(name: &str, kind: &str) -> Response {
    match fs::read(File::new(FRONTEND).join("dist").join(name)) {
        Ok(bytes) => ([(header::CONTENT_TYPE, kind)], bytes).into_response(),
        Err(_) => StatusCode::NOT_FOUND.into_response(),
    }
}

async fn local(
    State(address): State<SocketAddr>,
    req: axum::extract::Request,
    next: axum::middleware::Next,
) -> Response {
    let headers = req.headers();
    if headers
        .get(header::HOST)
        .is_none_or(|h| *h != address.to_string())
        || headers
            .get(header::ORIGIN)
            .is_some_and(|origin| *origin != format!("http://{address}"))
    {
        return StatusCode::FORBIDDEN.into_response();
    }
    let mut response = next.run(req).await;
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, "no-store".parse().unwrap());
    response
}

type ApiResult<T> = Result<T, (StatusCode, String)>;

async fn task<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, Box<dyn Error>> + Send + 'static,
) -> ApiResult<T> {
    tokio::task::spawn_blocking(move || {
        work().map_err(|e| (StatusCode::UNPROCESSABLE_ENTITY, e.to_string()))
    })
    .await
    .map_err(|_| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            "Ошибка обработки проекта".into(),
        )
    })?
}

async fn load() -> ApiResult<Json<Project>> {
    task(Project::load).await.map(Json)
}

async fn save(headers: HeaderMap, Json(mut project): Json<Project>) -> ApiResult<Json<i64>> {
    if headers.get("x-fryit-studio").is_none() {
        return Err((StatusCode::FORBIDDEN, "Откройте Fryit Studio".into()));
    }
    task(move || {
        project.validate()?;
        for i in 0..project.rooms.len() {
            Scene::room(&project, i)?;
        }
        project.save()?;
        Ok(Json(project.revision))
    })
    .await
}

// The webview reads the same interleaved position/color/normal/emission buffer as wgpu.
async fn geometry(Path(name): Path<String>) -> ApiResult<Vec<u8>> {
    task(move || {
        let vertices = match name.as_str() {
            "drink" | "lamp" | "lit" => render::pickup_mesh(&[Pickup {
                item: if name == "drink" {
                    Item::EnergyDrink
                } else {
                    Item::Flashlight { on: name == "lit" }
                },
                position: glam::Vec3::ZERO,
            }]),
            "ServiceCorridor" => render::mesh(&massacre::corridor(), &[]),
            _ => {
                if name.contains(['.', '/', '\\']) || name.is_empty() {
                    return Err("Некорректное имя сцены".into());
                }
                let world = importer::load(&massacre::scene_path(File::new(&name)))?;
                render::mesh(&world, &[])
            }
        };
        Ok(bytemuck::cast_slice(&vertices).to_vec())
    })
    .await
}
